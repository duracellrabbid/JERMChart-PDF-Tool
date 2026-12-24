# JERMChart PDF Tool

A standalone, offline cross-platform desktop utility that inspects PDF encryption and saves unencrypted copies ready for RAG ingestion.

- **100% offline & local-only:** PDFs and passwords never leave your device.
- **No brute-forcing:** Unlocks permissions-only PDFs without a password, and password-protected PDFs only with passwords you supply.
- **Non-destructive:** Source PDFs are never overwritten; unlocked copies are written safely with `_unlocked.pdf` suffixing (or into a custom output folder).

---

## Prerequisites

- **Node.js** 20+ and **npm**
- **Rust** (stable toolchain via [rustup](https://rustup.rs/))
- **`qpdf`** (bundled automatically as a Tauri sidecar via `npm run fetch:qpdf`)

---

## Platform-Specific Setup

### Windows

Tauri requires either the **MSVC** or **GNU** Rust toolchain:

- **Option A — GNU toolchain (MinGW64, no Visual Studio required):**
  1. Ensure MSYS2 / MinGW64 `gcc.exe` is on your `PATH` (e.g. `D:\msys64\mingw64\bin`).
  2. Install and select the GNU Rust toolchain:
     ```powershell
     rustup toolchain install stable-x86_64-pc-windows-gnu
     rustup default stable-x86_64-pc-windows-gnu
     ```
  3. Fetch the `qpdf` sidecar matching your active target:
     ```powershell
     npm run fetch:qpdf -- --target x86_64-pc-windows-gnu
     ```
     *(If you also build with MSVC, run `npm run fetch:qpdf -- --target x86_64-pc-windows-msvc`.)*

- **Option B — MSVC toolchain (Visual Studio Build Tools):**
  1. Install [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the **Desktop development with C++** workload.
  2. Fetch the `qpdf` sidecar:
     ```powershell
     npm run fetch:qpdf
     ```

### macOS

1. Install Xcode Command Line Tools and `qpdf`:
   ```bash
   xcode-select --install
   brew install qpdf
   ```
2. Fetch/copy the `qpdf` sidecar into `src-tauri/binaries/`:
   ```bash
   npm run fetch:qpdf
   ```

### Linux (Debian / Ubuntu)

1. Install Tauri system dependencies and `qpdf`:
   ```bash
   sudo apt-get update
   sudo apt-get install -y \
     libwebkit2gtk-4.1-dev \
     libappindicator3-dev \
     librsvg2-dev \
     patchelf \
     qpdf
   ```
2. Copy the `qpdf` sidecar into `src-tauri/binaries/`:
   ```bash
   npm run fetch:qpdf
   ```

---

## Development Setup

```bash
# 1. Install frontend dependencies
npm install

# 2. Fetch the qpdf sidecar binary for your platform/target
npm run fetch:qpdf

# 3. Launch the desktop app in dev mode
npm run tauri dev
```

*(If you did not change your global default Rust toolchain on Windows, run: `$env:RUSTUP_TOOLCHAIN="stable-x86_64-pc-windows-gnu"; npm run tauri dev`.)*

---

## Testing & Verification

```bash
# Frontend tests (with coverage)
npm test
npm run test:coverage

# Frontend typecheck & production bundle
npm run build

# Dependency security audits
npm audit --audit-level=moderate
cargo audit --file src-tauri/Cargo.lock

# Rust unit & qpdf integration tests
cargo test --manifest-path src-tauri/Cargo.toml
```

---

## Building for Release

```bash
npm run tauri build
```

Platform installers and bundles are generated under `src-tauri/target/release/bundle/`:

- **Windows:** `.msi` / `.exe` (NSIS) — includes `qpdf.exe` and its runtime DLLs (`binaries/*.dll`).
- **macOS:** `.dmg` / `.app`
- **Linux:** `.deb` / `.AppImage`

---

## Troubleshooting

### `linker 'link.exe' not found` (Windows)
- **Cause:** The default `stable-x86_64-pc-windows-msvc` toolchain requires Visual Studio C++ Build Tools, which are not installed.
- **Fix:** Either install Visual Studio Build Tools with C++, or switch to the GNU toolchain:
  ```powershell
  rustup toolchain install stable-x86_64-pc-windows-gnu
  rustup default stable-x86_64-pc-windows-gnu
  ```

### `resource path binaries\qpdf-<target-triple>.exe doesn't exist`
- **Cause:** `src-tauri/binaries/` does not have a sidecar binary matching the active Rust target triple (e.g., `fetch:qpdf` ran under `msvc` while building with `gnu`).
- **Fix:** Run `npm run fetch:qpdf -- --target <triple>` (e.g., `--target x86_64-pc-windows-gnu`).

### `export ordinal too large` when linking with MinGW (`gnu`)
- **Cause:** Including `cdylib` in `src-tauri/Cargo.toml`'s `crate-type` exceeds the Windows PE 65,535 export limit under MinGW `ld.exe`.
- **Fix:** Keep `crate-type = ["rlib"]` in `src-tauri/Cargo.toml` for desktop builds.

### `SEC_E_UNTRUSTED_ROOT` / certificate error in `fetch:qpdf` or `rustup`
- **Cause:** A corporate or local TLS-inspecting proxy certificate is not trusted by Schannel.
- **Fix:** For `fetch:qpdf`, set `NODE_EXTRA_CA_CERTS` to your proxy CA PEM file before running `npm run fetch:qpdf`. For `rustup`, run `rustup toolchain install` outside the proxy or configure your system root certificate store.

### `qpdf` reports `open \\...: No such file or directory` on Windows
- **Cause:** MinGW-built `qpdf` does not support Windows extended-length verbatim paths (`\\?\C:\...`).
- **Fix:** The app strips `\\?\` prefixes automatically in `src-tauri/src/scanner.rs` before invoking `qpdf`. If invoking `qpdf` manually, pass standard drive paths (`C:\...`).

### `qpdf: refusing to write a file with RC4` when running Rust tests
- **Cause:** `qpdf` 11+ refuses to *create* RC4-encrypted PDFs without `--allow-weak-crypto`.
- **Fix:** Only the test fixture generator uses `--allow-weak-crypto` to verify that legacy RC4 PDFs can be inspected and decrypted.

### Windows `qpdf.exe` fails to launch in a packaged build
- **Cause:** Missing runtime DLLs (`qpdf29.dll`, `libgcc_s_seh-1.dll`, `libstdc++-6.dll`, `libwinpthread-1.dll`) next to `qpdf.exe`.
- **Fix:** Ensure `bundle.resources` in `src-tauri/tauri.windows.conf.json` maps `"binaries/*.dll": "./"` and re-run `npm run fetch:qpdf`.
