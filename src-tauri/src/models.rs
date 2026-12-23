use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PdfStatus {
    Ready,
    Restricted,
    PasswordRequired,
    Unlocked,
    Unreadable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfInspection {
    pub path: String,
    pub file_name: String,
    pub parent_dir: String,
    pub file_size_bytes: u64,
    pub status: PdfStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub encryption_summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_details: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    pub files: Vec<PdfInspection>,
    pub skipped_non_pdf_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OutputMode {
    BesideOriginal,
    CustomFolder { folder: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnlockErrorKind {
    WrongPassword,
    PermissionDenied,
    Corrupted,
    Timeout,
    IoError,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnlockRequest {
    pub source_path: String,
    pub password: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnlockResult {
    pub source_path: String,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_kind: Option<UnlockErrorKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_details: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_output_mode_with_snake_case_kind_tag() {
        let beside = serde_json::to_value(OutputMode::BesideOriginal).unwrap();
        assert_eq!(beside["kind"], "beside_original");

        let custom = serde_json::to_value(OutputMode::CustomFolder {
            folder: "C:\\RAG".into(),
        })
        .unwrap();
        assert_eq!(custom["kind"], "custom_folder");
        assert_eq!(custom["folder"], "C:\\RAG");
    }

    #[test]
    fn serializes_pdf_status_as_snake_case() {
        assert_eq!(
            serde_json::to_value(PdfStatus::PasswordRequired).unwrap(),
            "password_required"
        );
    }
}
