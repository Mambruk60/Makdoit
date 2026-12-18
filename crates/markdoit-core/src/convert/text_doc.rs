//! Teks polos dan Markdown: diteruskan apa adanya tanpa ditafsirkan ulang.

use crate::error::Result;

use super::RawDocument;

pub(super) fn convert(bytes: &[u8]) -> Result<RawDocument> {
    Ok(RawDocument::new(
        None,
        super::decode_text(bytes).into_owned(),
    ))
}
