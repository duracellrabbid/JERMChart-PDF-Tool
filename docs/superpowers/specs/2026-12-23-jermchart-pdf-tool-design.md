# JERMChart PDF Tool — Design Specification

**Date:** 2026-12-23  
**Status:** Draft for Review  
**Repository:** `JERMChart-PDF-Tool`

---

## 1. Overview & Goals

### Problem
Non-technical users preparing PDFs for RAG ingestion frequently encounter ingestion failures caused by PDF encryption — both user-password protection and permissions-only (owner-password) locks that still open normally in standard PDF viewers. Most users cannot diagnose why ingestion failed or safely strip encryption to produce a RAG-ready copy.

### Goal
Build a standalone, zero-setup, 100% offline cross-platform desktop utility (Windows, macOS, and optionally Linux) that:
1. Inspects one or many PDFs (files or folders) and reports encryption status in plain English.
2. Unlocks permissions-only PDFs in one click without a password.
3. Unlocks password-protected PDFs using passwords the user already knows (individually or via a shared batch password).
4. Saves non-destructive, unencrypted copies ready for RAG ingestion.

### Explicit Non-Goals
- **No brute-force decryption or password cracking.** The tool only attempts empty passwords (for permissions-only locks) or passwords explicitly entered by the user.
- **No OCR, text extraction, or PDF content editing.** Scope is strictly encryption inspection and lossless decryption.
- **No cloud upload, telemetry, or network calls.** All processing happens strictly on the local device.

---

## 2. Tech Stack

| Layer | Choice | Rationale |
|---|---|---|
| Desktop Shell & Core | **Rust + Tauri v2** | Small (~8–15 MB) native installers, fast startup, zero runtime prerequisites, practical Rust foundation. |
| Tauri Plugins | `tauri-plugin-dialog`, `tauri-plugin-shell`, `tauri-plugin-opener` | Native file/folder pickers, sidecar execution, and "Show in Folder" / "Open Folder" actions. |
| PDF Engine | **`qpdf` (bundled as Tauri `externalBin` sidecar)** | Industry-standard lossless PDF decryption supporting RC4-40/128, AES-128, AES-256 R5/R6, permissions-only locks, and broken-xref recovery. Subprocess isolation prevents malformed PDFs from crashing the app and avoids cross-platform C++ FFI build complexity. |
| Frontend UI | **React 19 + TypeScript + Vite + Tailwind CSS v4 + `lucide-react`** | Matches `JERMChart`'s exact frontend stack and enables direct reuse of the Chancery Ledger / Chancery Void design tokens. |
| Testing | **`cargo test` (Rust)** + **Vitest & `@testing-library/react` (Frontend)** | Fast unit, fixture-backed integration, and UI component tests. |

### Sidecar Packaging (`qpdf`)
- Place target-triple binaries in `src-tauri/binaries/` following Tauri v2 `externalBin` naming:
  - `qpdf-x86_64-pc-windows-msvc.exe` (plus required runtime DLLs if dynamically linked, or static build)
  - `qpdf-aarch64-apple-darwin` / `qpdf-x86_64-apple-darwin`
  - `qpdf-x86_64-unknown-linux-gnu`
- Configure `"bundle": { "externalBin": ["binaries/qpdf"] }` in `src-tauri/tauri.conf.json`.
- For local development and CI tests, `qpdf.rs` resolves the Tauri sidecar first and falls back to `qpdf` on `PATH` when running under `cargo test`.

---

## 3. System Architecture & Module Contracts

### Repository Layout
```text
JERMChart-PDF-Tool/
├── src/                        # React + TypeScript frontend
│   ├── main.tsx
│   ├── App.tsx                 # Top-level state machine (Empty vs. Queue)
│   ├── types/pdf.ts            # TypeScript mirrors of Rust Serde DTOs
│   ├── api/tauri.ts            # Typed wrappers around Tauri invoke() & drag-drop events
│   ├── components/
│   │   ├── Header.tsx
│   │   ├── DropZone.tsx        # Empty state & full-window drag overlay
│   │   ├── SummaryBar.tsx      # Filter pills + "Unlock All Restricted" action
│   │   ├── SharedPasswordBar.tsx
│   │   ├── FileRow.tsx         # Per-file status, inline password input, actions
│   │   └── OutputFooter.tsx    # Save-beside vs. custom folder + copy-ready toggle
│   └── styles/theme.css        # Chancery Ledger / Chancery Void CSS variables
├── src-tauri/
│   ├── Cargo.toml
│   ├── tauri.conf.json
│   ├── binaries/               # Bundled qpdf sidecar binaries (gitignored or fetched via script)
│   └── src/
│       ├── main.rs
│       ├── lib.rs              # Tauri builder, plugin & command registration
│       ├── models.rs           # Serde DTOs & typed errors
│       ├── scanner.rs          # Recursive folder scanning, .pdf filtering, path deduplication
│       ├── output.rs           # Destination path resolution, suffixing, collision avoidance
│       ├── qpdf.rs             # Async qpdf sidecar runner, stdin password piping, exit-code parsing
│       └── commands.rs         # Thin Tauri IPC handlers orchestrating scanner, qpdf, and output
└── docs/superpowers/specs/
```

### Data Contracts (Rust ↔ TypeScript)

```ts
export type PdfStatus =
  | "ready"              // Unencrypted; ready for RAG
  | "restricted"         // Permissions/owner lock only; empty user password works
  | "password_required"  // Open-password encrypted; requires user password
  | "unlocked"           // Successfully decrypted copy written
  | "unreadable";        // Corrupted, non-PDF, or unsupported

export interface PdfInspection {
  path: string;          // Canonical source file path
  fileName: string;
  parentDir: string;
  fileSizeBytes: number;
  status: PdfStatus;
  encryptionSummary?: string; // e.g., "AES-256" (optional, for expandable details)
  errorMessage?: string;      // Plain-English message for unreadable files
  errorDetails?: string;      // Raw qpdf stderr for expandable IT/support details
}

export interface ScanResult {
  files: PdfInspection[];
  skippedNonPdfCount: number;
}

export type OutputMode =
  | { kind: "beside_original" }
  | { kind: "custom_folder"; folder: string };

export interface UnlockResult {
  sourcePath: string;
  ok: boolean;
  outputPath?: string;
  errorKind?: "wrong_password" | "permission_denied" | "corrupted" | "timeout" | "io_error";
  errorMessage?: string;
  errorDetails?: string;
}
```

### Tauri IPC Commands (`commands.rs`)
1. `inspect_paths(paths: Vec<String>) -> Result<ScanResult, String>`
   - Expands any directories recursively via `scanner.rs`, deduplicates by canonical path, ignores non-`.pdf` files (returning `skippedNonPdfCount`), and runs `qpdf` inspection concurrently (bounded to max 4 workers).
2. `unlock_pdf(source_path: String, password: Option<String>, output_mode: OutputMode) -> Result<UnlockResult, String>`
   - Decrypts a single file using `password.unwrap_or_default()` piped over `stdin` to `qpdf`. Writes atomically to the resolved destination path.
3. `unlock_batch(requests: Vec<{ source_path: String, password: Option<String> }>, output_mode: OutputMode) -> Result<Vec<UnlockResult>, String>`
   - Processes multiple files concurrently (bounded to max 4 workers) — used by *"Unlock All Restricted"* and *"Try on All Locked"*.
4. `copy_ready_pdfs(source_paths: Vec<String>, target_folder: String) -> Result<Vec<UnlockResult>, String>`
   - Copies already-ready PDFs into the user's chosen custom output folder (with collision-safe naming) when the user clicks **"Copy Ready (N)"**.
5. `reveal_in_folder(path: String) -> Result<(), String>`
   - Opens the OS file manager highlighting the specified file (or opens the folder directly if `path` is a directory) via `tauri-plugin-opener`.

---

## 4. Overall User Experience & Workflows

### Four Plain-English States
Non-technical users should never have to interpret PDF encryption internals:
- **Ready for RAG** *(Emerald)* — Unencrypted. No action required.
- **Restricted (No password needed)** *(Amber)* — Has a permissions/owner lock. Opens normally in viewers, which confuses users when RAG fails; clears in one click with no password.
- **Password Required** *(Amber)* — Protected with an open password. Prompts inline for the password the user knows.
- **Unreadable** *(Rose)* — Corrupted or not a valid PDF. Displays a plain-English explanation with an expandable *Details* disclosure.

### End-to-End Flow
1. **Input:** User drags and drops one or more PDFs and/or folders anywhere onto the window, or clicks **Choose PDFs** / **Choose Folder**.
   - Dropping additional files when a queue is already active appends only new (deduplicated) paths.
   - Non-PDF files in dropped selections/folders are skipped with a brief subtle notice (e.g., *"Skipped 2 non-PDF files"*).
2. **Triage:** Files are inspected immediately in parallel. A summary bar shows clickable filter pills (*All*, *Needs Action*, *Ready*, *Errors*).
3. **Unlocking:**
   - **Permissions-only files:** Single-click **Unlock** on a row, or **Unlock All Restricted (N)** in the summary bar.
   - **Password-protected files:** Enter password inline per row (`Enter` submits), or — when 2+ files require passwords — use the **Shared Password** bar to try one password across all remaining locked files in a single click. Files that match unlock immediately; files that don't remain `Password Required` with a subtle *"Didn't match shared password"* note so the user can enter their individual passwords.
4. **Output & Handoff:**
   - **Default (`Save beside original`):** Writes `<stem>_unlocked.pdf` next to the source file. If that filename exists, increments to `<stem>_unlocked (2).pdf`, `<stem>_unlocked (3).pdf`, etc. Source files are never modified.
   - **Custom Output Folder:** User picks a destination folder (e.g., `RAG_Ready/`). Unlocked files are written there as `<stem>_unlocked.pdf` (with collision numbering). When `ready` files are also in the queue, a **"Copy Ready (N)"** button in the footer lets the user copy those already-ready PDFs into the same folder (preserving `<stem>.pdf` with collision numbering) so they end up with one clean folder ready for RAG upload.
   - Each unlocked row transitions to **Unlocked** *(Emerald)* with a **Show in Folder** button. A footer **Open Folder** button appears once any file has been written to a custom folder.

---

## 5. Interface Design

### Visual System (JERMChart Alignment)
Follows `JERMChart/DESIGN.md` (**Chancery Ledger** light default + **Chancery Void** dark mode, auto-detecting OS preference on launch with a header toggle):

| Token | Chancery Ledger (Light) | Chancery Void (Dark) | Usage |
|---|---|---|---|
| `surface-bg` | `#f8fafc` | `#07090e` | Window background |
| `surface-panel` | `#ffffff` | `#0c1017` | Header, file rows, footer |
| `surface-card` | `#f1f5f9` | `#101622` | Summary bar, drop zone hover |
| `border-subtle` | `#e2e8f0` | `#1e2638` | Dividers, row borders |
| `border-strong` | `#cbd5e1` | `#2d374d` | Inputs, dashed drop zone |
| `text-primary` | `#0f172a` | `#f8fafc` | Filenames, headings |
| `text-muted` | `#475569` | `#94a3b8` | Paths, file sizes, hints |
| `accent-primary` | `#b45309` | `#d97706` | Primary CTA buttons |
| `accent-primary-hover` | `#92400e` | `#f59e0b` | Primary button hover |
| `status-success` | `#059669` | `#10b981` | Ready for RAG / Unlocked |
| `status-warning` | `#d97706` | `#f59e0b` | Restricted / Password Required |
| `status-danger` | `#e11d48` | `#f43f5e` | Unreadable / Wrong Password |

- **Typography:** System UI stack (`-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, 'Helvetica Neue', Arial, sans-serif`), `14px` bold app title, `12px` body/rows, `11px` paths/captions, `tabular-nums` for counts and file sizes.
- **Window Dimensions:** Default `760 × 560 px`, minimum `620 × 440 px`, resizable, single-screen layout (no sidebars, tabs, or settings dialogs).

### Layout States
1. **Empty State:** Slim header (logo, title, theme toggle) + centered dashed drop zone with **Choose PDFs** (primary amber) and **Choose Folder** (secondary) buttons + offline privacy reassurance footer.
2. **Active Queue State:**
   - **Header:** App mark + title, **+ Add Files**, **Clear**, theme toggle.
   - **Summary Bar:** Filter pills (*All*, *Needs Action*, *Ready*, *Errors*) on the left; contextual **Unlock All Restricted (N)** primary button on the right when applicable.
   - **Shared Password Bar:** Conditionally rendered *only* when 2+ files have status `password_required`. Compact single-row input with show/hide toggle + **Try on All Locked** button.
   - **Scrollable File List:** Clean rows showing filename, size, truncated parent path, status pill, and right-aligned action (checkmark, **Unlock**, inline password input + **Unlock**, **Show in Folder**, or expandable **Details**). Hovering a row reveals a subtle `×` button to remove it from the queue.
   - **Sticky Output Footer:** Radio toggle between *Beside original (`_unlocked.pdf`)* and *Output folder* picker; when custom folder mode is active, shows **Copy Ready (N)** (if `ready` files exist) and **Open Folder** (once any file is written/copied there).
3. **Full-Window Drag Overlay:** Dragging files over the active queue displays a translucent amber-bordered overlay so users can drop additional files anywhere without hunting for a button.

### Inline Error & Keyboard UX
- Wrong password keeps focus in the row's password input, highlights the input border in `status-danger`, and shows *"Incorrect password — please try again"* directly beneath (no modal alert popups).
- `Enter` submits the focused password input; `Tab` navigates cleanly across locked rows.

---

## 6. Error Handling, Security & Edge Cases

### `qpdf` Invocation Rules
- **Always pass `--` before file paths** so filenames starting with `-` cannot be interpreted as flags.
- **Always pipe passwords via `--password-file=-` on `stdin`** (never as CLI arguments, preventing exposure in OS process tables or logs).
- **Inspection command:** `qpdf --show-encryption --password-file=- -- <input>` with empty `stdin`:
  - `stdout` contains `File is not encrypted` → `ready`.
  - Exit `0` or `3` and `stdout` reports encryption → `restricted` (empty user password succeeded).
  - Exit `2` and `stderr` contains `invalid password` → `password_required`.
  - Any other error / timeout → `unreadable` with plain-English message and raw `stderr` in `errorDetails`.
- **Decryption command:** `qpdf --decrypt --password-file=- -- <input> <temp_output>`:
  - Exit `0` or `3` *(exit `3` = succeeded with minor PDF syntax warnings common in bank/government PDFs)* → atomically rename `<temp_output>` to final output path → `ok: true`.
  - Exit `2` and `stderr` contains `invalid password` → delete `<temp_output>`, return `errorKind: "wrong_password"`.
  - Any other failure or timeout → delete `<temp_output>`, return typed error (`permission_denied`, `corrupted`, `timeout`, or `io_error`).

### Safety & Resilience
- **Atomic writes:** Decryption always writes to `.<stem>.jermpdf.<pid>.<nonce>.tmp` in the target directory and atomically renames on success. Failed or cancelled runs leave zero partial files.
- **Read-only source folders:** If writing beside the original fails with permission denied, the UI surfaces a clear inline prompt: *"Cannot write to this folder — choose a custom Output Folder below."*
- **Folder scanning safeguards:** Ignores symlink loops, hidden VCS/system directories (`.git`, `node_modules`), and non-`.pdf` files (case-insensitive `.pdf` extension check).
- **Concurrency & Timeouts:** Async Tokio execution capped at 4 concurrent `qpdf` subprocesses with a 60-second per-file timeout so the UI remains responsive and malformed PDFs cannot hang the app.
- **Password memory hygiene:** Passwords are never logged, never persisted to disk, and cleared from React component state immediately upon successful unlock.

---

## 7. Testing Strategy

### Rust Backend (`cargo test`)
- **Unit tests (`scanner.rs`, `output.rs`):**
  - Recursive folder traversal, case-insensitive `.pdf` matching, non-PDF counting, canonical-path deduplication.
  - `_unlocked.pdf` suffixing, collision incrementing (`_unlocked (2).pdf`, `_unlocked (3).pdf`), custom output folder resolution.
- **Integration tests (`qpdf.rs`, `commands.rs`):**
  - Dynamically generate real fixture PDFs at test time using `qpdf` itself (no binary blobs committed to git):
    1. Plain unencrypted PDF
    2. Permissions-only encrypted PDF (owner password, empty user password, AES-256)
    3. User-password encrypted PDF (AES-256 R6)
    4. User-password encrypted PDF (RC4-128 legacy)
    5. Truncated/corrupted `.pdf` and plain-text file renamed to `.pdf`
  - Verify inspection classification for all 5 fixtures, wrong-password rejection with zero leftover temp files, successful decryption whose output re-inspects as `ready`, and exit-code-3 warning handling.

### Frontend (`vitest` + `@testing-library/react`)
- Mock Tauri `invoke` and event listeners to verify:
  - Empty state → Queue state transition on file pick/drop.
  - Filter pill counts and list filtering.
  - Single-file permissions-only unlock and batch *"Unlock All Restricted"*.
  - Inline wrong-password error message and input focus retention.
  - Shared-password bar visibility (only when 2+ files are `password_required`) and partial-match batch behavior.
  - Output mode switching (*Beside original* ↔ *Custom folder*) and **Copy Ready (N)** action.
