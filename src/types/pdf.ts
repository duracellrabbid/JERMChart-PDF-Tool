export type PdfStatus =
  | "ready"
  | "restricted"
  | "password_required"
  | "unlocked"
  | "unreadable";

export interface PdfInspection {
  path: string;
  fileName: string;
  parentDir: string;
  fileSizeBytes: number;
  status: PdfStatus;
  encryptionSummary?: string;
  errorMessage?: string;
  errorDetails?: string;
}

export interface ScanResult {
  files: PdfInspection[];
  skippedNonPdfCount: number;
}

export type OutputMode =
  | { kind: "beside_original" }
  | { kind: "custom_folder"; folder: string };

export type UnlockErrorKind =
  | "wrong_password"
  | "permission_denied"
  | "corrupted"
  | "timeout"
  | "io_error";

export interface UnlockRequest {
  sourcePath: string;
  password?: string;
}

export interface UnlockResult {
  sourcePath: string;
  ok: boolean;
  outputPath?: string;
  errorKind?: UnlockErrorKind;
  errorMessage?: string;
  errorDetails?: string;
}

export interface PdfQueueItem extends PdfInspection {
  outputPath?: string;
  copiedPath?: string;
  isProcessing?: boolean;
  inlineError?: string;
  inlineErrorKind?: UnlockErrorKind;
}

export type FilterTab = "all" | "needs_action" | "ready" | "errors";
