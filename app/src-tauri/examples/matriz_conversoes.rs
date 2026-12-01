//! Varredura de conversões: para cada arquivo de `exemplos/`, roda TODAS
//! as conversões que a roda oferece para aquele tipo de arquivo (mesma
//! classificação de `src/formats.ts`) e valida o resultado de verdade:
//! assinatura do formato, imagem decodificável com as mesmas dimensões,
//! texto com acentuação preservada.
//!
//! ```bash
//! cd app/src-tauri
//! cargo run --example matriz_conversoes -- <pasta de saída>
//! ```
//!
//! O texto dentro dos PDFs gerados não é verificado aqui (exige um leitor
//! de PDF); a varredura imprime a lista de PDFs para conferência à parte.

#[path = "../src/document_convert.rs"]
#[allow(dead_code)]
mod document_convert;
#[path = "../src/image_convert.rs"]
#[allow(dead_code)]
mod image_convert;
#[path = "../src/table_convert.rs"]
#[allow(dead_code)]
mod table_convert;

use std::path::{Path, PathBuf};
use std::time::Instant;

const IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "png", "webp", "tiff", "tif", "bmp", "svg"];
const TABLE_EXTS: &[&str] = &["csv", "tsv", "txt", "xlsx", "xls", "xlsb", "ods"];
const DOCUMENT_EXTS: &[&str] = &["docx", "doc", "odt", "rtf", "txt", "pdf", "md"];

#[derive(Clone, Copy, PartialEq)]
enum Domain {
    Image,
    Table,
    Document,
}

/// Espelho de `classifyDomain` em `src/formats.ts`.
fn classify(path: &Path) -> Option<Domain> {
    let ext = path.extension()?.to_str()?.to_lowercase();
    if IMAGE_EXTS.contains(&ext.as_str()) {
        Some(Domain::Image)
    } else if DOCUMENT_EXTS.contains(&ext.as_str()) {
        Some(Domain::Document)
    } else if TABLE_EXTS.contains(&ext.as_str()) {
        Some(Domain::Table)
    } else {
        None
    }
}

/// Espelho de `availableTargets` em `src/formats.ts`: combinações que a
/// roda não oferece.
fn offered(domain: Domain, src: &Path, target: &str) -> bool {
    if domain != Domain::Document {
        return true;
    }
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if ext == "pdf" {
        return false;
    }
    target != "md" || ext == "txt" || ext == "md"
}

/// Trechos que precisam sobreviver à conversão de texto (os arquivos de
/// exemplo têm esses trechos, com acento).
const DOC_MARKERS: &[&str] = &["Relatório de exemplo", "acentuação"];
const TABLE_MARKERS: &[&str] = &["Técnico Judiciário", "2021"];

fn validate(out: &Path, target: &str, src: &Path, domain: Domain) -> Result<String, String> {
    let bytes = std::fs::read(out).map_err(|e| format!("não abre a saída: {e}"))?;
    if bytes.is_empty() {
        return Err("arquivo vazio".into());
    }
    let starts = |sig: &[u8]| bytes.starts_with(sig);
    let sig_ok = match target {
        "pdf" => starts(b"%PDF"),
        "png" => starts(b"\x89PNG"),
        "jpg" => starts(b"\xFF\xD8\xFF"),
        "bmp" => starts(b"BM"),
        "tiff" => starts(b"II*\0") || starts(b"MM\0*"),
        "webp" => starts(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
        "avif" => bytes.get(4..12) == Some(b"ftypavif"),
        "docx" | "odt" | "xlsx" => starts(b"PK\x03\x04"),
        "doc" => starts(b"\xD0\xCF\x11\xE0"),
        "rtf" => starts(b"{\\rtf"),
        _ => true,
    };
    if !sig_ok {
        return Err(format!("assinatura errada para {target}"));
    }

    // Imagem: decodifica a saída e compara dimensões com a origem.
    if domain == Domain::Image && target != "pdf" && target != "avif" {
        let got = image::open(out).map_err(|e| format!("saída não decodifica: {e}"))?;
        if let Ok(orig) = image_convert::load_source_image(src) {
            if (got.width(), got.height()) != (orig.width(), orig.height()) {
                return Err(format!(
                    "dimensões mudaram: {}x{} -> {}x{}",
                    orig.width(),
                    orig.height(),
                    got.width(),
                    got.height()
                ));
            }
        }
        return Ok(format!("{}x{}", got.width(), got.height()));
    }

    // Texto puro: confere conteúdo e acentuação.
    if matches!(target, "txt" | "md" | "csv") {
        let text = String::from_utf8(bytes).map_err(|_| "saída não é UTF-8 válido".to_string())?;
        let markers = if domain == Domain::Table { TABLE_MARKERS } else { DOC_MARKERS };
        for m in markers {
            if !text.contains(m) {
                return Err(format!("texto \"{m}\" não aparece na saída"));
            }
        }
        if text.starts_with('\u{feff}') {
            return Err("saída começa com BOM".into());
        }
    }

    Ok(format!("{} bytes", std::fs::metadata(out).map(|m| m.len()).unwrap_or(0)))
}

fn main() {
    let out_root = PathBuf::from(
        std::env::args()
            .nth(1)
            .expect("uso: matriz_conversoes <pasta de saída>"),
    );
    let _ = std::fs::remove_dir_all(&out_root);

    let samples_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../exemplos");
    let mut samples: Vec<PathBuf> = std::fs::read_dir(&samples_dir)
        .expect("pasta exemplos/ não encontrada")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && classify(p).is_some())
        .filter(|p| p.file_name().is_some_and(|n| n != "README.md"))
        .collect();
    samples.sort();

    let (mut ok, mut fail) = (0, 0);
    let mut pdfs = Vec::new();

    for src in &samples {
        let domain = classify(src).unwrap();
        let targets = match domain {
            Domain::Image => image_convert::supported_target_formats(),
            Domain::Table => table_convert::supported_target_formats(),
            Domain::Document => document_convert::supported_target_formats(),
        };
        let name = src.file_name().unwrap().to_string_lossy().to_string();

        for target in targets {
            if !offered(domain, src, target) {
                continue;
            }
            // Uma pasta por par, para nenhuma saída sobrescrever outra.
            let out_dir = out_root.join(format!("{name}__{target}"));
            std::fs::create_dir_all(&out_dir).unwrap();

            let t = Instant::now();
            let src_s = src.to_str().unwrap();
            let out_s = out_dir.to_str().unwrap();
            let result = match domain {
                Domain::Image => image_convert::convert_image(src_s, out_s, target),
                Domain::Table => table_convert::convert_table(src_s, out_s, target),
                Domain::Document => document_convert::convert_document(src_s, out_s, target),
            };
            let ms = t.elapsed().as_millis();

            let verdict = result
                .map_err(|e| e.to_string())
                .and_then(|p| {
                    let p = PathBuf::from(p);
                    let v = validate(&p, target, src, domain);
                    if v.is_ok() && target == "pdf" {
                        pdfs.push(p.clone());
                    }
                    v
                });

            match verdict {
                Ok(info) => {
                    ok += 1;
                    println!("OK     {name:<32} -> {target:<5} {ms:>6} ms  {info}");
                }
                Err(e) => {
                    fail += 1;
                    let e = e.replace('\n', " ");
                    let e: String = e.chars().take(160).collect();
                    println!("FALHA  {name:<32} -> {target:<5} {ms:>6} ms  {e}");
                }
            }
        }
    }

    println!("\n{ok} ok, {fail} falhas");
    println!("\nPDFs gerados:");
    for p in pdfs {
        println!("{}", p.display());
    }
}
