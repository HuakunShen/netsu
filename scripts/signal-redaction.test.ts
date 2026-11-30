import { expect, test } from "bun:test";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const checker = fileURLToPath(
  new URL("../apps/rendez-key/scripts/check-signal-redaction.sh", import.meta.url),
);
const fixture = "-test[.]marker";

async function scan(patterns: string | null, log: string | null) {
  const root = await mkdtemp(join(tmpdir(), "netsu-redaction-test-"));
  try {
    const sentinels = join(root, "sentinels");
    const workerLog = join(root, "worker.log");
    if (patterns !== null) await writeFile(sentinels, patterns);
    if (log !== null) await writeFile(workerLog, log);
    const result = Bun.spawnSync(["bash", checker, sentinels, workerLog]);
    return {
      status: result.exitCode,
      output: result.stdout.toString() + result.stderr.toString(),
    };
  } finally {
    await rm(root, { recursive: true, force: true });
  }
}

test("recognizes leading-hyphen signaling fixtures literally without printing them", async () => {
  expect(await scan(`${fixture}\n`, "trace: -test.marker\n")).toEqual({
    status: 0,
    output: "",
  });

  const leak = await scan(`${fixture}\n`, `trace: ${fixture}\n`);
  expect(leak.status).toBe(1);
  expect(leak.output).toContain("sensitive signaling fixture leaked");
  expect(leak.output).not.toContain(fixture);
});

test("fails closed when the scan inputs are missing or the fixture list is empty", async () => {
  for (const [patterns, log] of [
    [null, "clean"],
    ["", "clean"],
    [`${fixture}\n`, null],
  ]) {
    const result = await scan(patterns, log);
    expect(result.status).toBe(1);
    expect(result.output).toContain("missing signaling redaction scan input");
  }
});
