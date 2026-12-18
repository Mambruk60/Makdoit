use std::path::Path;

use criterion::{criterion_group, criterion_main, Criterion};
use markdoit_core::{convert_bytes, ConvertOptions, OcrMode, SourceFormat};

fn options() -> ConvertOptions {
    ConvertOptions {
        ocr: OcrMode::Off,
        timestamp: Some("2026-01-01 00:00:00".to_string()),
        ..ConvertOptions::default()
    }
}

fn csv_payload() -> String {
    let mut csv = String::from("nama;peran;kota;nilai\n");
    for index in 0..1000 {
        csv.push_str(&format!(
            "Nama {index};Peran {};Kota {};{}\n",
            index % 17,
            index % 31,
            index * 3
        ));
    }
    csv
}

fn html_payload() -> String {
    let mut html = String::from("<html><head><title>Benchmark</title></head><body>");
    for index in 0..200 {
        html.push_str(&format!(
            "<h2>Bagian {index}</h2><p>Paragraf dengan <strong>tebal</strong> dan \
             <a href=\"https://example.com/{index}\">tautan</a>.</p>\
             <ul><li>satu</li><li>dua</li><li>tiga</li></ul>"
        ));
    }
    html.push_str("</body></html>");
    html
}

fn benchmark_conversion(c: &mut Criterion) {
    let opts = options();
    let csv = csv_payload();
    let html = html_payload();

    c.bench_function("csv_1000_baris", |b| {
        b.iter(|| {
            convert_bytes(
                csv.as_bytes(),
                Path::new("bench.csv"),
                SourceFormat::Csv,
                &opts,
            )
            .unwrap()
        })
    });

    c.bench_function("html_200_bagian", |b| {
        b.iter(|| {
            convert_bytes(
                html.as_bytes(),
                Path::new("bench.html"),
                SourceFormat::Html,
                &opts,
            )
            .unwrap()
        })
    });
}

criterion_group!(benches, benchmark_conversion);
criterion_main!(benches);
