#![no_main]

use std::path::Path;

use markdoit_core::{convert_bytes, ConvertOptions, OcrMode, SourceFormat};
use libfuzzer_sys::fuzz_target;

const FORMATS: [SourceFormat; 7] = [
    SourceFormat::Csv,
    SourceFormat::Html,
    SourceFormat::Docx,
    SourceFormat::Pptx,
    SourceFormat::Epub,
    SourceFormat::Xlsx,
    SourceFormat::Pdf,
];

fuzz_target!(|data: &[u8]| {
    let Some((selector, payload)) = data.split_first() else {
        return;
    };
    let format = FORMATS[*selector as usize % FORMATS.len()];
    let options = ConvertOptions {
        ocr: OcrMode::Off,
        timestamp: Some("2026-01-01 00:00:00".to_string()),
        ..ConvertOptions::default()
    };
    let _ = convert_bytes(payload, Path::new("fuzz.bin"), format, &options);
});
