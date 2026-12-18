//! JSON / JSONL -> fenced code block.
//!
//! JSON di-pretty-print utuh. JSONL di-pretty-print per objek selama semua
//! baris valid; bila ada satu baris rusak, teks asli dipertahankan apa adanya
//! agar tidak ada baris yang hilang.

use crate::error::{MarkdoitError, Result};
use crate::markdown;
use crate::model::SourceFormat;

use super::{decode_text, RawDocument};

pub(super) fn convert(bytes: &[u8], path_label: &str, format: SourceFormat) -> Result<RawDocument> {
    let text = decode_text(bytes);
    // Dispatch hanya mengirim Json/Jsonl; selain Jsonl diperlakukan sebagai JSON.
    let body = match format {
        SourceFormat::Jsonl => convert_jsonl(&text),
        _ => convert_json(&text, path_label)?,
    };
    Ok(RawDocument::new(None, body))
}

fn convert_json(text: &str, path_label: &str) -> Result<String> {
    let value: serde_json::Value = serde_json::from_str(text)
        .map_err(|err| MarkdoitError::parse("JSON", path_label, err.to_string()))?;
    let pretty = serde_json::to_string_pretty(&value)
        .map_err(|err| MarkdoitError::parse("JSON", path_label, err.to_string()))?;
    Ok(markdown::fenced_block(&pretty, "json"))
}

fn convert_jsonl(text: &str) -> String {
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();

    // Some(line yang sudah pretty) hanya bila SEMUA baris valid JSON.
    let pretty: Option<Vec<String>> = lines
        .iter()
        .map(|line| {
            serde_json::from_str::<serde_json::Value>(line)
                .ok()
                .and_then(|value| serde_json::to_string_pretty(&value).ok())
        })
        .collect();

    let content = match pretty {
        Some(blocks) => blocks.join("\n\n"),
        None => text.trim_end_matches(['\n', '\r']).to_string(),
    };
    markdown::fenced_block(&content, "json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jsonl_mixed_keeps_every_line() {
        let body = convert_jsonl("{\"a\":1}\nrusak\n{\"b\":2}\n");
        assert!(body.contains("{\"a\":1}\nrusak\n{\"b\":2}"));
        assert!(!body.contains("\"a\": 1"));
    }

    #[test]
    fn jsonl_all_valid_is_pretty_printed() {
        let body = convert_jsonl("{\"a\":1}\n\n{\"b\":2}\n");
        assert!(body.contains("\"a\": 1"));
        assert!(body.contains("\"b\": 2"));
        assert!(body.contains("}\n\n{"));
    }
}
