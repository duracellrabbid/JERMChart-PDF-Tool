import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const rawInput = process.argv[2]?.trim();
if (!rawInput) {
  console.error("Usage: npm run release:bump -- <semver> (e.g., 0.1.1 or 0.1.1-alpha.1)");
  process.exit(1);
}

const version = rawInput.startsWith("v") ? rawInput.slice(1) : rawInput;
const tagName = `v${version}`;

function isDigits(s) {
  if (s.length === 0) return false;
  for (let i = 0; i < s.length; i++) {
    const code = s.charCodeAt(i);
    if (code < 48 || code > 57) return false;
  }
  return true;
}

function isNumericIdentifier(s) {
  if (!isDigits(s)) return false;
  return s.length === 1 || s[0] !== "0";
}

function isAlphaNumDash(s) {
  if (s.length === 0) return false;
  for (let i = 0; i < s.length; i++) {
    const c = s.charCodeAt(i);
    const isDigit = c >= 48 && c <= 57;
    const isUpper = c >= 65 && c <= 90;
    const isLower = c >= 97 && c <= 122;
    const isDash = c === 45;
    if (!isDigit && !isUpper && !isLower && !isDash) return false;
  }
  return true;
}

function isValidPrerelease(pre) {
  const parts = pre.split(".");
  for (const part of parts) {
    if (!isAlphaNumDash(part)) return false;
    if (isDigits(part) && !isNumericIdentifier(part)) return false;
  }
  return true;
}

function isValidBuild(build) {
  return build.split(".").every(isAlphaNumDash);
}

function isValidSemver(v) {
  const plusIdx = v.indexOf("+");
  const withoutBuild = plusIdx === -1 ? v : v.slice(0, plusIdx);
  const build = plusIdx === -1 ? null : v.slice(plusIdx + 1);
  if (build !== null && !isValidBuild(build)) return false;

  const dashIdx = withoutBuild.indexOf("-");
  const core = dashIdx === -1 ? withoutBuild : withoutBuild.slice(0, dashIdx);
  const pre = dashIdx === -1 ? null : withoutBuild.slice(dashIdx + 1);
  if (pre !== null && !isValidPrerelease(pre)) return false;

  const coreParts = core.split(".");
  if (coreParts.length !== 3) return false;
  return coreParts.every(isNumericIdentifier);
}

function detectEol(text) {
  return text.includes("\r\n") ? "\r\n" : "\n";
}

function updateJsonVersion(filePath, updater) {
  const raw = fs.readFileSync(filePath, "utf8");
  const eol = detectEol(raw);
  const parsed = JSON.parse(raw);
  updater(parsed);
  const next = JSON.stringify(parsed, null, 2).replace(/\n/g, eol) + eol;
  fs.writeFileSync(filePath, next, "utf8");
}

function updateCargoTomlVersion(filePath, newVersion) {
  const raw = fs.readFileSync(filePath, "utf8");
  const eol = detectEol(raw);
  const lines = raw.split(eol);
  let inPackage = false;
  let updated = false;

  for (let i = 0; i < lines.length; i++) {
    const trimmed = lines[i].trim();
    if (trimmed.startsWith("[") && trimmed.endsWith("]")) {
      inPackage = trimmed === "[package]";
      continue;
    }
    if (inPackage && trimmed.startsWith("version = ")) {
      lines[i] = `version = "${newVersion}"`;
      updated = true;
      break;
    }
  }

  if (!updated) {
    throw new Error(`Could not find [package] version in ${filePath}`);
  }
  fs.writeFileSync(filePath, lines.join(eol), "utf8");
}

function updateCargoLockVersion(filePath, pkgName, newVersion) {
  const raw = fs.readFileSync(filePath, "utf8");
  const eol = detectEol(raw);
  const lines = raw.split(eol);
  let matchedPackage = false;
  let updated = false;

  for (let i = 0; i < lines.length; i++) {
    const trimmed = lines[i].trim();
    if (trimmed === "[[package]]") {
      matchedPackage = false;
      continue;
    }
    if (trimmed === `name = "${pkgName}"`) {
      matchedPackage = true;
      continue;
    }
    if (matchedPackage && trimmed.startsWith("version = ")) {
      lines[i] = `version = "${newVersion}"`;
      updated = true;
      break;
    }
  }

  if (!updated) {
    throw new Error(`Could not find package "${pkgName}" version in ${filePath}`);
  }
  fs.writeFileSync(filePath, lines.join(eol), "utf8");
}

function tagExists(tag) {
  try {
    execFileSync("git", ["rev-parse", "--verify", "--quiet", `refs/tags/${tag}`], {
      stdio: "ignore",
    });
    return true;
  } catch {
    return false;
  }
}

if (!isValidSemver(version)) {
  console.error(
    `Invalid SemVer version: "${rawInput}". Use MAJOR.MINOR.PATCH with optional -prerelease (e.g., 0.1.1 or 0.1.1-alpha.1).`,
  );
  process.exit(1);
}

if (tagExists(tagName)) {
  console.error(`Git tag "${tagName}" already exists.`);
  process.exit(1);
}

const files = [
  "package.json",
  "package-lock.json",
  path.join("src-tauri", "tauri.conf.json"),
  path.join("src-tauri", "Cargo.toml"),
  path.join("src-tauri", "Cargo.lock"),
];

updateJsonVersion("package.json", (pkg) => {
  pkg.version = version;
});
updateJsonVersion("package-lock.json", (lock) => {
  lock.version = version;
  if (lock.packages?.[""]) {
    lock.packages[""].version = version;
  }
});
updateJsonVersion(path.join("src-tauri", "tauri.conf.json"), (conf) => {
  conf.version = version;
});
updateCargoTomlVersion(path.join("src-tauri", "Cargo.toml"), version);
updateCargoLockVersion(path.join("src-tauri", "Cargo.lock"), "jermchart-pdf-tool", version);

execFileSync("git", ["add", "--", ...files], { stdio: "inherit" });
execFileSync("git", ["commit", "-m", `chore(release): bump version to ${tagName}`], {
  stdio: "inherit",
});
execFileSync("git", ["tag", "-a", tagName, "-m", `Release ${tagName}`], {
  stdio: "inherit",
});

console.log(`\nBumped version to ${version}, committed, and created tag ${tagName}.`);
console.log(`Push when ready:\n  git push origin main && git push origin ${tagName}`);
