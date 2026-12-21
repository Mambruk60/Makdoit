use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, ValueEnum};
use markdoit_core::{
    convert_batch, convert_path, plan_output_paths, write_converted, ConvertOptions, ConvertReport,
    OcrMode, OutputPolicy, SourceFormat,
};
use serde::Serialize;

/// Markdoit CLI: konversi dokumen ke Markdown secara deterministik dan offline.
#[derive(Debug, Parser)]
#[command(name = "markdoit-cli", version, about, long_about = None)]
struct Cli {
    /// File atau direktori yang akan dikonversi.
    #[arg(required = true)]
    inputs: Vec<PathBuf>,

    /// Tulis hasil ke satu file tertentu (hanya untuk satu input).
    #[arg(short, long, conflicts_with = "stdout")]
    output: Option<PathBuf>,

    /// Direktori tujuan untuk semua hasil.
    #[arg(short = 'd', long, conflicts_with_all = ["output", "stdout"])]
    output_dir: Option<PathBuf>,

    /// Cetak Markdown ke stdout (hanya untuk satu input).
    #[arg(long)]
    stdout: bool,

    /// Jangan sertakan blok Peta Baca.
    #[arg(long)]
    no_toc: bool,

    /// Jangan sertakan YAML frontmatter.
    #[arg(long)]
    no_frontmatter: bool,

    /// Ganti judul dokumen.
    #[arg(long)]
    title: Option<String>,

    /// Timestamp tetap `YYYY-MM-DD HH:MM:SS` untuk output yang reproducible.
    #[arg(long)]
    timestamp: Option<String>,

    /// Strategi OCR untuk halaman PDF tanpa lapisan teks (Windows 11).
    #[arg(long, value_enum, default_value_t = OcrArg::Auto)]
    ocr: OcrArg,

    /// Perilaku bila file output sudah ada.
    #[arg(long, value_enum, default_value_t = ExistsPolicy::Overwrite)]
    on_exists: ExistsPolicy,

    /// Jumlah thread rayon (0 = otomatis).
    #[arg(short = 'j', long, default_value_t = 0)]
    jobs: usize,

    /// Telusuri subdirektori saat input berupa direktori.
    #[arg(short = 'r', long)]
    recursive: bool,

    /// Hilangkan detail per file; hanya tampilkan ringkasan.
    #[arg(short, long)]
    quiet: bool,

    /// Cetak laporan JSON ke stdout (tidak bisa digabung dengan --stdout).
    #[arg(long, conflicts_with = "stdout")]
    json: bool,

    /// Tulis laporan JSON ke file ini.
    #[arg(long, conflicts_with = "stdout")]
    report: Option<PathBuf>,

    /// Tampilkan rencana file output tanpa mengonversi/menulis apa pun.
    #[arg(long, conflicts_with_all = ["stdout", "output"])]
    dry_run: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum ExistsPolicy {
    Overwrite,
    Fail,
    Suffix,
}

impl From<ExistsPolicy> for OutputPolicy {
    fn from(value: ExistsPolicy) -> Self {
        match value {
            ExistsPolicy::Overwrite => OutputPolicy::Overwrite,
            ExistsPolicy::Fail => OutputPolicy::FailIfExists,
            ExistsPolicy::Suffix => OutputPolicy::UniqueSuffix,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum OcrArg {
    Auto,
    Off,
    Force,
}

impl From<OcrArg> for OcrMode {
    fn from(value: OcrArg) -> Self {
        match value {
            OcrArg::Auto => OcrMode::Auto,
            OcrArg::Off => OcrMode::Off,
            OcrArg::Force => OcrMode::Force,
        }
    }
}

#[derive(Serialize)]
struct ReportEnvelope<'a> {
    tool: &'static str,
    version: &'static str,
    total: usize,
    success: usize,
    failed: usize,
    files: &'a [ConvertReport],
}

#[derive(Serialize)]
struct PlannedFile {
    input_path: String,
    output_path: String,
}

#[derive(Serialize)]
struct DryRunEnvelope {
    tool: &'static str,
    version: &'static str,
    dry_run: bool,
    total: usize,
    files: Vec<PlannedFile>,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(success) => {
            if success {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> anyhow::Result<bool> {
    if cli.jobs > 0 {
        let _ = rayon::ThreadPoolBuilder::new()
            .num_threads(cli.jobs)
            .build_global();
    }

    let inputs = expand_inputs(&cli.inputs, cli.recursive)?;
    if inputs.is_empty() {
        anyhow::bail!("Tidak ada file dokumen yang didukung pada input.");
    }

    if cli.stdout && inputs.len() > 1 {
        anyhow::bail!("--stdout hanya mendukung satu input.");
    }
    if cli.output.is_some() && inputs.len() > 1 {
        anyhow::bail!("--output hanya mendukung satu input; gunakan --output-dir.");
    }

    let policy: OutputPolicy = cli.on_exists.into();

    if cli.dry_run {
        return dry_run(&cli, &inputs, policy);
    }

    let options = ConvertOptions {
        toc: !cli.no_toc,
        frontmatter: !cli.no_frontmatter,
        title: cli.title.clone(),
        timestamp: cli.timestamp.clone(),
        ocr: cli.ocr.into(),
        cancel: None,
    };

    if cli.stdout {
        let doc = convert_path(&inputs[0], &options)?;
        if !doc.assets.is_empty() {
            eprintln!(
                "peringatan: --stdout tidak menulis {} aset gambar; referensi tetap ada di Markdown.",
                doc.assets.len()
            );
        }
        print!("{}", doc.markdown);
        return Ok(true);
    }

    if let Some(output) = &cli.output {
        let doc = convert_path(&inputs[0], &options)?;
        let final_path = write_converted(&doc, output, policy)?;
        let report = ConvertReport {
            input_path: inputs[0].display().to_string(),
            output_path: Some(final_path.display().to_string()),
            source_format: doc.source_format.label().to_string(),
            title: doc.title,
            headings: doc.heading_count,
            words: doc.word_count,
            ocr_pages: doc.ocr_pages,
            empty_pages: doc.empty_pages,
            ok: true,
            error: None,
        };
        emit_reports(&[report], &cli)?;
        return Ok(true);
    }

    let reports = convert_batch(&inputs, cli.output_dir.as_deref(), &options, policy, |_| {});
    let failed = reports.iter().filter(|report| !report.ok).count();
    emit_reports(&reports, &cli)?;
    Ok(failed == 0)
}

fn dry_run(cli: &Cli, inputs: &[PathBuf], policy: OutputPolicy) -> anyhow::Result<bool> {
    let planned = plan_output_paths(inputs, cli.output_dir.as_deref(), policy);
    let files: Vec<PlannedFile> = inputs
        .iter()
        .zip(planned)
        .map(|(input, output)| PlannedFile {
            input_path: input.display().to_string(),
            output_path: output.display().to_string(),
        })
        .collect();

    let envelope = DryRunEnvelope {
        tool: "Markdoit",
        version: env!("CARGO_PKG_VERSION"),
        dry_run: true,
        total: files.len(),
        files,
    };

    if let Some(path) = &cli.report {
        write_json(path, &envelope)?;
    }
    if cli.json {
        println!("{}", serde_json::to_string_pretty(&envelope)?);
    } else {
        for file in &envelope.files {
            println!("RENCANA  {} -> {}", file.input_path, file.output_path);
        }
        println!(
            "{} file, tidak ada yang ditulis (--dry-run).",
            envelope.total
        );
    }
    Ok(true)
}

fn emit_reports(reports: &[ConvertReport], cli: &Cli) -> anyhow::Result<()> {
    let success = reports.iter().filter(|report| report.ok).count();
    let failed = reports.len() - success;
    let envelope = ReportEnvelope {
        tool: "Markdoit",
        version: env!("CARGO_PKG_VERSION"),
        total: reports.len(),
        success,
        failed,
        files: reports,
    };

    if let Some(path) = &cli.report {
        write_json(path, &envelope)?;
    }

    if cli.json {
        println!("{}", serde_json::to_string_pretty(&envelope)?);
        return Ok(());
    }

    for report in reports {
        if report.ok {
            if !cli.quiet {
                println!(
                    "OK  {} -> {} ({} heading, {} kata{})",
                    report.input_path,
                    report.output_path.as_deref().unwrap_or("-"),
                    report.headings,
                    report.words,
                    ocr_note(report.ocr_pages)
                );
            }
        } else {
            eprintln!(
                "ERR {}: {}",
                report.input_path,
                report
                    .error
                    .as_deref()
                    .unwrap_or("kesalahan tidak diketahui")
            );
        }
    }
    if !cli.quiet || failed > 0 {
        eprintln!("{success} berhasil, {failed} gagal.");
    }

    let with_empty_pages: Vec<&ConvertReport> = reports
        .iter()
        .filter(|report| report.ok && report.empty_pages > 0)
        .collect();
    // Peringatan ini detail per file; `--quiet` hanya menampilkan ringkasan.
    // Laporan JSON tetap memuat `empty_pages`.
    if !cli.quiet && !with_empty_pages.is_empty() {
        let names = with_empty_pages
            .iter()
            .map(|report| report.input_path.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        eprintln!(
            "PERHATIAN: {} file punya halaman kosong (audit truncation): {names}",
            with_empty_pages.len()
        );
    }
    Ok(())
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(path, serde_json::to_vec_pretty(value)?)?;
    Ok(())
}

fn ocr_note(pages: usize) -> String {
    if pages > 0 {
        format!(", {pages} hlm OCR")
    } else {
        String::new()
    }
}

fn expand_inputs(inputs: &[PathBuf], recursive: bool) -> anyhow::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for input in inputs {
        if input.is_dir() {
            walk_directory(input, recursive, &mut files)?;
        } else if input.is_file() {
            files.push(input.clone());
        } else {
            anyhow::bail!("Input tidak ditemukan: {}", input.display());
        }
    }
    files.sort();
    files.dedup();
    Ok(files)
}

fn walk_directory(dir: &Path, recursive: bool, out: &mut Vec<PathBuf>) -> anyhow::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            if recursive {
                walk_directory(&path, true, out)?;
            }
        } else if SourceFormat::from_path(&path).is_some() {
            out.push(path);
        }
    }
    Ok(())
}
