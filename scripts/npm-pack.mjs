// node scripts/npm-pack.mjs PROGRAMS OUT: makes the two npm packages from the built programs in
// PROGRAMS, as tarballs in OUT. Nothing is published. The version is the workspace's, and both
// package.json files must say the same.
import { execFileSync } from "node:child_process";
import { chmodSync, copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join, resolve } from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const [programs, out] = process.argv.slice(2);
if (programs === undefined || out === undefined) throw new Error("usage: node scripts/npm-pack.mjs PROGRAMS OUT");

const version = /\[workspace\.package\][^[]*?\nversion = "([^"]+)"/.exec(readFileSync(join(root, "Cargo.toml"), "utf8"))?.[1];
if (version === undefined) throw new Error("Cargo.toml says no version");
const tag = process.env["GITHUB_REF_TYPE"] === "tag" ? process.env["GITHUB_REF_NAME"] : undefined;
if (tag !== undefined && tag !== `v${version}`) throw new Error(`the tag ${tag} is not v${version}`);

const manifest = (folder) => {
  const found = JSON.parse(readFileSync(join(root, "npm", folder, "package.json"), "utf8"));
  if (found.version !== version) throw new Error(`npm/${folder} says ${found.version}, Cargo.toml says ${version}`);
  return found;
};

mkdirSync(out, { recursive: true });
const staging = mkdtempSync(join(resolve(out), "staging-"));
const pack = (folder) => {
  const said = execFileSync("npm", ["pack", "--ignore-scripts", "--json", "--pack-destination", resolve(out)], { cwd: folder, encoding: "utf8" });
  process.stdout.write(`${join(out, JSON.parse(said)[0].filename)}\n`);
};

try {
  const platform = join(staging, "darwin-arm64");
  mkdirSync(join(platform, "bin"), { recursive: true });
  for (const name of ["doodle-with-me", "doodle-speech"]) {
    // The compiler writes the paths of the computer it ran on into a program. Those stay private.
    // GitHub's own computers say nothing about anybody, and the ONNX Runtime we link was built on one.
    if (homedir() !== "/Users/runner" && readFileSync(join(programs, name)).includes(`${homedir()}/`)) {
      throw new Error(`${name} has this computer's home folder in it. Build it with scripts/build-release.`);
    }
    copyFileSync(join(programs, name), join(platform, "bin", name));
    chmodSync(join(platform, "bin", name), 0o755);
  }
  writeFileSync(join(platform, "package.json"), `${JSON.stringify(manifest("darwin-arm64"), null, 2)}\n`);
  writeFileSync(join(platform, "THIRD-PARTY-NOTICES.txt"), execFileSync("python3", ["-I", join(root, "scripts/notices.py")], { maxBuffer: 1 << 26 }));
  copyFileSync(join(root, "LICENSE"), join(platform, "LICENSE"));
  pack(platform);

  const launcher = join(staging, "launcher");
  mkdirSync(launcher);
  for (const file of ["cli.js", "README.md"]) copyFileSync(join(root, "npm/launcher", file), join(launcher, file));
  copyFileSync(join(root, "LICENSE"), join(launcher, "LICENSE"));
  // Added here, so that the repository's own lockfile doesn't name a package that is only now being made.
  const listed = { ...manifest("launcher"), optionalDependencies: { "doodle-with-me-darwin-arm64": version } };
  writeFileSync(join(launcher, "package.json"), `${JSON.stringify(listed, null, 2)}\n`);
  pack(launcher);
} finally {
  rmSync(staging, { recursive: true, force: true });
}
