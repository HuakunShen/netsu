---
name: rendez-key
description: Use to exchange a short-lived string between two devices/processes via the RendezKey server — upload a string (e.g. an Iroh ticket or URL) and get back a short human-safe code; another device claims the code to retrieve the string. Creation may use the rate-limited anonymous tier or a privileged API token. The string expires (default 1h) and can be claimed a limited number of times (default once). Triggers on RendezKey, rendez-key, "get a short code for", "claim a code", exchanging a ticket/string across devices, or hitting rendez-key.xc.huakun.tech.
---

# RendezKey

RendezKey is a temporary string ↔ short-code mapping service (a Cloudflare
Worker backed by D1). Source lives at `apps/rendez-key/`. It exists to avoid
manually copying long strings (Iroh tickets, URLs, tokens) between devices:
upload the string, hand someone the short code, they claim it.

**Do not store secrets in it.** The Worker and D1 see and store the string in
plaintext. It is for benchmark/dev/test exchange of short-lived data only —
never passwords, private keys, or long-lived credentials.

## Endpoints

Base URL (production): `https://rendez-key.xc.huakun.tech`

| Route | Auth | Purpose |
| --- | --- | --- |
| `POST /v1/entries` | anonymous rate limit or Bearer token | Store a string, get a code |
| `POST /v1/entries/{code}/claim` | none (code is the capability) | Retrieve the string |
| `GET /healthz` | none | Health check, no D1 |
| `GET /openapi.json` | none | OpenAPI 3.1 spec |
| `GET /docs` | none | Interactive Scalar API-reference UI |

Browse and try requests in a browser at
`https://rendez-key.xc.huakun.tech/docs`.

## Anonymous and privileged creation

When `PUBLIC_CREATE=true`, `POST /v1/entries` accepts anonymous requests under
the deployment's tighter TTL/read caps and per-IP rate limiter. The current
default anonymous limiter is 10 creates per 60 seconds per IP per Cloudflare
location; it is abuse dampening, not a global exact quota. This is unrelated to
the code's default one-hour TTL or maximum claim count.

Automated tests should use local Wrangler/workerd. Public CI or load tests must
send `Authorization: Bearer <API_TOKEN>` so they use the privileged tier rather
than consuming the anonymous allowance. `API_TOKEN` is a Cloudflare Worker
secret and the scheme is case-insensitive (`bearer` or `Bearer`). Claiming needs
**no** token; the short code itself is a temporary bearer capability.

Set / rotate the secret (invalidates the previous token) from `apps/rendez-key`:

```bash
bunx wrangler secret put API_TOKEN
```

For local dev, put it in `apps/rendez-key/.dev.vars` as
`API_TOKEN=<something>` (gitignored). Do not commit a real token or paste one
into logs.

## Store a string

```bash
CODE=$(curl -fsS -X POST \
  "https://rendez-key.xc.huakun.tech/v1/entries?ttl=3600&reads=1" \
  -H "Authorization: Bearer $RENDEZKEY_TOKEN" \
  -H "Content-Type: text/plain; charset=utf-8" \
  -H "Accept: text/plain" \
  --data-binary "$IROH_TICKET")
# CODE is e.g. 7K3M-Q9TX
```

- Body: the raw UTF-8 string (`--data-binary`, not `-d`, so it isn't mangled).
- `Content-Type: text/plain` is required; anything else is a 400.
- `Accept: text/plain` returns just the bare code (plus `X-RendezKey-Expires-At`
  / `X-RendezKey-Max-Reads` headers). Omit it for a JSON body:
  `{"code":"7K3M-Q9TX","expires_at":"…Z","max_reads":1}`.

Query parameters:

| Param | Meaning | Default | Min | Max |
| --- | --- | ---: | ---: | ---: |
| `ttl` | seconds until expiry | 3600 | 60 | 604800 (7d) |
| `reads` | max successful claims | 1 | 1 | 100 |

Body size: 1–65536 bytes (64 KiB).

## Claim a string

```bash
curl -fsS -X POST "https://rendez-key.xc.huakun.tech/v1/entries/$CODE/claim"
```

- No auth. Empty request body. Response body is the exact original string.
- The code is case-insensitive and accepts hyphen, no hyphen, or spaces —
  `7K3M-Q9TX`, `7k3mq9tx`, `7K3M Q9TX` are equivalent.
- Each successful claim decrements the remaining-reads counter atomically;
  once exhausted (or expired), it's gone.
- **Uniform 404**: a code that is invalid, unknown, expired, or exhausted all
  return the same `404 entry_not_available` — you cannot tell which from the
  response.

## Typed access from TypeScript (hono/client RPC)

The package exports `AppType` for a fully-typed [`hono/client`](https://hono.dev/docs/guides/rpc):

```ts
import { hc } from "hono/client";
import type { AppType } from "rendez-key"; // in-repo: "../../apps/rendez-key/src/client"

const client = hc<AppType>("https://rendez-key.xc.huakun.tech");

const created = await client["v1"]["entries"].$post(
  {}, // query params (ttl/reads) are NOT type-checked — validated at runtime
  {
    init: {
      body: myTicket,
      headers: {
        Authorization: `Bearer ${token}`,
        "Content-Type": "text/plain; charset=utf-8",
      },
    },
  },
);
const { code } = (await created.json()) as { code: string }; // JSON/text share a status; assert

const claimed = await client["v1"]["entries"][":code"]["claim"].$post({
  param: { code },
});
const value = await claimed.text();
```

Only `hono` is needed at runtime to consume `AppType`. See
`apps/rendez-key/README.md` → "Publishing just the type" for the publish setup.

## Error / status codes

Errors use `application/problem+json`: `{type, title, status, code, detail?}`.

| HTTP | `code` | When |
| ---: | --- | --- |
| 200 / 201 | — | claim ok / entry created |
| 400 | `invalid_request` | bad `ttl`/`reads`, wrong content type, empty body |
| 401 | `unauthorized` | missing/incorrect create token |
| 404 | `entry_not_available` | code invalid, unknown, expired, or exhausted |
| 413 | `payload_too_large` | body over 64 KiB |
| 503 | `code_generation_failed` | 5 consecutive code collisions (rare) |

All responses carry `Cache-Control: no-store`.

## Working on the server itself

Install once from the netsu root with `bun install`, then use the root shortcuts:

```bash
bun run signal:typecheck   # tsc --noEmit
bun run signal:test        # Vitest + real local D1/workerd
bun run signal:deploy:dry  # wrangler deploy --dry-run
bun run signal:dev         # local Wrangler/workerd server

# Package-only commands from apps/rendez-key:
bun run deploy
BASE_URL=… RENDEZKEY_TOKEN=… bun run smoke
```

Data layer is Drizzle ORM over D1 (`src/db/schema.ts` is the source of truth;
`bun run db:generate` regenerates the migration). The atomic claim
(never exceeds `reads` under concurrency) is a two-statement `db.batch()` in
`src/repositories/entries.ts` — preserve that structure if you touch it.
