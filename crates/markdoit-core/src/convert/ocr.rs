//! OCR lokal halaman PDF dan gambar.
//!
//! Di Windows 11 memakai `Windows.Data.Pdf` untuk merender halaman dan
//! `Windows.Media.Ocr` untuk mengenali teks. Seluruh proses berjalan offline;
//! tidak ada gambar atau teks yang dikirim keluar mesin.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::error::Result;

/// Hasil OCR untuk satu atau beberapa halaman.
#[derive(Debug, Clone)]
pub(super) struct OcrOutput {
    pub page_count: usize,
    pub engine: String,
    /// (indeks halaman 0-based, teks hasil OCR)
    pub texts: Vec<(usize, String)>,
}

#[cfg(windows)]
fn win(err: windows::core::Error) -> crate::error::MarkdoitError {
    crate::error::MarkdoitError::Ocr(err.to_string())
}

/// Buat engine OCR dari language pack yang terpasang, beserta nama engine
/// untuk frontmatter (`windows-media-ocr/<language>`).
#[cfg(windows)]
fn create_ocr_engine() -> Result<(windows::Media::Ocr::OcrEngine, String)> {
    use windows::core::HSTRING;
    use windows::Globalization::Language;
    use windows::Media::Ocr::OcrEngine;

    use crate::error::MarkdoitError;

    let preferred = ["id-ID", "en-US"].into_iter().find_map(|tag| {
        let language = Language::CreateLanguage(&HSTRING::from(tag)).ok()?;
        OcrEngine::TryCreateFromLanguage(&language).ok()
    });
    let engine = preferred
        .or_else(|| OcrEngine::TryCreateFromUserProfileLanguages().ok())
        .ok_or_else(|| {
            MarkdoitError::Ocr(
                "tidak ada bahasa OCR yang terpasang di Windows. Pasang language pack OCR \
                 (misalnya en-US atau id-ID) lewat Settings > Time & Language > Language."
                    .to_string(),
            )
        })?;
    let language = engine
        .RecognizerLanguage()
        .map_err(win)?
        .LanguageTag()
        .map_err(win)?
        .to_string();
    Ok((engine, format!("windows-media-ocr/{language}")))
}

/// Masukkan byte ke random-access stream WinRT.
#[cfg(windows)]
fn stream_from_bytes(
    bytes: &[u8],
) -> Result<windows::Storage::Streams::InMemoryRandomAccessStream> {
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};

    let stream = InMemoryRandomAccessStream::new().map_err(win)?;
    let writer = DataWriter::CreateDataWriter(&stream).map_err(win)?;
    writer.WriteBytes(bytes).map_err(win)?;
    writer.StoreAsync().map_err(win)?.join().map_err(win)?;
    writer.FlushAsync().map_err(win)?.join().map_err(win)?;
    let _ = writer.DetachStream();
    stream.Seek(0).map_err(win)?;
    Ok(stream)
}

/// OCR satu gambar (PNG/JPG/BMP/TIFF) menjadi teks.
#[cfg(windows)]
pub(super) fn ocr_image(bytes: &[u8]) -> Result<OcrOutput> {
    use windows::Graphics::Imaging::BitmapDecoder;

    let stream = stream_from_bytes(bytes)?;
    let decoder = BitmapDecoder::CreateAsync(&stream)
        .map_err(win)?
        .join()
        .map_err(win)?;
    let bitmap = decoder
        .GetSoftwareBitmapAsync()
        .map_err(win)?
        .join()
        .map_err(win)?;
    let (engine, engine_name) = create_ocr_engine()?;
    let result = engine
        .RecognizeAsync(&bitmap)
        .map_err(win)?
        .join()
        .map_err(win)?;
    Ok(OcrOutput {
        page_count: 1,
        engine: engine_name,
        texts: vec![(0, normalize_ocr_text(&ocr_result_text(&result)))],
    })
}

#[cfg(not(windows))]
pub(super) fn ocr_image(_bytes: &[u8]) -> Result<OcrOutput> {
    Err(crate::error::MarkdoitError::Ocr(
        "OCR gambar saat ini hanya tersedia di Windows 11.".to_string(),
    ))
}

#[cfg(windows)]
pub(super) fn ocr_pages(
    pdf: &[u8],
    page_indices: Option<&[usize]>,
    cancel: Option<&AtomicBool>,
) -> Result<OcrOutput> {
    use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
    use windows::Graphics::Imaging::BitmapDecoder;
    use windows::Media::Ocr::OcrResult;
    use windows::Storage::Streams::InMemoryRandomAccessStream;

    use crate::error::MarkdoitError;

    fn cancelled(cancel: Option<&AtomicBool>) -> bool {
        cancel.is_some_and(|token| token.load(Ordering::Relaxed))
    }

    let stream = stream_from_bytes(pdf)?;

    let document = {
        use windows::core::HSTRING;
        let first = PdfDocument::LoadFromStreamAsync(&stream)
            .map_err(win)
            .and_then(|operation| operation.join().map_err(win));
        match first {
            Ok(document) => document,
            Err(first_error) => {
                // PDF terenkripsi dengan owner password saja bisa dibuka
                // memakai password pengguna kosong, tanpa interaksi pengguna.
                stream.Seek(0).map_err(win)?;
                let empty = HSTRING::from("");
                PdfDocument::LoadFromStreamWithPasswordAsync(&stream, &empty)
                    .map_err(win)
                    .and_then(|operation| operation.join().map_err(win))
                    .map_err(|_| first_error)?
            }
        }
    };
    let page_count = document.PageCount().map_err(win)? as usize;

    let (engine, engine_name) = create_ocr_engine()?;

    let indices: Vec<usize> = match page_indices {
        Some(indices) => indices.to_vec(),
        None => (0..page_count).collect(),
    };

    let mut texts = Vec::with_capacity(indices.len());
    for index in indices {
        if index >= page_count {
            continue;
        }
        if cancelled(cancel) {
            return Err(MarkdoitError::Cancelled);
        }
        let page = document.GetPage(index as u32).map_err(win)?;

        // Render ±2x ukuran asli agar OCR punya cukup detail, dibatasi agar
        // halaman besar tidak menghabiskan memori.
        let render_options = PdfPageRenderOptions::new().map_err(win)?;
        if let Ok(dimensions) = page.Dimensions() {
            if let Ok(media_box) = dimensions.MediaBox() {
                let target = ((media_box.Width * 2.0) as u32).clamp(1200, 3200);
                let _ = render_options.SetDestinationWidth(target);
            }
        }

        let page_stream = InMemoryRandomAccessStream::new().map_err(win)?;
        page.RenderWithOptionsToStreamAsync(&page_stream, &render_options)
            .map_err(win)?
            .join()
            .map_err(win)?;
        page_stream.Seek(0).map_err(win)?;

        let decoder = BitmapDecoder::CreateAsync(&page_stream)
            .map_err(win)?
            .join()
            .map_err(win)?;
        let bitmap = decoder
            .GetSoftwareBitmapAsync()
            .map_err(win)?
            .join()
            .map_err(win)?;
        let result: OcrResult = engine
            .RecognizeAsync(&bitmap)
            .map_err(win)?
            .join()
            .map_err(win)?;
        texts.push((index, normalize_ocr_text(&ocr_result_text(&result))));
    }

    Ok(OcrOutput {
        page_count,
        engine: engine_name,
        texts,
    })
}

#[cfg(not(windows))]
pub(super) fn ocr_pages(
    _pdf: &[u8],
    _page_indices: Option<&[usize]>,
    _cancel: Option<&AtomicBool>,
) -> Result<OcrOutput> {
    Err(crate::error::MarkdoitError::Ocr(
        "OCR halaman PDF saat ini hanya tersedia di Windows 11.".to_string(),
    ))
}

/// Susun teks OCR dengan pemisah paragraf berdasarkan jarak vertikal antar baris.
#[cfg(windows)]
fn ocr_result_text(result: &windows::Media::Ocr::OcrResult) -> String {
    let mut lines: Vec<(String, f32, f32)> = Vec::new();
    let Ok(collection) = result.Lines() else {
        return String::new();
    };
    let Ok(count) = collection.Size() else {
        return String::new();
    };
    for index in 0..count {
        let Ok(line) = collection.GetAt(index) else {
            continue;
        };
        let Ok(text) = line.Text() else {
            continue;
        };
        let text = text.to_string();
        if text.trim().is_empty() {
            continue;
        }
        let (mut top, mut bottom) = (f32::MAX, f32::MIN);
        if let Ok(words) = line.Words() {
            if let Ok(word_count) = words.Size() {
                for word_index in 0..word_count {
                    if let Ok(word) = words.GetAt(word_index) {
                        if let Ok(rect) = word.BoundingRect() {
                            top = top.min(rect.Y);
                            bottom = bottom.max(rect.Y + rect.Height);
                        }
                    }
                }
            }
        }
        if top >= bottom {
            top = 0.0;
            bottom = 1.0;
        }
        lines.push((text, top, bottom));
    }
    group_ocr_lines(&lines)
}

/// Gabungkan baris OCR; jarak vertikal besar (> 60% tinggi baris) menjadi
/// paragraf baru. Fungsi murni agar bisa diuji tanpa engine OCR.
#[cfg_attr(not(windows), allow(dead_code))]
fn group_ocr_lines(lines: &[(String, f32, f32)]) -> String {
    let mut out = String::new();
    let mut previous: Option<(f32, f32)> = None; // (bottom, height)

    for (text, top, bottom) in lines {
        let height = (bottom - top).max(1.0);
        if let Some((previous_bottom, previous_height)) = previous {
            let gap = top - previous_bottom;
            if gap > previous_height.max(height) * 0.6 {
                out.push('\n');
            }
        }
        out.push_str(text.trim_end());
        out.push('\n');
        previous = Some((*bottom, height));
    }
    out.trim_end().to_string()
}

/// Normalisasi line ending OCR tanpa mengubah kata yang dikenali.
fn normalize_ocr_text(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_line_endings_and_trailing_spaces() {
        assert_eq!(
            normalize_ocr_text("Baris satu  \r\nBaris dua\r\n\r\n"),
            "Baris satu\nBaris dua"
        );
    }

    #[test]
    fn groups_lines_into_paragraphs_by_vertical_gap() {
        let lines = vec![
            ("Judul".to_string(), 0.0, 20.0),
            ("baris lanjutan".to_string(), 22.0, 42.0),
            ("paragraf baru".to_string(), 70.0, 90.0),
        ];
        assert_eq!(
            group_ocr_lines(&lines),
            "Judul\nbaris lanjutan\n\nparagraf baru"
        );
    }

    #[test]
    fn keeps_close_lines_together() {
        let lines = vec![
            ("satu".to_string(), 0.0, 10.0),
            ("dua".to_string(), 11.0, 21.0),
        ];
        assert_eq!(group_ocr_lines(&lines), "satu\ndua");
    }
}
