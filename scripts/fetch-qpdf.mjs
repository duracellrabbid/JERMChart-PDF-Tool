import { execSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const QPDF_VERSION = "11.10.1";
const binDir = path.resolve("src-tauri/binaries");
fs.mkdirSync(binDir, { recursive: true });

const targetArgIdx = process.argv.indexOf("--target");
const triple =
  (targetArgIdx !== -1 && process.argv[targetArgIdx + 1]) ||
  process.env.CARGO_BUILD_TARGET ||
  execSync("rustc -vV", { encoding: "utf8" })
    .split(/\r?\n/)
    .find((l) => l.startsWith("host:"))
    ?.replace("host:", "")
    .trim();

if (!triple) {
  console.error("Unable to detect Rust host target triple via `rustc -vV`.");
  process.exit(1);
}

const isWin = process.platform === "win32";
const destExe = path.join(binDir, `qpdf-${triple}${isWin ? ".exe" : ""}`);

if (fs.existsSync(destExe)) {
  console.log(`qpdf sidecar already present at ${destExe}`);
  process.exit(0);
}

if (isWin) {
  const zipUrl = `https://github.com/qpdf/qpdf/releases/download/v${QPDF_VERSION}/qpdf-${QPDF_VERSION}-mingw64.zip`;
  const tmpZip = path.join(binDir, "qpdf-tmp.zip");
  const tmpExtract = path.join(binDir, "qpdf-tmp");
  console.log(`Downloading ${zipUrl}...`);
  const res = await fetch(zipUrl);
  if (!res.ok) {
    console.error(`Download failed: ${res.status} ${res.statusText}`);
    process.exit(1);
  }
  const buf = Buffer.from(await res.arrayBuffer());
  fs.writeFileSync(tmpZip, buf);
  fs.mkdirSync(tmpExtract, { recursive: true });
  execSync(`tar -xf "${tmpZip}" -C "${tmpExtract}"`, { stdio: "inherit" });
  const qpdfBinDir = path.join(tmpExtract, `qpdf-${QPDF_VERSION}-mingw64`, "bin");
  fs.copyFileSync(path.join(qpdfBinDir, "qpdf.exe"), destExe);
  for (const file of fs.readdirSync(qpdfBinDir)) {
    if (file.toLowerCase().endsWith(".dll")) {
      fs.copyFileSync(path.join(qpdfBinDir, file), path.join(binDir, file));
    }
  }
  fs.rmSync(tmpZip, { force: true });
  fs.rmSync(tmpExtract, { recursive: true, force: true });
  console.log(`Installed Windows qpdf sidecar to ${destExe}`);
} else {
  const existing = execSync("command -v qpdf || true", { encoding: "utf8" }).trim();
  if (!existing) {
    console.error(
      "qpdf not found on PATH. Install via `brew install qpdf` (macOS) or `apt install qpdf` (Linux), then re-run `npm run fetch:qpdf`.",
    );
    process.exit(1);
  }
  fs.copyFileSync(existing, destExe);
  fs.chmodSync(destExe, 0o755);
  console.log(`Copied qpdf sidecar from ${existing} to ${destExe}`);
}
