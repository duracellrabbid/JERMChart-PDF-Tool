use crate::models::{OutputMode, ScanResult, UnlockRequest, UnlockResult};
use crate::output::copy_pdf_file;
use crate::qpdf::{decrypt_pdf, inspect_pdf, resolve_qpdf_binary};
use crate::scanner::collect_pdf_paths;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri_plugin_opener::OpenerExt;
use tokio::sync::Semaphore;

const MAX_CONCURRENT_QPDF: usize = 4;

#[tauri::command]
pub async fn inspect_paths(paths: Vec<String>) -> Result<ScanResult, String> {
    let qpdf_bin = Arc::new(resolve_qpdf_binary().map_err(|e| e.to_string())?);
    let scanned = collect_pdf_paths(&paths);
    let sem = Arc::new(Semaphore::new(MAX_CONCURRENT_QPDF));

    let mut handles = Vec::with_capacity(scanned.pdf_paths.len());
    for pdf_path in scanned.pdf_paths {
        let sem = Arc::clone(&sem);
        let qpdf = Arc::clone(&qpdf_bin);
        handles.push(tokio::spawn(async move {
            let _permit = sem.acquire_owned().await.expect("semaphore closed");
            inspect_pdf(&qpdf, &pdf_path).await
        }));
    }

    let mut files = Vec::with_capacity(handles.len());
    for handle in handles {
        let item = handle.await.map_err(|e| e.to_string())?;
        files.push(item);
    }

    Ok(ScanResult {
        files,
        skipped_non_pdf_count: scanned.skipped_non_pdf_count,
    })
}

#[tauri::command]
pub async fn unlock_pdf(
    source_path: String,
    password: Option<String>,
    output_mode: OutputMode,
) -> Result<UnlockResult, String> {
    let qpdf_bin = resolve_qpdf_binary().map_err(|e| e.to_string())?;
    let pw = password.unwrap_or_default();
    Ok(decrypt_pdf(&qpdf_bin, Path::new(&source_path), &pw, &output_mode).await)
}

#[tauri::command]
pub async fn unlock_batch(
    requests: Vec<UnlockRequest>,
    output_mode: OutputMode,
) -> Result<Vec<UnlockResult>, String> {
    let qpdf_bin = Arc::new(resolve_qpdf_binary().map_err(|e| e.to_string())?);
    let mode = Arc::new(output_mode);
    let sem = Arc::new(Semaphore::new(MAX_CONCURRENT_QPDF));

    let mut handles = Vec::with_capacity(requests.len());
    for req in requests {
        let sem = Arc::clone(&sem);
        let qpdf = Arc::clone(&qpdf_bin);
        let mode = Arc::clone(&mode);
        handles.push(tokio::spawn(async move {
            let _permit = sem.acquire_owned().await.expect("semaphore closed");
            let pw = req.password.unwrap_or_default();
            decrypt_pdf(&qpdf, Path::new(&req.source_path), &pw, &mode).await
        }));
    }

    let mut results = Vec::with_capacity(handles.len());
    for handle in handles {
        results.push(handle.await.map_err(|e| e.to_string())?);
    }
    Ok(results)
}

#[tauri::command]
pub async fn copy_ready_pdfs(
    source_paths: Vec<String>,
    target_folder: String,
) -> Result<Vec<UnlockResult>, String> {
    let folder = PathBuf::from(target_folder);
    tokio::task::spawn_blocking(move || {
        source_paths
            .iter()
            .map(|p| copy_pdf_file(Path::new(p), &folder))
            .collect()
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn reveal_in_folder(app: tauri::AppHandle, path: String) -> Result<(), String> {
    let p = Path::new(&path);
    if p.is_dir() {
        app.opener()
            .open_path(path, None::<&str>)
            .map_err(|e| e.to_string())
    } else {
        app.opener()
            .reveal_item_in_dir(path)
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::PdfStatus;
    use std::fs;
    use std::process::Command;
    use tempfile::tempdir;

    #[tokio::test]
    async fn inspect_and_unlock_batch_end_to_end() {
        let qpdf = resolve_qpdf_binary().unwrap();
        let src_dir = tempdir().unwrap();
        let out_dir = tempdir().unwrap();

        let plain = src_dir.path().join("a_plain.pdf");
        let restricted = src_dir.path().join("b_restricted.pdf");
        let locked = src_dir.path().join("c_locked.pdf");
        fs::write(src_dir.path().join("readme.txt"), b"skip me").unwrap();

        assert!(Command::new(&qpdf)
            .args(["--empty", "--", plain.to_str().unwrap()])
            .status()
            .unwrap()
            .success());
        assert!(Command::new(&qpdf)
            .args([
                "--encrypt", "", "owner", "256", "--",
                plain.to_str().unwrap(),
                restricted.to_str().unwrap(),
            ])
            .status()
            .unwrap()
            .success());
        assert!(Command::new(&qpdf)
            .args([
                "--encrypt", "secret", "owner", "256", "--",
                plain.to_str().unwrap(),
                locked.to_str().unwrap(),
            ])
            .status()
            .unwrap()
            .success());

        let scan = inspect_paths(vec![src_dir.path().to_string_lossy().into_owned()])
            .await
            .unwrap();
        assert_eq!(scan.files.len(), 3);
        assert_eq!(scan.skipped_non_pdf_count, 1);

        let batch = unlock_batch(
            vec![
                UnlockRequest {
                    source_path: restricted.to_string_lossy().into_owned(),
                    password: None,
                },
                UnlockRequest {
                    source_path: locked.to_string_lossy().into_owned(),
                    password: Some("secret".into()),
                },
            ],
            OutputMode::CustomFolder {
                folder: out_dir.path().to_string_lossy().into_owned(),
            },
        )
        .await
        .unwrap();
        assert!(batch.iter().all(|r| r.ok));

        let copied = copy_ready_pdfs(
            vec![plain.to_string_lossy().into_owned()],
            out_dir.path().to_string_lossy().into_owned(),
        )
        .await
        .unwrap();
        assert_eq!(copied.len(), 1);
        assert!(copied[0].ok);

        // Verify all 3 output files in out_dir inspect as Ready
        let verify = inspect_paths(vec![out_dir.path().to_string_lossy().into_owned()])
            .await
            .unwrap();
        assert_eq!(verify.files.len(), 3);
        assert!(verify.files.iter().all(|f| f.status == PdfStatus::Ready));
    }

    #[tokio::test]
    async fn unlock_pdf_command_unlocks_restricted_and_password_files() {
        let qpdf = resolve_qpdf_binary().unwrap();
        let src_dir = tempdir().unwrap();
        let out_dir = tempdir().unwrap();

        let plain = src_dir.path().join("plain.pdf");
        let restricted = src_dir.path().join("restricted.pdf");
        let locked = src_dir.path().join("locked.pdf");

        assert!(Command::new(&qpdf)
            .args(["--empty", "--", plain.to_str().unwrap()])
            .status()
            .unwrap()
            .success());
        assert!(Command::new(&qpdf)
            .args([
                "--encrypt", "", "owner", "256", "--",
                plain.to_str().unwrap(),
                restricted.to_str().unwrap(),
            ])
            .status()
            .unwrap()
            .success());
        assert!(Command::new(&qpdf)
            .args([
                "--encrypt", "pw123", "owner", "256", "--",
                plain.to_str().unwrap(),
                locked.to_str().unwrap(),
            ])
            .status()
            .unwrap()
            .success());

        let r1 = unlock_pdf(
            restricted.to_string_lossy().into_owned(),
            None,
            OutputMode::CustomFolder {
                folder: out_dir.path().to_string_lossy().into_owned(),
            },
        )
        .await
        .unwrap();
        assert!(r1.ok);

        let r2 = unlock_pdf(
            locked.to_string_lossy().into_owned(),
            Some("pw123".into()),
            OutputMode::CustomFolder {
                folder: out_dir.path().to_string_lossy().into_owned(),
            },
        )
        .await
        .unwrap();
        assert!(r2.ok);
    }
}
