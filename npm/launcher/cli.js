#!/usr/bin/env node
// `npx doodle-with-me`: gets the two programs out of npm's cache, which may be cleared at any time,
// to a place that stays, and hands over to them. The programs come in the package for this kind of
// computer, listed in `optionalDependencies`. No install script, and nothing is built.
import { spawnSync } from "node:child_process";
import { chmodSync, copyFileSync, existsSync, mkdirSync, readFileSync, renameSync, rmSync, realpathSync } from "node:fs";
import { createRequire } from "node:module";
import { homedir } from "node:os";
import { dirname, join } from "node:path";
import process from "node:process";
import { fileURLToPath, URL } from "node:url";

const PROGRAMS = ["doodle-with-me", "doodle-speech"];
const NOTICES = "THIRD-PARTY-NOTICES.txt";
const COMMANDS = ["setup", "check", "remove", "calls"];

/**
 * What to run: a command of ours, or setup when none is named.
 *
 * @param {readonly string[]} given
 * @returns {string[] | undefined}
 */
export function command(given) {
  const [first] = given;
  if (first === undefined || first.startsWith("--")) return ["setup", ...given];
  return COMMANDS.includes(first) ? [...given] : undefined;
}

/**
 * The folder of this version's programs, for someone whose home this is.
 *
 * @param {string} home
 * @param {string} version
 */
export const place = (home, version) => join(home, "Library/Application Support/doodle-with-me/bin", version);

/**
 * @param {string} one
 * @param {string} other
 */
const same = (one, other) => existsSync(other) && readFileSync(one).equals(readFileSync(other));

/**
 * Copies the programs from the platform package to their place, all of them or none.
 *
 * @param {string} from the platform package
 * @param {string} to
 */
export function settle(from, to) {
  const files = [...PROGRAMS.map((name) => [join(from, "bin", name), name]), [join(from, NOTICES), NOTICES]];
  if (files.every(([source = "", name = ""]) => same(source, join(to, name)))) return;
  const fresh = `${to}.new-${String(process.pid)}`;
  mkdirSync(fresh, { recursive: true, mode: 0o700 });
  try {
    for (const [source = "", name = ""] of files) {
      copyFileSync(source, join(fresh, name));
      if (name !== NOTICES) chmodSync(join(fresh, name), 0o755);
    }
    rmSync(to, { recursive: true, force: true });
    renameSync(fresh, to);
  } finally {
    rmSync(fresh, { recursive: true, force: true });
  }
}

/** The platform package's folder, if npm brought it along. */
function platformPackage() {
  try {
    return dirname(createRequire(import.meta.url).resolve("doodle-with-me-darwin-arm64/package.json"));
  } catch {
    return undefined;
  }
}

/** @param {string} line */
const complain = (line) => {
  process.stderr.write(`${line}\n`);
  return 1;
};

/** @returns {number} the exit code */
function main() {
  if (process.platform !== "darwin" || process.arch !== "arm64") {
    return complain(`doodle-with-me only runs on Macs with Apple chips for now. This is ${process.platform} on ${process.arch}.`);
  }
  const run = command(process.argv.slice(2));
  if (run === undefined) return complain(`usage: npx doodle-with-me [${COMMANDS.join(" | ")}]`);
  const from = platformPackage();
  if (from === undefined) {
    return complain("The programs didn't come with the package. Run it again without --no-optional or --omit=optional.");
  }
  /** @type {unknown} */
  const manifest = JSON.parse(readFileSync(new URL("package.json", import.meta.url), "utf8"));
  if (typeof manifest !== "object" || manifest === null || !("version" in manifest) || typeof manifest.version !== "string") {
    return complain("The package doesn't say its version.");
  }
  const to = place(homedir(), manifest.version);
  settle(from, to);
  const done = spawnSync(join(to, "doodle-with-me"), run, { stdio: "inherit" });
  if (done.error !== undefined) return complain(`The program couldn't be run: ${done.error.message}`);
  return done.status ?? 1;
}

// npm runs this through a link; the tests import it.
if (process.argv[1] !== undefined && realpathSync(process.argv[1]) === fileURLToPath(import.meta.url)) {
  process.exitCode = main();
}
