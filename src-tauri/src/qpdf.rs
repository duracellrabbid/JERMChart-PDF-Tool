use crate::models::{OutputMode, PdfInspection, PdfStatus, UnlockErrorKind, UnlockResult};
use crate::output::{make_temp_path, resolve_unlocked_path};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

const QPDF_TIMEOUT: Duration = Duration::from_secs(60);

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Resolves the bundled `qpdf` sidecar binary:
/// 1. Beside the current executable (Tauri bundled runtime: `qpdf[.exe]`)
/// 2. In `src-tauri/binaries/qpdf-<target>[.exe]` (local `cargo test` / dev)
/// 3. `qpdf` on system `PATH`
pub fn resolve_qpdf_binary() -> io::Result<PathBuf> {
    let exe_name = if cfg!(windows) { "qpdf.exe" } else { "qpdf" };

    if let Ok(curr_exe) = std::env::current_exe() {
        if let Some(dir) = curr_exe.parent() {
            let sibling = dir.join(exe_name);
            if sibling.is_file() {
                return Ok(sibling);
            }
        }
    }

    let dev_binaries = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries");
    if let Ok(entries) = fs::read_dir(&dev_binaries) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            let matches = if cfg!(windows) {
                name_str.starts_with("qpdf-") && name_str.ends_with(".exe")
            } else {
                name_str.starts_with("qpdf-") && !name_str.ends_with(".exe")
            };
            if matches && entry.path().is_file() {
                return Ok(entry.path());
            }
        }
    }

    Ok(PathBuf::from(exe_name))
}

struct QpdfOutput {
    code: i32,
    stdout: String,
    stderr: String,
}

async fn run_qpdf_with_timeout(
    qpdf_bin: &Path,
    args: &[&str],
    stdin_password: &str,
    timeout: Duration,
) -> Result<QpdfOutput, UnlockErrorKind> {
    let mut cmd = Command::new(qpdf_bin);
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd.spawn().map_err(|_| UnlockErrorKind::IoError)?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(stdin_password.as_bytes()).await;
        let _ = stdin.shutdown().await;
    }

    let output = tokio::time::timeout(timeout, child.wait_with_output())
        .await
        .map_err(|_| UnlockErrorKind::Timeout)?
        .map_err(|_| UnlockErrorKind::IoError)?;

    Ok(QpdfOutput {
        code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

fn extract_encryption_summary(stdout: &str) -> Option<String> {
    let r_line = stdout.lines().find(|l| l.trim_start().starts_with("R = "))?;
    let r_val = r_line.trim().trim_start_matches("R = ").trim();
    let label = match r_val {
        "2" => "RC4-40",
        "3" => "RC4-128",
        "4" => "AES-128 / RC4-128",
        "5" | "6" => "AES-256",
        other => return Some(format!("PDF Encryption (R={other})")),
    };
    Some(label.to_string())
}

pub async fn inspect_pdf(qpdf_bin: &Path, path: &Path) -> PdfInspection {
    inspect_pdf_with_timeout(qpdf_bin, path, QPDF_TIMEOUT).await
}

async fn inspect_pdf_with_timeout(qpdf_bin: &Path, path: &Path, timeout: Duration) -> PdfInspection {
    let path_str = path.to_string_lossy().into_owned();
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path_str.clone());
    let parent_dir = path
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let file_size_bytes = fs::metadata(path).map(|m| m.len()).unwrap_or(0);

    let args = ["--show-encryption", "--password-file=-", "--", &path_str];
    match run_qpdf_with_timeout(qpdf_bin, &args, "", timeout).await {
        Ok(out) => {
            if out.stdout.contains("File is not encrypted") && (out.code == 0 || out.code == 3) {
                PdfInspection {
                    path: path_str,
                    file_name,
                    parent_dir,
                    file_size_bytes,
                    status: PdfStatus::Ready,
                    encryption_summary: None,
                    error_message: None,
                    error_details: None,
                }
            } else if out.stdout.contains("Incorrect password supplied")
                || (out.code == 2 && out.stderr.to_ascii_lowercase().contains("invalid password"))
            {
                PdfInspection {
                    path: path_str,
                    file_name,
                    parent_dir,
                    file_size_bytes,
                    status: PdfStatus::PasswordRequired,
                    encryption_summary: extract_encryption_summary(&out.stdout),
                    error_message: None,
                    error_details: None,
                }
            } else if out.code == 0 || out.code == 3 {
                PdfInspection {
                    path: path_str,
                    file_name,
                    parent_dir,
                    file_size_bytes,
                    status: PdfStatus::Restricted,
                    encryption_summary: extract_encryption_summary(&out.stdout),
                    error_message: None,
                    error_details: None,
                }
            } else {
                PdfInspection {
                    path: path_str,
                    file_name,
                    parent_dir,
                    file_size_bytes,
                    status: PdfStatus::Unreadable,
                    encryption_summary: None,
                    error_message: Some("File is damaged or not a valid PDF.".to_string()),
                    error_details: Some(out.stderr.trim().to_string()),
                }
            }
        }
        Err(UnlockErrorKind::Timeout) => PdfInspection {
            path: path_str,
            file_name,
            parent_dir,
            file_size_bytes,
            status: PdfStatus::Unreadable,
            encryption_summary: None,
            error_message: Some("Timed out while inspecting this PDF.".to_string()),
            error_details: Some("qpdf exceeded the 60-second inspection timeout.".to_string()),
        },
        Err(_) => PdfInspection {
            path: path_str,
            file_name,
            parent_dir,
            file_size_bytes,
            status: PdfStatus::Unreadable,
            encryption_summary: None,
            error_message: Some("Could not run the PDF inspection engine.".to_string()),
            error_details: Some(format!("Failed to launch {}", qpdf_bin.display())),
        },
    }
}

pub async fn decrypt_pdf(
    qpdf_bin: &Path,
    source: &Path,
    password: &str,
    mode: &OutputMode,
) -> UnlockResult {
    decrypt_pdf_with_timeout(qpdf_bin, source, password, mode, QPDF_TIMEOUT).await
}

async fn decrypt_pdf_with_timeout(
    qpdf_bin: &Path,
    source: &Path,
    password: &str,
    mode: &OutputMode,
    timeout: Duration,
) -> UnlockResult {
    let source_str = source.to_string_lossy().into_owned();
    let final_path = match resolve_unlocked_path(source, mode) {
        Ok(p) => p,
        Err(e) => {
            let kind = if e.kind() == io::ErrorKind::PermissionDenied {
                UnlockErrorKind::PermissionDenied
            } else {
                UnlockErrorKind::IoError
            };
            let msg = if kind == UnlockErrorKind::PermissionDenied {
                "Cannot write to this folder — choose a custom Output Folder below.".to_string()
            } else {
                format!("Could not prepare output path: {e}")
            };
            return UnlockResult {
                source_path: source_str,
                ok: false,
                output_path: None,
                error_kind: Some(kind),
                error_message: Some(msg),
                error_details: Some(e.to_string()),
            };
        }
    };

    let temp_path = make_temp_path(final_path.path());
    let temp_str = temp_path.to_string_lossy().into_owned();
    let args = [
        "--decrypt",
        "--password-file=-",
        "--",
        &source_str,
        &temp_str,
    ];

    match run_qpdf_with_timeout(qpdf_bin, &args, password, timeout).await {
        Ok(out) if out.code == 0 || out.code == 3 => match fs::rename(&temp_path, final_path.path()) {
            Ok(_) => UnlockResult {
                source_path: source_str,
                ok: true,
                output_path: Some(final_path.path().to_string_lossy().into_owned()),
                error_kind: None,
                error_message: None,
                error_details: None,
            },
            Err(e) => {
                let _ = fs::remove_file(&temp_path);
                let kind = if e.kind() == io::ErrorKind::PermissionDenied {
                    UnlockErrorKind::PermissionDenied
                } else {
                    UnlockErrorKind::IoError
                };
                UnlockResult {
                    source_path: source_str,
                    ok: false,
                    output_path: None,
                    error_kind: Some(kind),
                    error_message: Some(
                        "Cannot write to this folder — choose a custom Output Folder below."
                            .to_string(),
                    ),
                    error_details: Some(e.to_string()),
                }
            }
        },
        Ok(out) => {
            let _ = fs::remove_file(&temp_path);
            let lower = out.stderr.to_ascii_lowercase();
            let (kind, msg) = if out.code == 2 && lower.contains("invalid password") {
                (
                    UnlockErrorKind::WrongPassword,
                    "Incorrect password — please try again.".to_string(),
                )
            } else if lower.contains("permission denied") || lower.contains("access is denied") {
                (
                    UnlockErrorKind::PermissionDenied,
                    "Cannot write to this folder — choose a custom Output Folder below.".to_string(),
                )
            } else {
                (
                    UnlockErrorKind::Corrupted,
                    "Could not decrypt this PDF — file may be damaged.".to_string(),
                )
            };
            UnlockResult {
                source_path: source_str,
                ok: false,
                output_path: None,
                error_kind: Some(kind),
                error_message: Some(msg),
                error_details: Some(out.stderr.trim().to_string()),
            }
        }
        Err(kind) => {
            let _ = fs::remove_file(&temp_path);
            let msg = match kind {
                UnlockErrorKind::Timeout => "Timed out while unlocking this PDF.".to_string(),
                _ => "Could not run the PDF decryption engine.".to_string(),
            };
            UnlockResult {
                source_path: source_str,
                ok: false,
                output_path: None,
                error_kind: Some(kind),
                error_message: Some(msg),
                error_details: None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{PdfStatus, UnlockErrorKind};
    use std::fs;
    use std::process::Command;
    use tempfile::tempdir;

    fn generate_fixtures(dir: &Path, qpdf: &Path) -> (PathBuf, PathBuf, PathBuf, PathBuf, PathBuf) {
        let plain = dir.join("plain.pdf");
        let restricted = dir.join("restricted.pdf");
        let user_aes256 = dir.join("user_aes256.pdf");
        let user_rc4 = dir.join("user_rc4.pdf");
        let corrupt = dir.join("corrupt.pdf");

        let status = Command::new(qpdf)
            .args(["--empty", "--", plain.to_str().unwrap()])
            .status()
            .expect("qpdf must run to generate plain fixture");
        assert!(status.success());

        // Permissions-only (empty user password, non-empty owner password)
        let status = Command::new(qpdf)
            .args([
                "--encrypt", "", "owner-secret", "256", "--",
                plain.to_str().unwrap(),
                restricted.to_str().unwrap(),
            ])
            .status()
            .unwrap();
        assert!(status.success());

        // User-password AES-256 (R=6)
        let status = Command::new(qpdf)
            .args([
                "--encrypt", "open123", "owner123", "256", "--",
                plain.to_str().unwrap(),
                user_aes256.to_str().unwrap(),
            ])
            .status()
            .unwrap();
        assert!(status.success());

        // User-password RC4-128 legacy (qpdf 11+ requires --allow-weak-crypto to emit RC4)
        let status = Command::new(qpdf)
            .args([
                "--allow-weak-crypto",
                "--encrypt", "legacy99", "owner99", "128", "--use-aes=n", "--",
                plain.to_str().unwrap(),
                user_rc4.to_str().unwrap(),
            ])
            .status()
            .unwrap();
        assert!(status.success());

        fs::write(&corrupt, b"this is definitely not a valid pdf").unwrap();

        (plain, restricted, user_aes256, user_rc4, corrupt)
    }

    #[tokio::test]
    async fn inspects_all_five_fixture_types_accurately() {
        let qpdf = resolve_qpdf_binary().expect("qpdf sidecar must exist (run `npm run fetch:qpdf`)");
        let dir = tempdir().unwrap();
        let (plain, restricted, user_aes256, user_rc4, corrupt) = generate_fixtures(dir.path(), &qpdf);

        assert_eq!(inspect_pdf(&qpdf, &plain).await.status, PdfStatus::Ready);
        assert_eq!(inspect_pdf(&qpdf, &restricted).await.status, PdfStatus::Restricted);
        assert_eq!(inspect_pdf(&qpdf, &user_aes256).await.status, PdfStatus::PasswordRequired);
        assert_eq!(inspect_pdf(&qpdf, &user_rc4).await.status, PdfStatus::PasswordRequired);
        assert_eq!(inspect_pdf(&qpdf, &corrupt).await.status, PdfStatus::Unreadable);
    }

    #[tokio::test]
    async fn decrypts_restricted_and_password_protected_and_rejects_wrong_password() {
        let qpdf = resolve_qpdf_binary().unwrap();
        let dir = tempdir().unwrap();
        let (_plain, restricted, user_aes256, user_rc4, _corrupt) = generate_fixtures(dir.path(), &qpdf);

        // 1. Restricted unlocks with empty password
        let r1 = decrypt_pdf(&qpdf, &restricted, "", &OutputMode::BesideOriginal).await;
        assert!(r1.ok, "restricted unlock failed: {:?}", r1);
        let out1 = PathBuf::from(r1.output_path.unwrap());
        assert_eq!(inspect_pdf(&qpdf, &out1).await.status, PdfStatus::Ready);

        // 2. Wrong password returns WrongPassword and leaves no .tmp files
        let bad = decrypt_pdf(&qpdf, &user_aes256, "wrongpass", &OutputMode::BesideOriginal).await;
        assert!(!bad.ok);
        assert_eq!(bad.error_kind, Some(UnlockErrorKind::WrongPassword));
        let leftover_tmp = fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().ends_with(".tmp"));
        assert!(!leftover_tmp, "temp file should be cleaned up on failure");

        // 3. Correct AES-256 and RC4-128 passwords succeed and produce Ready PDFs
        let r2 = decrypt_pdf(&qpdf, &user_aes256, "open123", &OutputMode::BesideOriginal).await;
        assert!(r2.ok);
        assert_eq!(
            inspect_pdf(&qpdf, Path::new(&r2.output_path.unwrap())).await.status,
            PdfStatus::Ready
        );

        let r3 = decrypt_pdf(&qpdf, &user_rc4, "legacy99", &OutputMode::BesideOriginal).await;
        assert!(r3.ok);
        assert_eq!(
            inspect_pdf(&qpdf, Path::new(&r3.output_path.unwrap())).await.status,
            PdfStatus::Ready
        );
    }

    #[test]
    fn extract_encryption_summary_covers_all_revisions() {
        assert_eq!(extract_encryption_summary("R = 2\n").as_deref(), Some("RC4-40"));
        assert_eq!(extract_encryption_summary("R = 3\n").as_deref(), Some("RC4-128"));
        assert_eq!(
            extract_encryption_summary("R = 4\n").as_deref(),
            Some("AES-128 / RC4-128")
        );
        assert_eq!(extract_encryption_summary("R = 5\n").as_deref(), Some("AES-256"));
        assert_eq!(extract_encryption_summary("R = 6\n").as_deref(), Some("AES-256"));
        assert_eq!(
            extract_encryption_summary("R = 9\n").as_deref(),
            Some("PDF Encryption (R=9)")
        );
        assert_eq!(extract_encryption_summary("File is not encrypted\n"), None);
    }

    #[tokio::test]
    async fn handles_missing_binary_corrupt_decrypt_and_bad_output_path() {
        let dir = tempdir().unwrap();
        let corrupt = dir.path().join("corrupt.pdf");
        let blocker = dir.path().join("blocker_file");
        fs::write(&corrupt, b"not a pdf").unwrap();
        fs::write(&blocker, b"file").unwrap();

        let missing_bin = Path::new("definitely-missing-qpdf-binary-xyz");

        // inspect_pdf fails to spawn binary (and handles root path with no file_name)
        let insp = inspect_pdf(missing_bin, &corrupt).await;
        assert_eq!(insp.status, PdfStatus::Unreadable);
        assert_eq!(
            insp.error_message.as_deref(),
            Some("Could not run the PDF inspection engine.")
        );
        let root_insp = inspect_pdf(missing_bin, Path::new("/")).await;
        assert_eq!(root_insp.file_name, "/");

        // decrypt_pdf fails to spawn binary
        let dec = decrypt_pdf(missing_bin, &corrupt, "", &OutputMode::BesideOriginal).await;
        assert!(!dec.ok);
        assert_eq!(dec.error_kind, Some(UnlockErrorKind::IoError));

        // decrypt_pdf fails when destination folder is a file
        let bad_out = decrypt_pdf(
            missing_bin,
            &corrupt,
            "",
            &OutputMode::CustomFolder {
                folder: blocker.to_string_lossy().into_owned(),
            },
        )
        .await;
        assert!(!bad_out.ok);
        assert_eq!(bad_out.error_kind, Some(UnlockErrorKind::IoError));

        // decrypt_pdf on corrupt PDF with real qpdf returns Corrupted
        let qpdf = resolve_qpdf_binary().unwrap();
        let cor = decrypt_pdf(&qpdf, &corrupt, "", &OutputMode::BesideOriginal).await;
        assert!(!cor.ok);
        assert_eq!(cor.error_kind, Some(UnlockErrorKind::Corrupted));
    }

    #[cfg(unix)]
    fn write_fake_qpdf(dir: &Path, name: &str, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let script = dir.join(name);
        fs::write(&script, format!("#!/bin/sh\n{body}\n")).unwrap();
        let mut perms = fs::metadata(&script).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&script, perms).unwrap();
        script
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn unix_fake_qpdf_covers_timeout_stderr_and_rename_errors() {
        let dir = tempdir().unwrap();
        let dummy = dir.path().join("dummy.pdf");
        fs::write(&dummy, b"%PDF-1.4").unwrap();

        // 1. Timeout during inspect and decrypt (`exec` prevents orphaned child sleep processes)
        let slow = write_fake_qpdf(dir.path(), "slow.sh", "exec sleep 2");
        let insp_to = inspect_pdf_with_timeout(&slow, &dummy, Duration::from_millis(50)).await;
        assert_eq!(insp_to.status, PdfStatus::Unreadable);
        assert_eq!(
            insp_to.error_message.as_deref(),
            Some("Timed out while inspecting this PDF.")
        );

        let dec_to = decrypt_pdf_with_timeout(
            &slow,
            &dummy,
            "",
            &OutputMode::BesideOriginal,
            Duration::from_millis(50),
        )
        .await;
        assert!(!dec_to.ok);
        assert_eq!(dec_to.error_kind, Some(UnlockErrorKind::Timeout));

        // 2. Exit 2 with "invalid password" on stderr during inspect
        let inv = write_fake_qpdf(dir.path(), "inv.sh", "echo 'invalid password' >&2; exit 2");
        let insp_pw = inspect_pdf(&inv, &dummy).await;
        assert_eq!(insp_pw.status, PdfStatus::PasswordRequired);

        // 3. Exit 2 with "permission denied" on stderr during decrypt
        let perm = write_fake_qpdf(dir.path(), "perm.sh", "echo 'permission denied' >&2; exit 2");
        let dec_perm = decrypt_pdf(&perm, &dummy, "", &OutputMode::BesideOriginal).await;
        assert!(!dec_perm.ok);
        assert_eq!(dec_perm.error_kind, Some(UnlockErrorKind::PermissionDenied));

        // 4. Exit 0 without writing temp file triggers fs::rename error
        let noop = write_fake_qpdf(dir.path(), "noop.sh", "exit 0");
        let dec_rn = decrypt_pdf(&noop, &dummy, "", &OutputMode::BesideOriginal).await;
        assert!(!dec_rn.ok);
        assert_eq!(dec_rn.error_kind, Some(UnlockErrorKind::IoError));

        // 5. Read-only parent directory triggers PermissionDenied when creating output subdir
        use std::os::unix::fs::PermissionsExt;
        let ro_dir = dir.path().join("readonly");
        fs::create_dir(&ro_dir).unwrap();
        let mut perms = fs::metadata(&ro_dir).unwrap().permissions();
        perms.set_mode(0o555);
        fs::set_permissions(&ro_dir, perms).unwrap();

        let dec_ro = decrypt_pdf(
            &noop,
            &dummy,
            "",
            &OutputMode::CustomFolder {
                folder: ro_dir.join("nested").to_string_lossy().into_owned(),
            },
        )
        .await;
        // Restore write permission so tempdir cleanup always succeeds
        let mut restore = fs::metadata(&ro_dir).unwrap().permissions();
        restore.set_mode(0o755);
        fs::set_permissions(&ro_dir, restore).unwrap();

        assert!(!dec_ro.ok);
        assert_eq!(dec_ro.error_kind, Some(UnlockErrorKind::PermissionDenied));
    }
}
