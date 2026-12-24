# JERMChart PDF Tool

A standalone, offline cross-platform desktop utility that inspects PDF encryption and saves unencrypted copies ready for RAG ingestion.

- **100% offline & local-only:** PDFs and passwords never leave your device.
- **No brute-forcing:** Unlocks permissions-only PDFs without a password, and password-protected PDFs only with passwords you supply.
- **Non-destructive:** Source PDFs are never overwritten; unlocked copies are written safely with `_unlocked.pdf` suffixing (or into a custom output folder).

---

## Prerequisites

- **Node.js** 20+ and **npm**
- **Rust** (stable toolchain via [rustup](https://rustup.rs/))
- **C++20 compiler** (for compiling the statically linked, vendored `libqpdf` engine via `qpdf-sys` v0.3.9 — QPDF 12.4.4 with native crypto, built via `cc` with prebuilt bindings; **no `cmake`**, **no `libclang`**, and **no external `qpdf` binary** required)

---

## Platform-Specific Setup

### Windows

Tauri requires either the **MSVC** or **GNU** Rust toolchain:

- **Option A — MSVC toolchain (Visual Studio Build Tools, used for release builds):**
  1. Install [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the **Desktop development with C++** workload (provides the MSVC C++20 compiler and linker).
  2. `src-tauri/.cargo/config.toml` configures `x86_64-pc-windows-msvc` with `-C target-feature=+crt-static` so release executables statically link the C/C++ runtime with no external runtime DLLs required on Windows 10/11.

- **Option B — GNU toolchain (MinGW64, local dev without Visual Studio):**
  1. Ensure MSYS2 / MinGW64 `g++.exe` and `gcc.exe` (C++20 compiler) are on your `PATH` (e.g. `D:\msys64\mingw64\bin`).
  2. Install and select the GNU Rust toolchain:
     ```powershell
     rustup toolchain install stable-x86_64-pc-windows-gnu
     rustup default stable-x86_64-pc-windows-gnu
     ```
  *(Note: The GNU toolchain works for local development and testing without Visual Studio, while MSVC + `+crt-static` is used to produce standalone Windows release binaries with zero MinGW or VC++ runtime DLL dependencies.)*

### macOS

Install Xcode Command Line Tools (provides Clang with C++20 support; no `brew install qpdf`, `cmake`, or `libclang` required):

```bash
xcode-select --install
```

### Linux (Debian / Ubuntu)

Install Tauri system dependencies and a C++20 compiler (`g++` via `build-essential`):

```bash
sudo apt-get update
sudo apt-get install -y \
  build-essential \
  libwebkit2gtk-4.1-dev \
  libappindicator3-dev \
  librsvg2-dev \
  patchelf
```

---

## Development Setup

```bash
# 1. Install frontend dependencies
npm install

# 2. Launch the desktop app in dev mode
npm run tauri dev
```

The first Rust build compiles vendored `libqpdf` (QPDF 12.4.4, `qpdf-sys` v0.3.9 `vendored`) directly into the binary via `cc` using prebuilt bindings.

*(If you did not change your global default Rust toolchain on Windows and want to develop with GNU, run: `$env:RUSTUP_TOOLCHAIN="stable-x86_64-pc-windows-gnu"; npm run tauri dev`.)*

---

## Testing & Verification

```bash
# Frontend tests (with coverage)
npm test
npm run test:coverage

# Frontend typecheck & production bundle
npm run build

# Dependency security audits
npm run audit:security
cargo audit --file src-tauri/Cargo.lock

# Rust unit & libqpdf integration tests
cargo test --manifest-path src-tauri/Cargo.toml
```

---

## Security & Dependencies

- **Vendored C/C++ sources:** `cargo audit` checks only Rust crate advisories — security updates for the vendored C/C++ sources (`qpdf` 12.4.4, `zlib`, `jpeg`) inside `qpdf-sys` require periodically checking and bumping `qpdf-sys`.

---

## Building for Release

```bash
npm run tauri build
```

Platform installers and bundles are generated under `src-tauri/target/<triple>/release/bundle/` (or `src-tauri/target/release/bundle/`):

- **Windows:**
  - Standard installers: `.msi` and `.exe` (NSIS)
  - Standalone portable executable (published on Windows CI releases): `JERMChart-PDF-Tool-portable-x64.exe` (built from `src-tauri/target/x86_64-pc-windows-msvc/release/jermchart-pdf-tool.exe`) — single-file executable requiring no installation, no sidecar files, and no external runtime DLLs on Windows 10/11.
- **macOS:** `.dmg` / `.app`
- **Linux:** `.deb` / `.AppImage`

---

## Troubleshooting

### `linker 'link.exe' not found` (Windows)
- **Cause:** The default `stable-x86_64-pc-windows-msvc` toolchain requires Visual Studio C++ Build Tools, which are not installed.
- **Fix:** Either install Visual Studio Build Tools with C++, or use the GNU toolchain for local development:
  ```powershell
  rustup toolchain install stable-x86_64-pc-windows-gnu
  rustup default stable-x86_64-pc-windows-gnu
  ```

### `export ordinal too large` when linking with MinGW (`gnu`)
- **Cause:** Including `cdylib` in `src-tauri/Cargo.toml`'s `crate-type` exceeds the Windows PE 65,535 export limit under MinGW `ld.exe`.
- **Fix:** Keep `crate-type = ["rlib"]` in `src-tauri/Cargo.toml` for desktop builds.

### Windows `\\?\` extended-length path errors
- **Cause:** Standard drive paths are expected when passing filesystem paths into native `libqpdf` C APIs.
- **Fix:** `canonical_clean()` in `src-tauri/src/scanner.rs` automatically strips Windows `\\?\` verbatim prefixes before invoking `libqpdf`.
