import { afterEach, beforeEach, expect, test } from "bun:test";
import { createHash } from "node:crypto";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const script = join(import.meta.dir, "render-homebrew.ts");
const targets = [
  "aarch64-apple-darwin",
  "x86_64-apple-darwin",
  "aarch64-unknown-linux-gnu",
  "x86_64-unknown-linux-gnu",
];
let assets: string;

beforeEach(() => {
  assets = mkdtempSync(join(tmpdir(), "netsu-homebrew-test-"));
  for (const target of targets) {
    writeFileSync(join(assets, `netsu-${target}.tar.gz`), `archive:${target}`);
  }
});

afterEach(() => rmSync(assets, { recursive: true, force: true }));

function render(tag: string) {
  return Bun.spawnSync(["bun", script, tag, assets], {
    stdout: "pipe",
    stderr: "pipe",
  });
}

test("each supported archive gets its own URL and checksum", () => {
  const result = render("v1.2.3");
  expect(result.exitCode).toBe(0);
  const formula = result.stdout.toString();
  for (const target of targets) {
    const checksum = createHash("sha256")
      .update(`archive:${target}`)
      .digest("hex");
    expect(formula).toContain(
      `url "https://github.com/HuakunShen/netsu/releases/download/v1.2.3/netsu-${target}.tar.gz"\n      sha256 "${checksum}"`,
    );
  }
  expect(formula).toContain('version "1.2.3"');
  expect(formula).toContain(
    'bin.install File.exist?(staged) ? staged : "netsu"',
  );
  expect(formula).toContain(
    "WebRTC signal URL must be an absolute HTTP(S) URL",
  );
});

test("formula selects each simulated OS and CPU independently of the host CPU", () => {
  const result = render("v1.2.3");
  expect(result.exitCode).toBe(0);
  const formulaPath = join(assets, "netsu.rb");
  writeFileSync(formulaPath, result.stdout);
  const ruby = `
    module Hardware
      module CPU
        def self.arm?; true; end
        def self.intel?; false; end
      end
    end
    class Formula
      def self.desc(*); end
      def self.homepage(*); end
      def self.version(*); end
      def self.license(*); end
      def self.sha256(*); end
      def self.test(*); end
      def self.url(value); puts(value); end
      def self.on_macos(&block); block.call if ARGV[1] == "macos"; end
      def self.on_linux(&block); block.call if ARGV[1] == "linux"; end
      def self.on_arm(&block); block.call if ARGV[2] == "arm"; end
      def self.on_intel(&block); block.call if ARGV[2] == "intel"; end
    end
    load ARGV[0]
  `;
  for (const [os, arch, target] of [
    ["macos", "arm", "aarch64-apple-darwin"],
    ["macos", "intel", "x86_64-apple-darwin"],
    ["linux", "arm", "aarch64-unknown-linux-gnu"],
    ["linux", "intel", "x86_64-unknown-linux-gnu"],
  ]) {
    const parsed = Bun.spawnSync(["ruby", "-e", ruby, formulaPath, os, arch]);
    expect(parsed.stderr.toString()).toBe("");
    expect(parsed.exitCode).toBe(0);
    expect(parsed.stdout.toString().trim()).toBe(
      `https://github.com/HuakunShen/netsu/releases/download/v1.2.3/netsu-${target}.tar.gz`,
    );
  }
});

test("missing archives fail without emitting a partial formula", () => {
  rmSync(join(assets, "netsu-x86_64-unknown-linux-gnu.tar.gz"));
  const result = render("v1.2.3");
  expect(result.exitCode).not.toBe(0);
  expect(result.stdout.toString()).toBe("");
  expect(result.stderr.toString()).toContain(
    "netsu-x86_64-unknown-linux-gnu.tar.gz",
  );
});

test("unsafe or malformed tags fail without emitting a formula", () => {
  for (const tag of ["1.2.3", "v1.2.3/other", 'v1.2.3"']) {
    const result = render(tag);
    expect(result.exitCode).not.toBe(0);
    expect(result.stdout.toString()).toBe("");
    expect(result.stderr.toString()).toContain("tag");
  }
});
