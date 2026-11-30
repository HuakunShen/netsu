import { afterEach, beforeEach, expect, test } from "bun:test";
import { createHash } from "node:crypto";
import {
  chmodSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  rmdirSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const installer = join(import.meta.dir, "..", "install.sh");
const repo = "https://github.com/HuakunShen/netsu";
const targets = [
  ["Darwin", "arm64", "aarch64-apple-darwin"],
  ["Darwin", "x86_64", "x86_64-apple-darwin"],
  ["Linux", "aarch64", "aarch64-unknown-linux-gnu"],
  ["Linux", "x86_64", "x86_64-unknown-linux-gnu"],
];
let root: string;
let home: string;
let assets: string;
let fakeBin: string;

beforeEach(() => {
  root = mkdtempSync(join(tmpdir(), "netsu-installer-test-"));
  home = join(root, "home");
  assets = join(root, "assets");
  fakeBin = join(root, "fake-bin");
  mkdirSync(home);
  mkdirSync(assets);
  mkdirSync(fakeBin);

  for (const [, , target] of targets) {
    const directory = join(root, `netsu-${target}`);
    mkdirSync(directory);
    writeFileSync(
      join(directory, "netsu"),
      `#!/bin/sh\nprintf '${target}\\n'\n`,
    );
    const archive = join(assets, `netsu-${target}.tar.gz`);
    const result = Bun.spawnSync([
      "tar",
      "-czf",
      archive,
      "-C",
      root,
      `netsu-${target}`,
    ]);
    expect(result.exitCode).toBe(0);
    const hash = createHash("sha256")
      .update(readFileSync(archive))
      .digest("hex");
    writeFileSync(
      join(assets, `netsu-${target}.sha256`),
      `${hash}  netsu-${target}.tar.gz\n`,
    );
  }

  writeFileSync(
    join(fakeBin, "uname"),
    `#!/bin/sh
case "$1" in
  -s) printf '%s\\n' "$TEST_OS" ;;
  -m) printf '%s\\n' "$TEST_ARCH" ;;
  *) exit 1 ;;
esac
`,
  );
  writeFileSync(
    join(fakeBin, "curl"),
    `#!/bin/sh
output=
url=
while [ "$#" -gt 0 ]; do
  case "$1" in
    -o|-w|--proto|--proto-redir) [ "$1" != "-o" ] || output=$2; shift 2 ;;
    -*) shift ;;
    *) url=$1; shift ;;
  esac
done
case "$url" in
  "${repo}/releases/latest") printf '%s' "$TEST_LATEST_URL" ;;
  "${repo}/releases/download/v1.2.3/"*)
    name=\${url##*/}
    [ -n "$output" ] && [ -f "$TEST_ASSETS/$name" ] || exit 22
    cp "$TEST_ASSETS/$name" "$output"
    ;;
  *) exit 22 ;;
esac
`,
  );
  chmodSync(join(fakeBin, "uname"), 0o755);
  chmodSync(join(fakeBin, "curl"), 0o755);
});

afterEach(() => rmSync(root, { recursive: true, force: true }));

function install(
  os = "Darwin",
  arch = "arm64",
  latest = `${repo}/releases/tag/v1.2.3`,
  fromStdin = false,
  interrupt = "",
) {
  return Bun.spawnSync(fromStdin ? ["sh"] : ["sh", installer], {
    env: {
      HOME: home,
      PATH: `${fakeBin}:/usr/bin:/bin:/usr/sbin:/sbin`,
      TEST_OS: os,
      TEST_ARCH: arch,
      TEST_ASSETS: assets,
      TEST_LATEST_URL: latest,
      TEST_INTERRUPT_STAGE: interrupt,
    },
    stdin: fromStdin ? readFileSync(installer) : undefined,
    stdout: "pipe",
    stderr: "pipe",
  });
}

test("installs the matching release binary for each supported OS and architecture", () => {
  for (const [os, arch, target] of targets) {
    const result = install(os, arch);
    expect(result.stderr.toString()).toBe("");
    expect(result.exitCode).toBe(0);
    const binary = join(home, ".local", "bin", "netsu");
    expect(Bun.spawnSync([binary]).stdout.toString().trim()).toBe(target);
  }
});

test("supports the documented pipe-to-sh invocation", () => {
  const result = install(
    "Darwin",
    "arm64",
    `${repo}/releases/tag/v1.2.3`,
    true,
  );
  expect(result.stderr.toString()).toBe("");
  expect(result.exitCode).toBe(0);
  expect(
    Bun.spawnSync([join(home, ".local/bin/netsu")])
      .stdout.toString()
      .trim(),
  ).toBe("aarch64-apple-darwin");
});

test("rerunning updates an installer-managed binary", () => {
  expect(install().exitCode).toBe(0);
  const updated = install("Linux", "x86_64");
  expect(updated.stderr.toString()).toBe("");
  expect(updated.exitCode).toBe(0);
  expect(
    Bun.spawnSync([join(home, ".local/bin/netsu")])
      .stdout.toString()
      .trim(),
  ).toBe("x86_64-unknown-linux-gnu");
});

function interruptMoves() {
  writeFileSync(
    join(fakeBin, "mv"),
    `#!/bin/sh
for destination do :; done
stage=
case "$destination" in
  "$HOME/.local/bin/.netsu-installer.pending") stage=pending ;;
  "$HOME/.local/bin/netsu") stage=binary ;;
  "$HOME/.local/bin/.netsu-installer.sha256") stage=record ;;
esac
if [ "$TEST_INTERRUPT_STAGE" = record-fail ] && [ "$stage" = record ]; then
  exit 1
fi
if [ "$TEST_INTERRUPT_STAGE" = "$stage" ] && [ -n "$stage" ]; then
  /bin/mv "$@" || exit $?
  kill -KILL "$PPID"
  exit 1
fi
exec /bin/mv "$@"
`,
  );
  chmodSync(join(fakeBin, "mv"), 0o755);
}

test("recovers first installs and updates interrupted at each transaction phase", () => {
  interruptMoves();
  for (const existing of [false, true]) {
    for (const stage of ["pending", "binary", "record"]) {
      rmSync(join(home, ".local"), { recursive: true, force: true });
      if (existing) expect(install().exitCode).toBe(0);
      const interrupted = install("Linux", "x86_64", undefined, false, stage);
      expect(interrupted.exitCode).not.toBe(0);
      const lock = join(home, ".local/bin/.netsu-installer.lock");
      expect(existsSync(lock)).toBe(true);
      rmdirSync(lock);
      const resumed = install("Linux", "x86_64");
      expect(resumed.stderr.toString()).toBe("");
      expect(resumed.exitCode).toBe(0);
      expect(
        Bun.spawnSync([join(home, ".local/bin/netsu")])
          .stdout.toString()
          .trim(),
      ).toBe("x86_64-unknown-linux-gnu");
      expect(
        existsSync(join(home, ".local/bin/.netsu-installer.pending")),
      ).toBe(false);
    }
  }
});

test("recovers automatically when writing the installer record fails", () => {
  expect(install().exitCode).toBe(0);
  interruptMoves();
  const interrupted = install(
    "Linux",
    "x86_64",
    undefined,
    false,
    "record-fail",
  );
  expect(interrupted.exitCode).not.toBe(0);
  expect(existsSync(join(home, ".local/bin/.netsu-installer.lock"))).toBe(
    false,
  );
  const resumed = install("Linux", "x86_64");
  expect(resumed.stderr.toString()).toBe("");
  expect(resumed.exitCode).toBe(0);
});

test("refuses to recover a transaction if the binary was externally modified", () => {
  expect(install().exitCode).toBe(0);
  interruptMoves();
  expect(
    install("Linux", "x86_64", undefined, false, "binary").exitCode,
  ).not.toBe(0);
  rmdirSync(join(home, ".local/bin/.netsu-installer.lock"));
  const binary = join(home, ".local/bin/netsu");
  writeFileSync(binary, "modified externally");
  const resumed = install("Linux", "x86_64");
  expect(resumed.exitCode).not.toBe(0);
  expect(resumed.stderr.toString()).toMatch(/pending transaction/i);
  expect(readFileSync(binary, "utf8")).toBe("modified externally");
});

test("refuses a concurrent installation without changing the binary", () => {
  expect(install().exitCode).toBe(0);
  const binary = join(home, ".local/bin/netsu");
  const original = readFileSync(binary);
  mkdirSync(join(home, ".local/bin/.netsu-installer.lock"));
  const result = install("Linux", "x86_64");
  expect(result.exitCode).not.toBe(0);
  expect(result.stderr.toString()).toMatch(/another installer|lock/i);
  expect(readFileSync(binary)).toEqual(original);
});

test("refuses to recover a malformed transaction without changing the binary", () => {
  expect(install().exitCode).toBe(0);
  const binary = join(home, ".local/bin/netsu");
  const original = readFileSync(binary);
  writeFileSync(join(home, ".local/bin/.netsu-installer.pending"), "invalid\n");
  const result = install("Linux", "x86_64");
  expect(result.exitCode).not.toBe(0);
  expect(result.stderr.toString()).toMatch(/transaction|pending/i);
  expect(readFileSync(binary)).toEqual(original);
});

test("warns when PATH resolves a different netsu binary first", () => {
  const other = join(fakeBin, "netsu");
  writeFileSync(other, "#!/bin/sh\n");
  chmodSync(other, 0o755);
  const result = install();
  expect(result.exitCode).toBe(0);
  expect(result.stdout.toString()).toContain(other);
});

test("checksum mismatch cannot replace an existing managed binary", () => {
  expect(install().exitCode).toBe(0);
  const binary = join(home, ".local/bin/netsu");
  const original = readFileSync(binary);
  writeFileSync(
    join(assets, "netsu-x86_64-unknown-linux-gnu.sha256"),
    `${"0".repeat(64)}  netsu-x86_64-unknown-linux-gnu.tar.gz\n`,
  );
  const result = install("Linux", "x86_64");
  expect(result.exitCode).not.toBe(0);
  expect(result.stderr.toString()).toMatch(/checksum|sha-?256/i);
  expect(readFileSync(binary)).toEqual(original);
});

test("an unusable release cannot replace an existing working binary", () => {
  expect(install().exitCode).toBe(0);
  const binary = join(home, ".local/bin/netsu");
  const original = readFileSync(binary);
  const target = "aarch64-unknown-linux-gnu";
  writeFileSync(
    join(root, `netsu-${target}`, "netsu"),
    "#!/bin/sh\nprintf 'libXtst.so.6: not found\\n' >&2\nexit 127\n",
  );
  const archive = join(assets, `netsu-${target}.tar.gz`);
  expect(
    Bun.spawnSync(["tar", "-czf", archive, "-C", root, `netsu-${target}`])
      .exitCode,
  ).toBe(0);
  const hash = createHash("sha256").update(readFileSync(archive)).digest("hex");
  writeFileSync(
    join(assets, `netsu-${target}.sha256`),
    `${hash}  netsu-${target}.tar.gz\n`,
  );
  const result = install("Linux", "aarch64");
  expect(result.exitCode).not.toBe(0);
  expect(result.stderr.toString()).toContain("libXtst.so.6");
  expect(result.stderr.toString()).toMatch(/cannot run|could not run/i);
  expect(readFileSync(binary)).toEqual(original);
});

test("refuses to replace an unrelated file or an installer-managed binary modified externally", () => {
  const bin = join(home, ".local/bin");
  mkdirSync(bin, { recursive: true });
  const binary = join(bin, "netsu");
  writeFileSync(binary, "user-owned");
  expect(install().exitCode).not.toBe(0);
  expect(readFileSync(binary, "utf8")).toBe("user-owned");
  rmSync(binary);
  expect(install().exitCode).toBe(0);
  writeFileSync(binary, "modified externally");
  expect(install().exitCode).not.toBe(0);
  expect(readFileSync(binary, "utf8")).toBe("modified externally");
});

test("refuses to replace a symlink, including a dangling one", () => {
  const bin = join(home, ".local/bin");
  mkdirSync(bin, { recursive: true });
  const binary = join(bin, "netsu");
  symlinkSync(join(root, "missing"), binary);
  expect(install().exitCode).not.toBe(0);
  expect(existsSync(join(root, "missing"))).toBe(false);
});

test("rejects unsupported platforms and redirects outside the expected release URL", () => {
  const unsupported = install("FreeBSD", "x86_64");
  expect(unsupported.exitCode).not.toBe(0);
  expect(unsupported.stderr.toString()).toMatch(/unsupported/i);
  const redirect = install("Darwin", "arm64", "https://example.com/tag/v1.2.3");
  expect(redirect.exitCode).not.toBe(0);
  expect(existsSync(join(home, ".local/bin/netsu"))).toBe(false);
});
