import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";

import { command, place, settle } from "./cli.js";

const root = mkdtempSync(join(tmpdir(), "dwm launcher "));
after(() => {
  rmSync(root, { recursive: true, force: true });
});

/** @param {string} text what the programs hold */
function platformPackage(text) {
  const from = mkdtempSync(join(root, "package-"));
  mkdirSync(join(from, "bin"));
  for (const name of ["bin/doodle-with-me", "bin/doodle-speech", "THIRD-PARTY-NOTICES.txt"]) writeFileSync(join(from, name), text);
  return from;
}

void test("no command means setup", () => {
  assert.deepEqual(command([]), ["setup"]);
  assert.deepEqual(command(["--cert", "c", "--key", "k"]), ["setup", "--cert", "c", "--key", "k"]);
  assert.deepEqual(command(["remove"]), ["remove"]);
  assert.equal(command(["hook"]), undefined);
});

void test("the programs are copied to a place that stays, and can be run", () => {
  const to = place(root, "1.2.3");
  assert.equal(to, join(root, "Library/Application Support/doodle-with-me/bin/1.2.3"));
  settle(platformPackage("one"), to);
  assert.equal(readFileSync(join(to, "doodle-speech"), "utf8"), "one");
  assert.equal(statSync(join(to, "doodle-with-me")).mode & 0o777, 0o755);
});

void test("the same programs are left alone, and others replace them whole", () => {
  const to = place(root, "2.0.0");
  settle(platformPackage("old"), to);
  const before = statSync(join(to, "doodle-with-me")).ino;
  settle(platformPackage("old"), to);
  assert.equal(statSync(join(to, "doodle-with-me")).ino, before);
  settle(platformPackage("new"), to);
  assert.equal(readFileSync(join(to, "doodle-with-me"), "utf8"), "new");
  assert.deepEqual(readdirSync(join(to, "..")).filter((name) => name.includes("new-")), []);
});

void test("a package with a program missing leaves nothing half done", () => {
  const to = place(root, "3.0.0");
  const from = platformPackage("x");
  rmSync(join(from, "bin/doodle-speech"));
  assert.throws(() => {
    settle(from, to);
  });
  assert.deepEqual(readdirSync(join(to, "..")).filter((name) => name.startsWith("3.0.0")), []);
});
