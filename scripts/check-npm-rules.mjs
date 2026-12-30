// The npm supply chain rules, checked before every commit, on what git is about to commit. npm keeps most of them itself at install
// time, from .npmrc; this keeps .npmrc as it is, and checks what npm does not: `npm ci` installs whatever the lockfile says, however
// new. It accepts one known form and refuses the rest, since npm reads several files and forms that mean the same thing.
//   node check-npm-rules.mjs [--all] <package folder>...     from the top of the repository; --all asks the registry about every package
// A version younger than 7 days is let in only for a security fix, named in package.json:
//   "releaseAgeExceptions": { "vite@8.4.2": "CVE-2026-140097" }
import { execFileSync } from "node:child_process";
import { existsSync } from "node:fs";
import { join, posix } from "node:path";
import process from "node:process";

const DAYS = 7;
const REGISTRY = "https://registry.npmjs.org/";
const NPMRC = [`min-release-age=${DAYS}`, "strict-allow-scripts=true", "allow-git=none", "allow-remote=none", "allow-file=none", "allow-directory=root", "save-exact=true", "ignore-scripts=true"];
const NPMRC_TOO = ["engine-strict=true"];
const NAME = "(?:@[a-z0-9-][a-z0-9-._]*/)?[a-z0-9-][a-z0-9-._]*";
const VERSION = "(?:0|[1-9]\\d*)\\.(?:0|[1-9]\\d*)\\.(?:0|[1-9]\\d*)(?:-[0-9A-Za-z.-]+)?(?:\\+[0-9A-Za-z.-]+)?";
const EXACT = new RegExp(`^${VERSION}$`);
/** A stand-in of our own for a package we don't want: a folder in stubs/, committed here, with nothing in it but itself. */
const STUB = /^stubs\/[a-z0-9-]+$/;
const NAME_ONLY = new RegExp(`^${NAME}$`);
const NAME_AND_VERSION = new RegExp(`^(${NAME})@(${VERSION})$`);
const LOCK_PATH = new RegExp(`^(?:node_modules/${NAME}/)*node_modules/(${NAME})$`);
const CHECKSUM = /^sha512-[A-Za-z0-9+/]{86}==$/;
const ADVISORY = /^(CVE-\d{4}-\d{4,}|GHSA(-[a-z0-9]{4}){3})\b/;
const INSTALL_SCRIPTS = ["preinstall", "install", "postinstall"];

const problems = [];
const git = (...args) => execFileSync("git", args, { encoding: "utf8", maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "pipe"] });
const has = (object, key) => Object.hasOwn(object ?? {}, key);

/** The packages of a lockfile, by `name@version`. */
const ids = (lock) => Object.entries(lock.packages ?? {}).flatMap(([path, entry]) => (path === "" || entry.link === true || STUB.test(path) ? [] : [`${LOCK_PATH.exec(path)?.[1]}@${entry.version}`]));

/** What was in the lockfile before: as pushed, so that an unpushed commit is looked at again; else as last committed. */
function before(path) {
  for (const ref of ["origin/main", "HEAD"]) {
    if (git("for-each-ref", "--format=x", `refs/remotes/${ref}`) === "" && ref !== "HEAD") continue;
    if (ref === "HEAD" && git("rev-list", "--all", "-n", "1") === "") return new Set();
    if (git("ls-tree", "--name-only", ref, "--", path) === "") return new Set();
    return new Set(ids(JSON.parse(git("show", `${ref}:${path}`))));
  }
}

const packuments = new Map();
/** What the registry says of a package: once per name. */
function packument(name) {
  if (!packuments.has(name)) {
    const ask = async () => {
      const answer = await globalThis.fetch(REGISTRY + name.replaceAll("/", "%2f"), { signal: globalThis.AbortSignal.timeout(60_000) });
      if (!answer.ok) throw new Error(`the registry answered ${answer.status}`);
      // The registry's clock too: this Mac's may run ahead.
      const now = Math.min(Date.now(), Date.parse(answer.headers.get("date") ?? "") || Date.now());
      return { ...(await answer.json()), now };
    };
    packuments.set(name, ask());
  }
  return packuments.get(name);
}

async function check(dir, all) {
  const bad = (what) => problems.push(`${dir}: ${what}`);
  const file = (name) => posix.normalize(`${dir}/${name}`);
  const staged = (name) => git("show", `:${file(name)}`);

  // These would be read in place of package-lock.json.
  for (const other of ["npm-shrinkwrap.json", "yarn.lock"]) if (existsSync(join(dir, other)) || git("ls-files", "--", file(other)) !== "") bad(`${other} does not belong here`);

  const settings = staged(".npmrc").split(/[\r\n]+/).map((line) => line.trim()).filter((line) => line !== "" && !/^[#;]/.test(line));
  for (const want of NPMRC) if (!settings.includes(want)) bad(`.npmrc must say ${want}`);
  for (const line of settings) if (![...NPMRC, ...NPMRC_TOO].includes(line)) bad(`.npmrc says "${line}", which is not one of the lines allowed there`);

  const manifest = JSON.parse(staged("package.json"));
  const isStub = (path) => {
    if (!STUB.test(path) || git("ls-files", "--", file(`${path}/package.json`)) === "") return false;
    const stub = JSON.parse(staged(`${path}/package.json`));
    return !["scripts", "bin", "dependencies", "optionalDependencies", "peerDependencies", "gypfile"].some((key) => has(stub, key));
  };
  for (const group of ["dependencies", "devDependencies", "optionalDependencies", "peerDependencies"])
    for (const [name, range] of Object.entries(manifest[group] ?? {})) if (!EXACT.test(range) && !isStub(range.replace(/^file:\.\//, ""))) bad(`${name} is "${range}", not one exact version`);
  const overrides = (from, value) => {
    if (typeof value === "string" ? !EXACT.test(value) && !(value.startsWith("$") && NAME_ONLY.test(value.slice(1))) : value === null) bad(`the override of ${from} is "${value}", not one exact version`);
    else if (typeof value === "object") for (const [name, inner] of Object.entries(value)) overrides(name, inner);
  };
  overrides("the root", manifest.overrides ?? {});
  for (const key of ["workspaces", "bundleDependencies", "bundledDependencies"]) if (has(manifest, key)) bad(`package.json has ${key}, which this check does not know`);
  const allowed = manifest.allowScripts ?? {};
  for (const [id, yes] of Object.entries(allowed)) if (yes === true ? !NAME_AND_VERSION.test(id) : yes !== false || !(NAME_ONLY.test(id) || NAME_AND_VERSION.test(id))) bad(`allowScripts "${id}" must be "name@version": true, or "name": false`);
  const judged = (id, name) => has(allowed, id) || has(allowed, name);

  const text = staged("package-lock.json");
  const lock = JSON.parse(text);
  // npm reads a lockfile with merge marks, or of an older form, in its own way.
  if (/<{7}|={7}|>{7}|\|{7}/.test(text)) bad("package-lock.json holds merge marks");
  if (lock.lockfileVersion !== 3 || has(lock, "dependencies") || !has(lock.packages, "")) return bad("package-lock.json is not a plain version 3 lockfile");
  const packages = new Map();
  for (const [path, entry] of Object.entries(lock.packages)) {
    if (path === "") continue;
    if (isStub(path) && !has(entry, "resolved") && !has(entry, "hasInstallScript")) continue;
    if (entry.link === true && isStub(entry.resolved ?? "") && Object.keys(entry).length === 2 && LOCK_PATH.test(path)) continue;
    const name = LOCK_PATH.exec(path)?.[1];
    if (name === undefined || !EXACT.test(entry.version) || has(entry, "name") || has(entry, "link") || has(entry, "scripts") || has(entry, "inBundle")) {
      bad(`${path} is not a plain package`);
      continue;
    }
    const id = `${name}@${entry.version}`;
    // The whole address: one that names another package would be installed under this name.
    if (entry.resolved !== `${REGISTRY}${name}/-/${name.split("/").at(-1)}-${entry.version}.tgz`) bad(`${path} does not come from its own place in the npm registry`);
    if (!CHECKSUM.test(entry.integrity)) bad(`${path} has no plain sha512 checksum`);
    if (entry.hasInstallScript && !judged(id, name)) bad(`${id} has an install script nobody has judged (allowScripts in package.json)`);
    packages.set(id, { name, entry });
  }

  const exceptions = manifest.releaseAgeExceptions ?? {};
  for (const [id, why] of Object.entries(exceptions)) {
    if (!ADVISORY.test(String(why))) bad(`the exception for ${id} must start with its advisory (CVE-... or GHSA-...)`);
    if (!packages.has(id)) bad(`the exception for ${id} is not needed any more`);
  }
  const known = all ? new Set() : before(file("package-lock.json"));
  const ask = [...packages].filter(([id]) => !known.has(id));
  const worker = async () => {
    for (let next = ask.pop(); next !== undefined; next = ask.pop()) {
      const [id, { name, entry }] = next;
      try {
        const said = await packument(name);
        const release = has(said.versions, entry.version) ? said.versions[entry.version] : undefined;
        const at = has(said.time, entry.version) ? Date.parse(said.time[entry.version]) : Number.NaN;
        if (release === undefined || Number.isNaN(at)) throw new Error("the registry does not know this version");
        const days = (said.now - at) / 86_400_000;
        if (days < DAYS && !has(exceptions, id)) bad(`${id} was published ${days.toFixed(1)} days ago; it must be ${DAYS} days old`);
        if (release.dist?.integrity !== entry.integrity) bad(`${id} has another checksum in the registry`);
        if ((release.gypfile || INSTALL_SCRIPTS.some((script) => has(release.scripts, script))) && !judged(id, name)) bad(`${id} has an install script nobody has judged, and the lockfile does not say so`);
      } catch (error) {
        bad(`cannot check ${id} with the registry: ${error instanceof Error ? error.message : String(error)}`);
      }
    }
  };
  await Promise.all(Array.from({ length: 8 }, worker));
}

const args = process.argv.slice(2);
const dirs = args.filter((arg) => arg !== "--all");
if (dirs.length === 0) problems.push("name at least one package folder");
// A list of packages nobody named here would be checked by nobody.
for (const path of git("ls-files", "--", ":(glob)**/package.json", ":(glob)**/package-lock.json").split("\n").filter(Boolean)) {
  const folder = posix.dirname(path);
  // One that says only how node reads the files beside it has nothing to install, so there is nothing to check.
  if (path.endsWith("package.json") && Object.entries(JSON.parse(git("show", `:${path}`))).every(([key, value]) => (key === "private" && value === true) || (key === "type" && value === "module"))) continue;
  if (!dirs.includes(folder) && !dirs.some((dir) => STUB.test(posix.relative(dir, folder)))) problems.push(`${path} is not one of the package folders this checks`);
}
for (const dir of dirs) {
  try {
    await check(dir, args.includes("--all"));
  } catch (error) {
    problems.push(`${dir}: ${error instanceof Error ? error.message.trim() : String(error)}`);
  }
}
for (const problem of problems) process.stderr.write(`npm rules: ${problem}\n`);
process.exitCode = problems.length > 0 ? 1 : 0;
