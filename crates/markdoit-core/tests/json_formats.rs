//! Integration test: JSON/JSONL dikonversi lewat API publik menjadi fenced
//! code block yang rapi dan aman terhadap backtick di dalam konten.

use std::fs;

use markdoit_core::{convert_path, ConvertOptions, ConvertedDocument, Result};

fn options() -> ConvertOptions {
    ConvertOptions {
        timestamp: Some("2026-12-18 10:00:00".to_string()),
        ..ConvertOptions::default()
    }
}

/// Tulis `content` ke file sementara bernama `name`, lalu konversi.
fn convert(name: &str, content: &str) -> Result<ConvertedDocument> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    fs::write(&path, content).unwrap();
    convert_path(&path, &options())
}

#[test]
fn json_valid_is_pretty_printed_inside_json_fence() {
    let doc = convert("data.json", r#"{"a":1,"b":[true,null]}"#).unwrap();
    assert!(doc.body.contains("```json"), "body: {}", doc.body);
    assert!(doc.body.contains("\"a\": 1"), "body: {}", doc.body);
    assert!(doc.body.contains("\"b\": ["), "body: {}", doc.body);
}

#[test]
fn json_invalid_reports_parse_error_with_format_name() {
    let err = convert("data.json", "{a: 1}").unwrap_err();
    let message = err.to_string();
    assert!(message.contains("JSON"), "message: {message}");
    assert!(message.contains("data.json"), "message: {message}");
}

#[test]
fn jsonl_all_valid_pretty_prints_each_object() {
    let doc = convert("data.jsonl", "{\"a\":1}\n{\"b\":2}\n").unwrap();
    assert!(doc.body.contains("\"a\": 1"), "body: {}", doc.body);
    assert!(doc.body.contains("\"b\": 2"), "body: {}", doc.body);
    // Satu baris kosong antar objek.
    assert!(doc.body.contains("}\n\n{"), "body: {}", doc.body);
}

#[test]
fn jsonl_mixed_valid_and_invalid_keeps_original_text() {
    let original = "{\"a\":1}\nbukan json\n{\"b\":2}";
    let doc = convert("data.jsonl", &format!("{original}\n")).unwrap();
    assert!(doc.body.contains(original), "body: {}", doc.body);
    // Tidak boleh ada baris yang dipretty-print atau hilang.
    assert!(!doc.body.contains("\"a\": 1"), "body: {}", doc.body);
}

#[test]
fn fence_grows_when_content_contains_backticks() {
    let doc = convert("snippet.json", r#"{"snippet":"```rust"}"#).unwrap();
    assert!(doc.body.starts_with("````json\n"), "body: {}", doc.body);
    assert!(doc.body.contains("```rust"), "body: {}", doc.body);
}
