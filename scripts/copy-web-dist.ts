// Copies the SvelteKit static build (apps/web/build) into netsu-rs/web-dist,
// where netsu-rs/build.rs embeds it. Run through `bun run build:web`.
import { cpSync, existsSync, mkdirSync, rmSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const from = join(root, 'apps', 'web', 'build')
const to = join(root, 'netsu-rs', 'web-dist')

if (!existsSync(join(from, 'index.html'))) {
  console.error(`copy-web-dist: ${from}/index.html is missing; run the vite build first`)
  process.exit(1)
}
rmSync(to, { recursive: true, force: true })
mkdirSync(to, { recursive: true })
cpSync(from, to, { recursive: true })
console.log(`copy-web-dist: ${from} -> ${to}`)
