use crate::models::{OutputMode, PdfInspection, PdfStatus, UnlockErrorKind, UnlockResult};
use crate::output::{make_temp_path, resolve_unlocked_path, ReservedOutputPath};
use std::ffi::{CStr, CString};
use std::fs;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::Duration;

const QPDF_TIMEOUT: Duration = Duration::from_secs(60);
const DECRYPT_COMMIT_GRACE: Duration = Duration::from_secs(5);
const DECRYPT_RUNNING: u8 = 0;
const DECRYPT_COMMITTING: u8 = 1;
const DECRYPT_TIMED_OUT: u8 = 2;

struct QPdfHandle(qpdf_sys::qpdf_data);

impl QPdfHandle {
    fn new() -> Option<Self> {
        // SAFETY: `qpdf_init` takes no arguments and returns an owned handle or null on OOM.
        let ptr = unsafe { qpdf_sys::qpdf_init() };
        if ptr.is_null() {
            return None;
        }
        // SAFETY: `ptr` is non-null and exclusively owned by this handle.
        unsafe {
            qpdf_sys::qpdf_silence_errors(ptr);
            qpdf_sys::qpdf_set_suppress_warnings(ptr, qpdf_sys::QPDF_TRUE as qpdf_sys::QPDF_BOOL);
        }
        Some(Self(ptr))
    }

    fn take_error(&self) -> (qpdf_sys::qpdf_error_code_e, String) {
        // SAFETY: `self.0` is initialized and valid; returned error text is copied before any
        // subsequent libqpdf call can invalidate its internal buffer.
        unsafe {
            let err = qpdf_sys::qpdf_get_error(self.0);
            if err.is_null() {
                return (qpdf_sys::qpdf_error_code_e_qpdf_e_internal, String::new());
            }
            let code = qpdf_sys::qpdf_get_error_code(self.0, err);
            let text_ptr = qpdf_sys::qpdf_get_error_full_text(self.0, err);
            let text = if text_ptr.is_null() {
                String::new()
            } else {
                CStr::from_ptr(text_ptr).to_string_lossy().into_owned()
            };
            (code, text)
        }
    }

    fn check_error(
        &self,
        status: qpdf_sys::QPDF_ERROR_CODE,
    ) -> Result<(), (qpdf_sys::qpdf_error_code_e, String)> {
        let error_bit = qpdf_sys::QPDF_ERRORS as qpdf_sys::QPDF_ERROR_CODE;
        // SAFETY: `self.0` is a valid owned handle.
        let has_err = (status & error_bit) != 0 || unsafe { qpdf_sys::qpdf_has_error(self.0) } != 0;
        if has_err {
            Err(self.take_error())
        } else {
            Ok(())
        }
    }
}

impl Drop for QPdfHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` came from `qpdf_init` and is cleaned up exactly once here.
            // Drain any unhandled error so libqpdf does not emit a warning on cleanup.
            unsafe {
                if qpdf_sys::qpdf_has_error(self.0) != 0 {
                    let _ = qpdf_sys::qpdf_get_error(self.0);
                }
                qpdf_sys::qpdf_cleanup(&mut self.0);
            }
        }
    }
}

enum QpdfReadError {
    InvalidPassword,
    Damaged(String),
    IoError(String),
}

fn classify_read_error(code: qpdf_sys::qpdf_error_code_e, text: String) -> QpdfReadError {
    let lower = text.to_ascii_lowercase();
    if code == qpdf_sys::qpdf_error_code_e_qpdf_e_password
        || lower.contains("invalid password")
        || lower.contains("incorrect password")
    {
        QpdfReadError::InvalidPassword
    } else if code == qpdf_sys::qpdf_error_code_e_qpdf_e_system {
        QpdfReadError::IoError(text)
    } else {
        QpdfReadError::Damaged(text)
    }
}

fn read_pdf(path: &Path, password: &str) -> Result<QPdfHandle, QpdfReadError> {
    let path_str = path.to_string_lossy();
    let c_path = CString::new(path_str.as_ref())
        .map_err(|_| QpdfReadError::IoError("Invalid path containing NUL byte.".to_string()))?;
    let c_password = CString::new(password).map_err(|_| QpdfReadError::InvalidPassword)?;
    let handle = QPdfHandle::new()
        .ok_or_else(|| QpdfReadError::IoError("Failed to initialize PDF engine.".to_string()))?;

    // SAFETY: `handle.0`, `c_path`, and `c_password` are valid and null-terminated for this call.
    let status = unsafe { qpdf_sys::qpdf_read(handle.0, c_path.as_ptr(), c_password.as_ptr()) };
    handle
        .check_error(status)
        .map_err(|(code, text)| classify_read_error(code, text))?;

    Ok(handle)
}

fn is_encrypted(handle: &QPdfHandle) -> bool {
    // SAFETY: `handle.0` has completed a successful `qpdf_read`.
    unsafe { qpdf_sys::qpdf_is_encrypted(handle.0) != 0 }
}

fn base_inspection(path: &Path, status: PdfStatus) -> PdfInspection {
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

    PdfInspection {
        path: path_str,
        file_name,
        parent_dir,
        file_size_bytes,
        status,
        error_message: None,
        error_details: None,
    }
}

fn unreadable_inspection(path: &Path, message: &str, details: Option<String>) -> PdfInspection {
    let mut insp = base_inspection(path, PdfStatus::Unreadable);
    insp.error_message = Some(message.to_string());
    insp.error_details = details;
    insp
}

fn inspect_pdf_sync(path: &Path) -> PdfInspection {
    match read_pdf(path, "") {
        Ok(handle) if !is_encrypted(&handle) => base_inspection(path, PdfStatus::Ready),
        Ok(_) => base_inspection(path, PdfStatus::Restricted),
        Err(QpdfReadError::InvalidPassword) => base_inspection(path, PdfStatus::PasswordRequired),
        Err(QpdfReadError::Damaged(details) | QpdfReadError::IoError(details)) => {
            unreadable_inspection(
                path,
                "File is damaged or not a valid PDF.",
                Some(details.trim().to_string()),
            )
        }
    }
}

pub async fn inspect_pdf(path: &Path) -> PdfInspection {
    let owned = path.to_path_buf();
    let mut join = tokio::task::spawn_blocking(move || inspect_pdf_sync(&owned));
    await_inspect_join(path, QPDF_TIMEOUT, &mut join).await
}

async fn await_inspect_join(
    path: &Path,
    timeout: Duration,
    join: &mut tokio::task::JoinHandle<PdfInspection>,
) -> PdfInspection {
    match tokio::time::timeout(timeout, join).await {
        Ok(Ok(inspection)) => inspection,
        Ok(Err(join_err)) => unreadable_inspection(
            path,
            "Could not run the PDF inspection engine.",
            Some(join_err.to_string()),
        ),
        Err(_) => unreadable_inspection(
            path,
            "Timed out while inspecting this PDF.",
            Some("qpdf exceeded the 60-second inspection timeout.".to_string()),
        ),
    }
}

fn failed_unlock(
    source: &Path,
    kind: UnlockErrorKind,
    message: &str,
    details: Option<String>,
) -> UnlockResult {
    UnlockResult {
        source_path: source.to_string_lossy().into_owned(),
        ok: false,
        output_path: None,
        error_kind: Some(kind),
        error_message: Some(message.to_string()),
        error_details: details,
    }
}

fn is_permission_denied_text(lower: &str) -> bool {
    lower.contains("permission denied") || lower.contains("access is denied")
}

fn reserve_output(source: &Path, mode: &OutputMode) -> Result<ReservedOutputPath, UnlockResult> {
    resolve_unlocked_path(source, mode).map_err(|e| {
        let (kind, msg) = if e.kind() == io::ErrorKind::PermissionDenied {
            (
                UnlockErrorKind::PermissionDenied,
                "Cannot write to this folder — choose a custom Output Folder below.".to_string(),
            )
        } else {
            (
                UnlockErrorKind::IoError,
                format!("Could not prepare output path: {e}"),
            )
        };
        failed_unlock(source, kind, &msg, Some(e.to_string()))
    })
}

fn classify_write_error(
    code: qpdf_sys::qpdf_error_code_e,
    details: &str,
) -> (UnlockErrorKind, &'static str) {
    let lower = details.to_ascii_lowercase();
    if is_permission_denied_text(&lower) {
        (
            UnlockErrorKind::PermissionDenied,
            "Cannot write to this folder — choose a custom Output Folder below.",
        )
    } else if code == qpdf_sys::qpdf_error_code_e_qpdf_e_system {
        (
            UnlockErrorKind::IoError,
            "Could not read or write PDF data — check that the source file and output folder are accessible.",
        )
    } else {
        (
            UnlockErrorKind::Corrupted,
            "Could not decrypt this PDF — file may be damaged.",
        )
    }
}

fn write_decrypted(handle: &QPdfHandle, temp_path: &Path) -> Result<(), (UnlockErrorKind, &'static str, String)> {
    let temp_str = temp_path.to_string_lossy();
    let c_temp = CString::new(temp_str.as_ref()).map_err(|_| {
        (
            UnlockErrorKind::IoError,
            "Could not prepare output path.",
            "Invalid output path containing NUL byte.".to_string(),
        )
    })?;

    // SAFETY: `handle.0` is loaded via `qpdf_read` and `c_temp` is valid and null-terminated.
    let init_status = unsafe { qpdf_sys::qpdf_init_write(handle.0, c_temp.as_ptr()) };
    handle.check_error(init_status).map_err(|(code, text)| {
        let (kind, msg) = classify_write_error(code, &text);
        (kind, msg, text.trim().to_string())
    })?;

    // SAFETY: `qpdf_set_preserve_encryption` must follow `qpdf_init_write` so write options persist.
    unsafe {
        qpdf_sys::qpdf_set_preserve_encryption(handle.0, qpdf_sys::QPDF_FALSE as qpdf_sys::QPDF_BOOL);
    }

    // SAFETY: `handle.0` is initialized for writing to `temp_path`.
    let write_status = unsafe { qpdf_sys::qpdf_write(handle.0) };
    handle.check_error(write_status).map_err(|(code, text)| {
        let (kind, msg) = classify_write_error(code, &text);
        (kind, msg, text.trim().to_string())
    })
}

fn rename_temp_output(source: &Path, temp_path: &Path, final_path: &Path) -> UnlockResult {
    match fs::rename(temp_path, final_path) {
        Ok(()) => UnlockResult {
            source_path: source.to_string_lossy().into_owned(),
            ok: true,
            output_path: Some(final_path.to_string_lossy().into_owned()),
            error_kind: None,
            error_message: None,
            error_details: None,
        },
        Err(e) => {
            let _ = fs::remove_file(temp_path);
            let kind = if e.kind() == io::ErrorKind::PermissionDenied {
                UnlockErrorKind::PermissionDenied
            } else {
                UnlockErrorKind::IoError
            };
            failed_unlock(
                source,
                kind,
                "Cannot write to this folder — choose a custom Output Folder below.",
                Some(e.to_string()),
            )
        }
    }
}

fn map_read_unlock_error(source: &Path, err: QpdfReadError) -> UnlockResult {
    match err {
        QpdfReadError::InvalidPassword => failed_unlock(
            source,
            UnlockErrorKind::WrongPassword,
            "Incorrect password — please try again.",
            None,
        ),
        QpdfReadError::IoError(details) => {
            let kind = if is_permission_denied_text(&details.to_ascii_lowercase()) {
                UnlockErrorKind::PermissionDenied
            } else {
                UnlockErrorKind::IoError
            };
            failed_unlock(
                source,
                kind,
                "Could not read this PDF.",
                Some(details.trim().to_string()),
            )
        }
        QpdfReadError::Damaged(details) => failed_unlock(
            source,
            UnlockErrorKind::Corrupted,
            "Could not decrypt this PDF — file may be damaged.",
            Some(details.trim().to_string()),
        ),
    }
}

fn timeout_unlock(source: &Path) -> UnlockResult {
    failed_unlock(
        source,
        UnlockErrorKind::Timeout,
        "Timed out while unlocking this PDF.",
        None,
    )
}

fn decrypt_pdf_sync(
    source: &Path,
    password: &str,
    mode: &OutputMode,
    state: &AtomicU8,
) -> UnlockResult {
    let final_path = match reserve_output(source, mode) {
        Ok(p) => p,
        Err(res) => return res,
    };

    let temp_path = make_temp_path(final_path.path());
    let handle = match read_pdf(source, password) {
        Ok(h) => h,
        Err(err) => return map_read_unlock_error(source, err),
    };

    let write_res = write_decrypted(&handle, &temp_path);
    // Drop handle before renaming or deleting temp_path so Windows releases open file handles.
    drop(handle);

    if let Err((kind, msg, details)) = write_res {
        let _ = fs::remove_file(&temp_path);
        return failed_unlock(source, kind, msg, Some(details));
    }

    if state
        .compare_exchange(
            DECRYPT_RUNNING,
            DECRYPT_COMMITTING,
            Ordering::AcqRel,
            Ordering::Acquire,
        )
        .is_err()
    {
        let _ = fs::remove_file(&temp_path);
        return timeout_unlock(source);
    }

    rename_temp_output(source, &temp_path, final_path.path())
}

pub async fn decrypt_pdf(source: &Path, password: &str, mode: &OutputMode) -> UnlockResult {
    let owned_source = source.to_path_buf();
    let owned_password = password.to_string();
    let owned_mode = mode.clone();
    let state = Arc::new(AtomicU8::new(DECRYPT_RUNNING));
    let worker_state = Arc::clone(&state);
    let mut join = tokio::task::spawn_blocking(move || {
        decrypt_pdf_sync(&owned_source, &owned_password, &owned_mode, &worker_state)
    });
    await_decrypt_join(source, QPDF_TIMEOUT, &state, &mut join).await
}

fn map_decrypt_join(
    source: &Path,
    joined: Result<UnlockResult, tokio::task::JoinError>,
) -> UnlockResult {
    match joined {
        Ok(result) => result,
        Err(join_err) => failed_unlock(
            source,
            UnlockErrorKind::IoError,
            "Could not run the PDF decryption engine.",
            Some(join_err.to_string()),
        ),
    }
}

async fn resolve_decrypt_timeout(
    source: &Path,
    state: &AtomicU8,
    join: &mut tokio::task::JoinHandle<UnlockResult>,
) -> UnlockResult {
    if state
        .compare_exchange(
            DECRYPT_RUNNING,
            DECRYPT_TIMED_OUT,
            Ordering::AcqRel,
            Ordering::Acquire,
        )
        .is_ok()
    {
        return timeout_unlock(source);
    }

    // Worker already entered DECRYPT_COMMITTING; wait briefly for its rename outcome.
    match tokio::time::timeout(DECRYPT_COMMIT_GRACE, join).await {
        Ok(joined) => map_decrypt_join(source, joined),
        Err(_) => timeout_unlock(source),
    }
}

async fn await_decrypt_join(
    source: &Path,
    timeout: Duration,
    state: &AtomicU8,
    join: &mut tokio::task::JoinHandle<UnlockResult>,
) -> UnlockResult {
    match tokio::time::timeout(timeout, &mut *join).await {
        Ok(joined) => map_decrypt_join(source, joined),
        Err(_) => resolve_decrypt_timeout(source, state, join).await,
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;
    use std::path::PathBuf;

    pub(crate) enum EncryptionSpec<'a> {
        None,
        R2 { user: &'a str, owner: &'a str },
        R3 { user: &'a str, owner: &'a str },
        R4Aes { user: &'a str, owner: &'a str },
        R5 { user: &'a str, owner: &'a str },
        R6 { user: &'a str, owner: &'a str },
    }

    pub(crate) fn write_fixture_pdf(path: &Path, spec: EncryptionSpec<'_>) {
        let handle = QPdfHandle::new().expect("qpdf_init must succeed");
        let c_path = CString::new(path.to_string_lossy().as_ref()).unwrap();

        unsafe {
            handle
                .check_error(qpdf_sys::qpdf_empty_pdf(handle.0))
                .expect("qpdf_empty_pdf must succeed");
            handle
                .check_error(qpdf_sys::qpdf_init_write(handle.0, c_path.as_ptr()))
                .expect("qpdf_init_write must succeed");

            match spec {
                EncryptionSpec::None => {}
                EncryptionSpec::R2 { user, owner } => {
                    let u = CString::new(user).unwrap();
                    let o = CString::new(owner).unwrap();
                    qpdf_sys::qpdf_set_r2_encryption_parameters_insecure(
                        handle.0,
                        u.as_ptr(),
                        o.as_ptr(),
                        1,
                        1,
                        1,
                        1,
                    );
                }
                EncryptionSpec::R3 { user, owner } => {
                    let u = CString::new(user).unwrap();
                    let o = CString::new(owner).unwrap();
                    qpdf_sys::qpdf_set_r3_encryption_parameters_insecure(
                        handle.0,
                        u.as_ptr(),
                        o.as_ptr(),
                        1,
                        1,
                        1,
                        1,
                        1,
                        1,
                        qpdf_sys::qpdf_r3_print_e_qpdf_r3p_full,
                    );
                }
                EncryptionSpec::R4Aes { user, owner } => {
                    let u = CString::new(user).unwrap();
                    let o = CString::new(owner).unwrap();
                    qpdf_sys::qpdf_set_r4_encryption_parameters_insecure(
                        handle.0,
                        u.as_ptr(),
                        o.as_ptr(),
                        1,
                        1,
                        1,
                        1,
                        1,
                        1,
                        qpdf_sys::qpdf_r3_print_e_qpdf_r3p_full,
                        1,
                        1,
                    );
                }
                EncryptionSpec::R5 { user, owner } => {
                    let u = CString::new(user).unwrap();
                    let o = CString::new(owner).unwrap();
                    qpdf_sys::qpdf_set_r5_encryption_parameters2(
                        handle.0,
                        u.as_ptr(),
                        o.as_ptr(),
                        1,
                        1,
                        1,
                        1,
                        1,
                        1,
                        qpdf_sys::qpdf_r3_print_e_qpdf_r3p_full,
                        1,
                    );
                }
                EncryptionSpec::R6 { user, owner } => {
                    let u = CString::new(user).unwrap();
                    let o = CString::new(owner).unwrap();
                    qpdf_sys::qpdf_set_r6_encryption_parameters2(
                        handle.0,
                        u.as_ptr(),
                        o.as_ptr(),
                        1,
                        1,
                        1,
                        1,
                        1,
                        1,
                        qpdf_sys::qpdf_r3_print_e_qpdf_r3p_full,
                        1,
                    );
                }
            }

            handle
                .check_error(qpdf_sys::qpdf_write(handle.0))
                .expect("qpdf_write must succeed");
        }
    }

    pub(crate) fn generate_fixtures(dir: &Path) -> (PathBuf, PathBuf, PathBuf, PathBuf, PathBuf) {
        let plain = dir.join("plain.pdf");
        let restricted = dir.join("restricted.pdf");
        let user_aes256 = dir.join("user_aes256.pdf");
        let user_rc4 = dir.join("user_rc4.pdf");
        let corrupt = dir.join("corrupt.pdf");

        write_fixture_pdf(&plain, EncryptionSpec::None);
        write_fixture_pdf(
            &restricted,
            EncryptionSpec::R6 {
                user: "",
                owner: "owner-secret",
            },
        );
        write_fixture_pdf(
            &user_aes256,
            EncryptionSpec::R6 {
                user: "open123",
                owner: "owner123",
            },
        );
        write_fixture_pdf(
            &user_rc4,
            EncryptionSpec::R3 {
                user: "legacy99",
                owner: "owner99",
            },
        );
        fs::write(&corrupt, b"this is definitely not a valid pdf").unwrap();

        (plain, restricted, user_aes256, user_rc4, corrupt)
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{generate_fixtures, write_fixture_pdf, EncryptionSpec};
    use super::*;
    use crate::models::{PdfStatus, UnlockErrorKind};
    use std::path::PathBuf;
    use tempfile::tempdir;

    struct TimeoutGate {
        entered: tokio::sync::oneshot::Sender<()>,
        release: std::sync::mpsc::Receiver<()>,
    }

    impl TimeoutGate {
        fn channel() -> (
            Self,
            tokio::sync::oneshot::Receiver<()>,
            std::sync::mpsc::SyncSender<()>,
        ) {
            let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
            let (release_tx, release_rx) = std::sync::mpsc::sync_channel(1);
            (
                Self {
                    entered: entered_tx,
                    release: release_rx,
                },
                entered_rx,
                release_tx,
            )
        }

        fn pause(self) {
            let _ = self.entered.send(());
            let _ = self.release.recv();
        }
    }

    #[tokio::test]
    async fn inspects_all_five_fixture_types_accurately() {
        let dir = tempdir().unwrap();
        let (plain, restricted, user_aes256, user_rc4, corrupt) = generate_fixtures(dir.path());

        assert_eq!(inspect_pdf(&plain).await.status, PdfStatus::Ready);
        let rest_insp = inspect_pdf(&restricted).await;
        assert_eq!(rest_insp.status, PdfStatus::Restricted);

        let aes_insp = inspect_pdf(&user_aes256).await;
        assert_eq!(aes_insp.status, PdfStatus::PasswordRequired);
        assert!(aes_insp.error_message.is_none());
        assert!(aes_insp.error_details.is_none());

        assert_eq!(
            inspect_pdf(&user_rc4).await.status,
            PdfStatus::PasswordRequired
        );
        let corrupt_insp = inspect_pdf(&corrupt).await;
        assert_eq!(corrupt_insp.status, PdfStatus::Unreadable);
        assert_eq!(
            corrupt_insp.error_message.as_deref(),
            Some("File is damaged or not a valid PDF.")
        );
        assert!(corrupt_insp.error_details.is_some());
    }

    #[tokio::test]
    async fn inspects_restricted_pdfs_for_all_supported_revisions() {
        let dir = tempdir().unwrap();
        let cases = [
            (
                "r2.pdf",
                EncryptionSpec::R2 {
                    user: "",
                    owner: "o",
                },
            ),
            (
                "r3.pdf",
                EncryptionSpec::R3 {
                    user: "",
                    owner: "o",
                },
            ),
            (
                "r4.pdf",
                EncryptionSpec::R4Aes {
                    user: "",
                    owner: "o",
                },
            ),
            (
                "r5.pdf",
                EncryptionSpec::R5 {
                    user: "",
                    owner: "o",
                },
            ),
            (
                "r6.pdf",
                EncryptionSpec::R6 {
                    user: "",
                    owner: "o",
                },
            ),
        ];

        for (name, spec) in cases {
            let p = dir.path().join(name);
            write_fixture_pdf(&p, spec);
            let insp = inspect_pdf(&p).await;
            assert_eq!(insp.status, PdfStatus::Restricted, "failed for {name}");
        }
    }

    #[tokio::test]
    async fn decrypts_beside_original_and_custom_folder_and_rejects_wrong_password() {
        let dir = tempdir().unwrap();
        let out_dir = tempdir().unwrap();
        let (_plain, restricted, user_aes256, user_rc4, _corrupt) = generate_fixtures(dir.path());

        let r1 = decrypt_pdf(&restricted, "", &OutputMode::BesideOriginal).await;
        assert!(r1.ok, "restricted unlock failed: {:?}", r1);
        let out1 = PathBuf::from(r1.output_path.unwrap());
        assert_eq!(inspect_pdf(&out1).await.status, PdfStatus::Ready);

        let wrong_secret = "super-wrong-secret-999";
        let bad = decrypt_pdf(&user_aes256, wrong_secret, &OutputMode::BesideOriginal).await;
        assert!(!bad.ok);
        assert_eq!(bad.error_kind, Some(UnlockErrorKind::WrongPassword));
        assert!(!bad
            .error_message
            .as_deref()
            .unwrap_or_default()
            .contains(wrong_secret));
        assert!(!bad
            .error_details
            .as_deref()
            .unwrap_or_default()
            .contains(wrong_secret));
        let leftover_tmp = fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().ends_with(".tmp"));
        assert!(!leftover_tmp, "temp file should be cleaned up on failure");

        let custom_mode = OutputMode::CustomFolder {
            folder: out_dir.path().to_string_lossy().into_owned(),
        };
        let r2 = decrypt_pdf(&user_aes256, "open123", &custom_mode).await;
        assert!(r2.ok, "aes256 unlock failed: {:?}", r2);
        let out2 = PathBuf::from(r2.output_path.unwrap());
        assert_eq!(out2.parent(), Some(out_dir.path()));
        assert_eq!(inspect_pdf(&out2).await.status, PdfStatus::Ready);

        let r3 = decrypt_pdf(&user_rc4, "legacy99", &OutputMode::BesideOriginal).await;
        assert!(r3.ok, "rc4 unlock failed: {:?}", r3);
        assert_eq!(
            inspect_pdf(Path::new(&r3.output_path.unwrap())).await.status,
            PdfStatus::Ready
        );
    }

    #[tokio::test]
    async fn handles_unicode_paths_corrupt_decrypt_missing_file_and_bad_output_path() {
        let dir = tempdir().unwrap();
        let unicode_src = dir.path().join("café_résumé.pdf");
        write_fixture_pdf(
            &unicode_src,
            EncryptionSpec::R6 {
                user: "pw",
                owner: "own",
            },
        );
        assert_eq!(
            inspect_pdf(&unicode_src).await.status,
            PdfStatus::PasswordRequired
        );
        let unicode_ok = decrypt_pdf(&unicode_src, "pw", &OutputMode::BesideOriginal).await;
        assert!(unicode_ok.ok, "unicode path unlock failed: {:?}", unicode_ok);
        assert_eq!(
            inspect_pdf(Path::new(&unicode_ok.output_path.unwrap()))
                .await
                .status,
            PdfStatus::Ready
        );

        let corrupt = dir.path().join("corrupt.pdf");
        let blocker = dir.path().join("blocker_file");
        fs::write(&corrupt, b"not a pdf").unwrap();
        fs::write(&blocker, b"file").unwrap();

        let bad_out = decrypt_pdf(
            &corrupt,
            "",
            &OutputMode::CustomFolder {
                folder: blocker.to_string_lossy().into_owned(),
            },
        )
        .await;
        assert!(!bad_out.ok);
        assert_eq!(bad_out.error_kind, Some(UnlockErrorKind::IoError));

        let cor = decrypt_pdf(&corrupt, "", &OutputMode::BesideOriginal).await;
        assert!(!cor.ok);
        assert_eq!(cor.error_kind, Some(UnlockErrorKind::Corrupted));

        let missing = dir.path().join("does_not_exist.pdf");
        let miss_insp = inspect_pdf(&missing).await;
        assert_eq!(miss_insp.status, PdfStatus::Unreadable);
        let miss_dec = decrypt_pdf(&missing, "", &OutputMode::BesideOriginal).await;
        assert!(!miss_dec.ok);
        assert_eq!(miss_dec.error_kind, Some(UnlockErrorKind::IoError));

        let root_insp = inspect_pdf(Path::new("/")).await;
        assert_eq!(root_insp.file_name, "/");
        assert_eq!(root_insp.status, PdfStatus::Unreadable);
    }

    #[tokio::test]
    async fn rejects_nul_byte_password_and_classifies_errors() {
        let dir = tempdir().unwrap();
        let locked = dir.path().join("locked.pdf");
        write_fixture_pdf(
            &locked,
            EncryptionSpec::R6 {
                user: "abc",
                owner: "own",
            },
        );

        let nul_pw = "abc\0secret";
        let res = decrypt_pdf(&locked, nul_pw, &OutputMode::BesideOriginal).await;
        assert!(!res.ok);
        assert_eq!(res.error_kind, Some(UnlockErrorKind::WrongPassword));
        assert!(res.error_details.is_none());

        assert!(matches!(
            classify_read_error(
                qpdf_sys::qpdf_error_code_e_qpdf_e_password,
                "anything".into()
            ),
            QpdfReadError::InvalidPassword
        ));
        assert!(matches!(
            classify_read_error(
                qpdf_sys::qpdf_error_code_e_qpdf_e_damaged_pdf,
                "Incorrect password supplied".into()
            ),
            QpdfReadError::InvalidPassword
        ));
        assert!(matches!(
            classify_read_error(
                qpdf_sys::qpdf_error_code_e_qpdf_e_system,
                "open failed".into()
            ),
            QpdfReadError::IoError(_)
        ));
        assert_eq!(
            classify_write_error(
                qpdf_sys::qpdf_error_code_e_qpdf_e_system,
                "Access is denied"
            )
            .0,
            UnlockErrorKind::PermissionDenied
        );
        assert_eq!(
            classify_write_error(qpdf_sys::qpdf_error_code_e_qpdf_e_system, "disk full"),
            (
                UnlockErrorKind::IoError,
                "Could not read or write PDF data — check that the source file and output folder are accessible.",
            )
        );
        assert_eq!(
            classify_write_error(qpdf_sys::qpdf_error_code_e_qpdf_e_damaged_pdf, "bad xref").0,
            UnlockErrorKind::Corrupted
        );

        let handle = QPdfHandle::new().unwrap();
        assert!(handle.check_error(0).is_ok());
        assert_eq!(
            handle.take_error().0,
            qpdf_sys::qpdf_error_code_e_qpdf_e_internal
        );

        let missing_temp = dir.path().join("never_created.tmp");
        let target = dir.path().join("target.pdf");
        let rename_err = rename_temp_output(&locked, &missing_temp, &target);
        assert!(!rename_err.ok);
        assert_eq!(rename_err.error_kind, Some(UnlockErrorKind::IoError));

        let perm_read = map_read_unlock_error(
            &locked,
            QpdfReadError::IoError("permission denied".to_string()),
        );
        assert_eq!(perm_read.error_kind, Some(UnlockErrorKind::PermissionDenied));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn unix_readonly_dir_returns_permission_denied() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempdir().unwrap();
        let plain = dir.path().join("plain.pdf");
        write_fixture_pdf(&plain, EncryptionSpec::None);

        let ro_dir = dir.path().join("readonly");
        fs::create_dir(&ro_dir).unwrap();
        let mut perms = fs::metadata(&ro_dir).unwrap().permissions();
        perms.set_mode(0o555);
        fs::set_permissions(&ro_dir, perms).unwrap();

        let dec_ro = decrypt_pdf(
            &plain,
            "",
            &OutputMode::CustomFolder {
                folder: ro_dir.join("nested").to_string_lossy().into_owned(),
            },
        )
        .await;

        let mut restore = fs::metadata(&ro_dir).unwrap().permissions();
        restore.set_mode(0o755);
        fs::set_permissions(&ro_dir, restore).unwrap();

        assert!(!dec_ro.ok);
        assert_eq!(dec_ro.error_kind, Some(UnlockErrorKind::PermissionDenied));
    }

    #[tokio::test]
    async fn inspect_pdf_with_timeout_returns_unreadable_timeout() {
        let dir = tempdir().unwrap();
        let plain = dir.path().join("plain.pdf");
        write_fixture_pdf(&plain, EncryptionSpec::None);

        let (gate, entered_rx, release_tx) = TimeoutGate::channel();
        let owned = plain.clone();
        let mut join = tokio::task::spawn_blocking(move || {
            gate.pause();
            inspect_pdf_sync(&owned)
        });
        entered_rx.await.unwrap();

        let insp = await_inspect_join(&plain, Duration::ZERO, &mut join).await;
        assert_eq!(insp.status, PdfStatus::Unreadable);
        assert!(insp
            .error_message
            .as_deref()
            .unwrap_or_default()
            .contains("Timed out"));

        release_tx.send(()).unwrap();
        assert_eq!(join.await.unwrap().status, PdfStatus::Ready);
    }

    #[tokio::test]
    async fn decrypt_pdf_with_timeout_prevents_ghost_output() {
        let dir = tempdir().unwrap();
        let plain = dir.path().join("plain.pdf");
        write_fixture_pdf(&plain, EncryptionSpec::None);

        let (gate, entered_rx, release_tx) = TimeoutGate::channel();
        let state = Arc::new(AtomicU8::new(DECRYPT_RUNNING));
        let worker_state = Arc::clone(&state);
        let owned = plain.clone();
        let mut join = tokio::task::spawn_blocking(move || {
            gate.pause();
            decrypt_pdf_sync(&owned, "", &OutputMode::BesideOriginal, &worker_state)
        });
        entered_rx.await.unwrap();

        let res = await_decrypt_join(&plain, Duration::ZERO, &state, &mut join).await;
        assert!(!res.ok);
        assert_eq!(res.error_kind, Some(UnlockErrorKind::Timeout));
        assert!(res.output_path.is_none());
        assert_eq!(state.load(Ordering::Acquire), DECRYPT_TIMED_OUT);

        release_tx.send(()).unwrap();
        let worker_res = join.await.unwrap();
        assert!(!worker_res.ok);
        assert_eq!(worker_res.error_kind, Some(UnlockErrorKind::Timeout));
        assert!(!dir.path().join("plain_unlocked.pdf").exists());
        let leftover_tmp = fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().ends_with(".tmp"));
        assert!(!leftover_tmp, "temp file should be cleaned up after timeout");
    }

    #[tokio::test]
    async fn resolve_decrypt_timeout_returns_worker_result_when_committing() {
        let dir = tempdir().unwrap();
        let plain = dir.path().join("plain.pdf");
        let expected_out = dir.path().join("plain_unlocked.pdf");
        let expected_out_str = expected_out.to_string_lossy().into_owned();
        let worker_out = expected_out_str.clone();
        let worker_src = plain.to_string_lossy().into_owned();

        let state = AtomicU8::new(DECRYPT_COMMITTING);
        let (gate, entered_rx, release_tx) = TimeoutGate::channel();
        let mut join = tokio::task::spawn_blocking(move || {
            gate.pause();
            UnlockResult {
                source_path: worker_src,
                ok: true,
                output_path: Some(worker_out),
                error_kind: None,
                error_message: None,
                error_details: None,
            }
        });
        entered_rx.await.unwrap();
        release_tx.send(()).unwrap();

        let res = resolve_decrypt_timeout(&plain, &state, &mut join).await;
        assert!(res.ok);
        assert_eq!(res.output_path.as_deref(), Some(expected_out_str.as_str()));
        assert_eq!(state.load(Ordering::Acquire), DECRYPT_COMMITTING);
    }

    #[test]
    fn decrypt_pdf_sync_respects_timed_out_state_and_removes_temp() {
        let dir = tempdir().unwrap();
        let plain = dir.path().join("plain.pdf");
        write_fixture_pdf(&plain, EncryptionSpec::None);

        let state = AtomicU8::new(DECRYPT_TIMED_OUT);
        let res = decrypt_pdf_sync(&plain, "", &OutputMode::BesideOriginal, &state);
        assert!(!res.ok);
        assert_eq!(res.error_kind, Some(UnlockErrorKind::Timeout));
        assert!(res.output_path.is_none());
        assert!(!dir.path().join("plain_unlocked.pdf").exists());
        let leftover_tmp = fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().ends_with(".tmp"));
        assert!(!leftover_tmp, "temp file should be removed when timed out");
    }

    #[test]
    fn write_decrypted_handles_edge_cases() {
        let dir = tempdir().unwrap();
        let plain = dir.path().join("plain.pdf");
        write_fixture_pdf(&plain, EncryptionSpec::None);

        let Ok(handle) = read_pdf(&plain, "") else {
            panic!("read_pdf must succeed on plain fixture");
        };

        let nul_err = write_decrypted(&handle, Path::new("bad\0out.pdf"));
        assert!(matches!(nul_err, Err((UnlockErrorKind::IoError, _, _))));

        let missing_parent = dir.path().join("no_such_dir").join("out.pdf");
        let init_err = write_decrypted(&handle, &missing_parent);
        assert!(matches!(init_err, Err((UnlockErrorKind::IoError, _, _))));

        // Exercise QPdfHandle::drop draining a pending error without emitting a warning.
        let uninit = QPdfHandle::new().unwrap();
        let _ = unsafe { qpdf_sys::qpdf_get_num_pages(uninit.0) };
        assert!(unsafe { qpdf_sys::qpdf_has_error(uninit.0) } != 0);
        drop(uninit);
    }
}
