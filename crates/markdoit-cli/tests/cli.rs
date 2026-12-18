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
