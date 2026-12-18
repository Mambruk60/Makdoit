use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use markdoit_core::{convert_batch, ConvertOptions, ConvertReport, OcrMode, OutputPolicy};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_shell::ShellExt;

const FILTER_EXTENSIONS: &[&str] = &[
    "pdf", "epub", "docx", "pptx", "xlsx", "xls", "ods", "csv", "html", "htm", "txt", "md",
    "markdown", "json", "jsonl", "ndjson", "xml", "srt", "vtt", "png", "jpg", "jpeg", "bmp",
    "tif", "tiff",
];

/// Token pembatalan konversi yang sedang berjalan (satu batch pada satu waktu).
#[derive(Default)]
struct ConversionState {
    cancel: Mutex<Option<Arc<AtomicBool>>>,
}

#[tauri::command]
async fn pick_input_files(app: AppHandle) -> Vec<String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .add_filter("Dokumen", FILTER_EXTENSIONS)
            .set_title("Pilih dokumen sumber")
            .blocking_pick_files()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|file| file.into_path().ok())
            .map(|path| path.display().to_string())
            .collect()
    })
    .await
    .unwrap_or_default()
}

#[tauri::command]
async fn pick_output_dir(app: AppHandle) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_title("Pilih folder output Markdown")
            .blocking_pick_folder()
            .and_then(|folder| folder.into_path().ok())
            .map(|path| path.display().to_string())
    })
    .await
    .unwrap_or_default()
}

#[tauri::command]
async fn convert_files(
    app: AppHandle,
    paths: Vec<String>,
    output_dir: Option<String>,
    ocr: Option<bool>,
) -> Result<Vec<ConvertReport>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let inputs: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
        let output_dir = output_dir.map(PathBuf::from);

        let token = Arc::new(AtomicBool::new(false));
        if let Ok(mut slot) = app.state::<ConversionState>().cancel.lock() {
            *slot = Some(token.clone());
        }

        let mut options = ConvertOptions::default();
        if ocr == Some(false) {
            options.ocr = OcrMode::Off;
        }
        options.cancel = Some(token);
        let progress_app = app.clone();

        let reports = convert_batch(
            &inputs,
            output_dir.as_deref(),
            &options,
            OutputPolicy::Overwrite,
            move |report| {
                let _ = progress_app.emit("convert-progress", report);
            },
        );

        if let Ok(mut slot) = app.state::<ConversionState>().cancel.lock() {
            *slot = None;
        }
        reports
    })
    .await
    .map_err(|err| format!("Gagal menjalankan konversi: {err}"))
}

/// Batalkan batch yang sedang berjalan; true bila ada konversi aktif.
#[tauri::command]
fn cancel_conversion(state: tauri::State<'_, ConversionState>) -> bool {
    if let Ok(mut slot) = state.cancel.lock() {
        if let Some(token) = slot.take() {
            token.store(true, Ordering::Relaxed);
            return true;
        }
    }
    false
}

/// Simpan kembali hasil edit Markdown (hanya file `.md` yang sudah ada).
#[tauri::command]
fn save_text_file(path: String, content: String) -> Result<(), String> {
    let path = PathBuf::from(path);
    if path.extension().and_then(|ext| ext.to_str()) != Some("md") {
        return Err("Hanya file .md hasil konversi yang dapat disimpan.".to_string());
    }
    if !path.is_file() {
        return Err(format!("File tidak ditemukan: {}", path.display()));
    }
    std::fs::write(&path, content).map_err(|err| err.to_string())
}

#[tauri::command]
fn read_text_file(path: String) -> Result<String, String> {
    let metadata = std::fs::metadata(&path).map_err(|err| err.to_string())?;
    if metadata.len() > 32 * 1024 * 1024 {
        return Err("File terlalu besar untuk pratinjau (maksimal 32 MB).".to_string());
    }
    std::fs::read_to_string(&path).map_err(|err| err.to_string())
}

#[tauri::command]
#[allow(deprecated)] // shell.open masih jalur resmi yang tersedia di tauri-plugin-shell.
fn open_path(app: AppHandle, path: String) -> Result<(), String> {
    app.shell()
        .open(path, None)
        .map_err(|err| format!("Gagal membuka path: {err}"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_shell::init())
        .manage(ConversionState::default())
        .invoke_handler(tauri::generate_handler![
            pick_input_files,
            pick_output_dir,
            convert_files,
            cancel_conversion,
            save_text_file,
            read_text_file,
            open_path
        ])
        .run(tauri::generate_context!())
        .expect("gagal menjalankan aplikasi Markdoit");
}
