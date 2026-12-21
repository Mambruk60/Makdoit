//! Integration test untuk binary CLI: JSON report, dry-run, stdout, campuran hasil.

use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_markdoit-cli")
}

fn write_csv(dir: &Path, name: &str) -> std::path::PathBuf {
    let path = dir.join(name);
    fs::write(&path, "nama;nilai\nA;1\nB;2\n").unwrap();
    path
}

/// PDF dua halaman tanpa dependensi tambahan: halaman 1 berisi teks,
/// halaman 2 kosong (tanpa operator teks).
fn write_pdf_with_blank_page(path: &Path) {
    let contents = [
        "BT /F1 16 Tf 72 720 Td (Isi yang ada.) Tj ET".to_string(),
        String::new(),
    ];
    let mut objects: Vec<(u32, String)> = vec![
        (1, "<< /Type /Catalog /Pages 2 0 R >>".to_string()),
        (
            3,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        ),
        (4, "<< /Font << /F1 3 0 R >> >>".to_string()),
    ];
    let kids = (0..contents.len())
        .map(|index| format!("{} 0 R", 6 + 2 * index))
        .collect::<Vec<_>>()
        .join(" ");
    objects.push((
        2,
        format!(
            "<< /Type /Pages /Kids [{kids}] /Count {} >>",
            contents.len()
        ),
    ));
    for (index, content) in contents.iter().enumerate() {
        let content_id = 5 + 2 * index as u32;
        let page_id = 6 + 2 * index as u32;
        objects.push((
            content_id,
            format!(
                "<< /Length {} >>\nstream\n{content}\nendstream",
                content.len()
            ),
        ));
        objects.push((
            page_id,
            format!(
                "<< /Type /Page /Parent 2 0 R /Contents {content_id} 0 R \
                 /Resources 4 0 R /MediaBox [0 0 612 792] >>"
            ),
        ));
    }
    objects.sort_by_key(|(id, _)| *id);

    let mut out = String::from("%PDF-1.5\n");
    let mut offsets = vec![0usize; objects.len() + 1];
    for (id, body) in &objects {
        offsets[*id as usize] = out.len();
        out.push_str(&format!("{id} 0 obj\n{body}\nendobj\n"));
    }
    let xref_offset = out.len();
    out.push_str(&format!("xref\n0 {}\n", objects.len() + 1));
    out.push_str("0000000000 65535 f \n");
    for offset in offsets.iter().skip(1) {
        out.push_str(&format!("{offset:010} 00000 n \n"));
    }
    out.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
        objects.len() + 1
    ));
    fs::write(path, out).unwrap();
}

#[test]
fn json_output_and_report_file() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_csv(dir.path(), "data.csv");
    let report_path = dir.path().join("reports").join("conversion.json");

    let output = Command::new(bin())
        .arg("--json")
        .arg("--report")
        .arg(&report_path)
        .arg("--timestamp")
        .arg("2026-12-13 12:00:00")
        .arg(&input)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(stdout["success"], 1);
    assert_eq!(stdout["failed"], 0);
    assert_eq!(stdout["files"][0]["ok"], true);
    assert_eq!(stdout["files"][0]["source_format"], "CSV");
    assert!(stdout["files"][0]["output_path"]
        .as_str()
        .unwrap()
        .ends_with("data.md"));

    let report: Value = serde_json::from_slice(&fs::read(&report_path).unwrap()).unwrap();
    assert_eq!(report["total"], 1);
    assert!(report["files"][0]["words"].as_u64().unwrap() > 0);
}

#[test]
fn dry_run_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_csv(dir.path(), "data.csv");
    let output_dir = dir.path().join("out");

    let output = Command::new(bin())
        .arg("--dry-run")
        .arg("--json")
        .arg("-d")
        .arg(&output_dir)
        .arg(&input)
        .output()
        .unwrap();

    assert!(output.status.success());
    let stdout: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(stdout["dry_run"], true);
    assert_eq!(stdout["total"], 1);
    assert!(stdout["files"][0]["output_path"]
        .as_str()
        .unwrap()
        .ends_with("data.md"));
    assert!(
        !output_dir.exists(),
        "dry-run tidak boleh membuat folder output"
    );
}

#[test]
fn stdout_mode_prints_markdown_without_writing_files() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_csv(dir.path(), "data.csv");

    let output = Command::new(bin())
        .arg("--stdout")
        .arg("--timestamp")
        .arg("2026-12-13 12:00:00")
        .arg(&input)
        .output()
        .unwrap();

    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.starts_with("---\ntitle: \"data\""));
    assert!(text.contains("| nama | nilai |"));
    assert!(!dir.path().join("data.md").exists());
}

#[test]
fn empty_pdf_pages_are_reported_in_json_and_warning() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("scan.pdf");
    write_pdf_with_blank_page(&input);

    let output = Command::new(bin())
        .arg("--json")
        .arg("--ocr")
        .arg("off")
        .arg("--timestamp")
        .arg("2026-12-13 12:00:00")
        .arg(&input)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(stdout["files"][0]["empty_pages"], 1);

    let human = Command::new(bin())
        .arg("--ocr")
        .arg("off")
        .arg("--timestamp")
        .arg("2026-12-13 12:00:00")
        .arg(&input)
        .output()
        .unwrap();

    assert!(human.status.success());
    let stderr = String::from_utf8_lossy(&human.stderr);
    assert!(
        stderr.contains("PERHATIAN: 1 file punya halaman kosong (audit truncation)"),
        "stderr: {stderr}"
    );
    assert!(stderr.contains("scan.pdf"), "stderr: {stderr}");
}

#[test]
fn mixed_batch_reports_one_success_and_one_failure() {
    let dir = tempfile::tempdir().unwrap();
    let good = write_csv(dir.path(), "baik.csv");
    let bad = dir.path().join("rusak.pdf");
    fs::write(&bad, b"%PDF-1.4\nini bukan pdf valid").unwrap();

    let output = Command::new(bin())
        .arg("--json")
        .arg("--ocr")
        .arg("auto")
        .arg(&good)
        .arg(&bad)
        .output()
        .unwrap();

    assert!(
        !output.status.success(),
        "batch dengan satu kegagalan harus exit 1"
    );
    let stdout: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(stdout["success"], 1);
    assert_eq!(stdout["failed"], 1);
    let failed = stdout["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|file| file["ok"] == false)
        .unwrap();
    assert!(failed["error"].as_str().unwrap().contains("PDF"));
}
