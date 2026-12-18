//! Integration test: XML dipertahankan apa adanya di dalam fenced code block.

use std::fs;
use std::path::Path;

use markdoit_core::{convert_path, ConvertOptions, ConvertedDocument};

fn options() -> ConvertOptions {
    ConvertOptions {
        timestamp: Some("2026-12-18 10:00:00".to_string()),
        ..ConvertOptions::default()
    }
}

fn convert_xml(dir: &Path, name: &str, content: &str) -> ConvertedDocument {
    let path = dir.join(name);
    fs::write(&path, content).unwrap();
    convert_path(&path, &options()).unwrap()
}

#[test]
fn valid_xml_is_kept_verbatim_in_fenced_block() {
    let dir = tempfile::tempdir().unwrap();
    let xml = "<?xml version=\"1.0\"?>\n<root>\n  <item kunci=\"nilai\">teks</item>\n</root>\n";
    let doc = convert_xml(dir.path(), "data.xml", xml);

    assert!(doc.body.starts_with("```xml\n"), "body: {}", doc.body);
    assert!(doc.body.contains("<?xml version=\"1.0\"?>"));
    assert!(doc.body.contains(xml.trim_end()), "body: {}", doc.body);
    assert!(doc.body.ends_with("```\n"), "body: {}", doc.body);
}

#[test]
fn fence_grows_when_attribute_contains_backticks() {
    let dir = tempfile::tempdir().unwrap();
    let xml = "<root><item kode=\"```\">teks</item></root>\n";
    let doc = convert_xml(dir.path(), "backtick.xml", xml);

    assert!(doc.body.starts_with("````xml\n"), "body: {}", doc.body);
    assert!(doc.body.contains(xml.trim_end()), "body: {}", doc.body);
}
