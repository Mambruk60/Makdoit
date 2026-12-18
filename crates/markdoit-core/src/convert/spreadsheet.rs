//! XLSX / XLS / ODS -> satu bagian Markdown per worksheet (calamine).

use std::io::Cursor;

use calamine::{open_workbook_auto_from_rs, Data, Reader};

use crate::error::{MarkdoitError, Result};
use crate::markdown;

use super::RawDocument;
use crate::model::SourceFormat;

pub(super) fn convert(bytes: &[u8], path_label: &str, format: SourceFormat) -> Result<RawDocument> {
    let cursor = Cursor::new(bytes);
    let mut workbook = open_workbook_auto_from_rs(cursor)
        .map_err(|err| MarkdoitError::parse(format.label(), path_label, err.to_string()))?;

    let mut body = String::new();
    for sheet_name in workbook.sheet_names() {
        let range = workbook
            .worksheet_range(&sheet_name)
            .map_err(|err| MarkdoitError::parse(format.label(), path_label, err.to_string()))?;

        body.push_str(&format!("# Sheet: {sheet_name}\n\n"));

        let mut rows: Vec<Vec<String>> = range
            .rows()
            .map(|row| row.iter().map(cell_to_string).collect())
            .collect();
        trim_empty_edges(&mut rows);

        if rows.is_empty() {
            continue;
        }
        body.push_str(&markdown::render_table(&rows));
        body.push('\n');
    }

    Ok(RawDocument::new(None, body))
}

fn cell_to_string(cell: &Data) -> String {
    match cell {
        Data::DateTime(value) => match value.as_datetime() {
            Some(dt) if dt.time() == chrono::NaiveTime::MIN => dt.format("%Y-%m-%d").to_string(),
            Some(dt) => dt.format("%Y-%m-%d %H:%M:%S").to_string(),
            None => value.to_string(),
        },
        other => other.to_string(),
    }
}

/// Buang baris/kolom kosong di tepi saja; sel kosong di tengah tetap dipertahankan.
fn trim_empty_edges(rows: &mut Vec<Vec<String>>) {
    while rows
        .first()
        .is_some_and(|row| row.iter().all(|cell| cell.trim().is_empty()))
    {
        rows.remove(0);
    }
    while rows
        .last()
        .is_some_and(|row| row.iter().all(|cell| cell.trim().is_empty()))
    {
        rows.pop();
    }
    let max_cols = rows
        .iter()
        .map(|row| {
            row.iter()
                .rposition(|cell| !cell.trim().is_empty())
                .map(|index| index + 1)
                .unwrap_or(0)
        })
        .max()
        .unwrap_or(0);
    for row in rows {
        row.truncate(max_cols);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_only_edges() {
        let mut rows = vec![
            vec!["".into(), "".into()],
            vec!["a".into(), "".into()],
            vec!["".into(), "b".into()],
            vec!["".into(), "".into()],
        ];
        trim_empty_edges(&mut rows);
        assert_eq!(
            rows,
            vec![
                vec!["a".to_string(), String::new()],
                vec![String::new(), "b".to_string()]
            ]
        );
    }
}
