// Test-only loader for the golden fixtures that netsu-rs generates and
// verifies (netsu-rs/tests/fixtures/control). The web reducer and schemas are
// checked against the very same files the Rust side is.
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'

const dir = resolve(process.cwd(), '../../netsu-rs/tests/fixtures/control')

export function fixture<T = unknown>(name: string): T {
  return JSON.parse(readFileSync(resolve(dir, name), 'utf8')) as T
}
