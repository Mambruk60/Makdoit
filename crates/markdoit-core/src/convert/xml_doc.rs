//! XML -> fenced code block apa adanya.
//!
//! XML tidak divalidasi dan tidak diformat ulang: teks sumber dipertahankan
//! (setelah dekode encoding) lalu hanya dibungkus fenced code block.

use crate::error::Result;
use crate::markdown;

use super::RawDocument;

pub(super) fn convert(bytes: &[u8]) -> Result<RawDocument> {
    let text = super::decode_text(bytes);
    Ok(RawDocument::new(None, markdown::fenced_block(&text, "xml")))
}
