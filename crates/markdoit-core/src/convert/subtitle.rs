//! Subtitle SRT / VTT -> paragraf Markdown.
//!
//! Setiap cue dengan teks menjadi satu paragraf; indeks cue, timestamp,
//! setting VTT, serta blok metadata VTT (`WEBVTT`, `NOTE`, `STYLE`, `REGION`)
//! dibuang. Teks cue dikeluarkan apa adanya (tag inline seperti `<i>` tetap).

use crate::error::Result;
use crate::markdown;
use crate::model::SourceFormat;

use super::{decode_text, RawDocument};

pub(super) fn convert(bytes: &[u8], format: SourceFormat) -> Result<RawDocument> {
    let text = decode_text(bytes);
    let normalized = markdown::normalize_newlines(&text);
    let body = match format {
        SourceFormat::Vtt => extract_vtt(&normalized),
        _ => extract_srt(&normalized),
    };
    Ok(RawDocument::new(None, body))
}

/// Pecah teks menjadi blok baris non-kosong yang dipisahkan baris kosong.
///
/// Baris berisi spasi saja dianggap kosong. Tidak ada slicing byte, aman
/// untuk input apa pun (termasuk yang tidak valid).
fn split_blocks(text: &str) -> Vec<Vec<&str>> {
    let mut blocks = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            if !current.is_empty() {
                blocks.push(std::mem::take(&mut current));
            }
        } else {
            current.push(line);
        }
    }
    if !current.is_empty() {
        blocks.push(current);
    }
    blocks
}

/// Ambil teks satu cue: semua baris setelah baris bertanda `-->`, digabung
/// dengan spasi. Baris sebelum timestamp (indeks SRT / cue id VTT) dibuang.
/// Mengembalikan `None` bila blok bukan cue atau cue tidak punya teks.
fn cue_text(lines: &[&str]) -> Option<String> {
    let arrow = lines.iter().position(|line| line.contains("-->"))?;
    let text = lines
        .get(arrow + 1..)
        .unwrap_or(&[])
        .iter()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    (!text.is_empty()).then_some(text)
}

fn extract_srt(text: &str) -> String {
    split_blocks(text)
        .iter()
        .filter_map(|block| cue_text(block))
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn extract_vtt(text: &str) -> String {
    split_blocks(text)
        .iter()
        .filter(|block| !is_vtt_meta_block(block))
        .filter_map(|block| cue_text(block))
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Blok header `WEBVTT` atau blok metadata `NOTE` / `STYLE` / `REGION`.
fn is_vtt_meta_block(block: &[&str]) -> bool {
    let Some(first) = block.first() else {
        return true;
    };
    let keyword = first.split_whitespace().next().unwrap_or("");
    matches!(keyword, "WEBVTT" | "NOTE" | "STYLE" | "REGION")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn srt(input: &str) -> String {
        extract_srt(&markdown::normalize_newlines(input))
    }

    fn vtt(input: &str) -> String {
        extract_vtt(&markdown::normalize_newlines(input))
    }

    #[test]
    fn srt_keeps_cue_text_and_drops_index_and_empty_cues() {
        let input = "1\r\n00:00:01,000 --> 00:00:02,000\r\nHalo <i>dunia</i>.\r\n\r\n\
                     00:00:03,000 --> 00:00:04,000\r\n\r\n\
                     2\r\n00:00:05,000 --> 00:00:06,000\r\nBaris satu\r\nBaris dua\r\n";
        assert_eq!(srt(input), "Halo <i>dunia</i>.\n\nBaris satu Baris dua");
    }

    #[test]
    fn vtt_skips_header_note_and_settings() {
        let input = "WEBVTT\r\n\r\nNOTE ini komentar\r\nbaris komentar\r\n\r\n\
                     cue-1\r\n00:00:01.000 --> 00:00:02.000 align:middle\r\nDari VTT\r\n";
        assert_eq!(vtt(input), "Dari VTT");
    }

    #[test]
    fn garbage_never_panics() {
        for input in [
            "",
            "-->",
            "-->\n",
            "WEBVTT",
            "NOTE",
            "1\n-->\n",
            "\u{0}\u{1}-->\u{2}",
            "a-->b",
        ] {
            let _ = srt(input);
            let _ = vtt(input);
        }
    }
}
