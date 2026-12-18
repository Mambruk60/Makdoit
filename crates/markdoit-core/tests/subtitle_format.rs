//! Integration test: ekstraksi subtitle SRT/VTT end-to-end via API publik.

use std::fs;

use markdoit_core::{convert_path, ConvertOptions};

fn options() -> ConvertOptions {
    ConvertOptions {
        timestamp: Some("2026-12-18 10:00:00".to_string()),
        ..ConvertOptions::default()
    }
}

#[test]
fn srt_with_crlf_keeps_cues_and_drops_empty_ones() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("film.srt");
    // Cue pertama punya indeks, cue kedua tanpa indeks dan tanpa teks,
    // cue ketiga punya dua baris teks.
    let input = "1\r\n00:00:01,000 --> 00:00:02,000\r\nHalo <i>dunia</i>.\r\n\r\n\
                 00:00:03,000 --> 00:00:04,000\r\n\r\n\
                 00:00:05,000 --> 00:00:06,000\r\nBaris satu\r\nBaris dua\r\n";
    fs::write(&path, input).unwrap();

    let doc = convert_path(&path, &options()).unwrap();
    assert_eq!(doc.body, "Halo <i>dunia</i>.\n\nBaris satu Baris dua\n");
    // Cue kosong (hanya timestamp) tidak meninggalkan paragraf kosong.
    assert!(!doc.body.contains("\n\n\n"));
}

#[test]
fn vtt_skips_header_note_cue_id_and_settings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("klip.vtt");
    let input = "WEBVTT\r\n\r\n\
                 NOTE ini komentar\r\nbaris komentar\r\n\r\n\
                 cue-1\r\n\
                 00:00:01.000 --> 00:00:02.000 align:middle position:50%\r\n\
                 Dari VTT\r\n";
    fs::write(&path, input).unwrap();

    let doc = convert_path(&path, &options()).unwrap();
    assert_eq!(doc.body, "Dari VTT\n");
    assert!(!doc.body.contains("komentar"));
    assert!(!doc.body.contains("align"));
    assert!(!doc.body.contains("cue-1"));
    assert!(!doc.body.contains("WEBVTT"));
    assert!(!doc.body.contains("-->"));
}
