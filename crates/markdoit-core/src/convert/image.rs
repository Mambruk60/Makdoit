//! Gambar -> teks lewat OCR Windows.

use crate::error::{MarkdoitError, Result};

use super::ocr;
use super::{ExtractionMethod, RawDocument};

pub(super) fn convert(bytes: &[u8], path_label: &str) -> Result<RawDocument> {
    let ocr = ocr::ocr_image(bytes).map_err(|error| match error {
        MarkdoitError::Ocr(message) => MarkdoitError::parse("IMAGE", path_label, message),
        other => other,
    })?;

    let text = ocr
        .texts
        .into_iter()
        .map(|(_, text)| text)
        .collect::<Vec<_>>()
        .join("\n");

    let mut document = RawDocument::new(None, text);
    document.page_count = Some(1);
    document.ocr_pages = 1;
    document.extraction = ExtractionMethod::Ocr;
    document.ocr_engine = Some(ocr.engine);
    Ok(document)
}
