//! Real Tesseract OCR engine (process adapter + TSV word-box parser).
//!
//! Zero external dependencies (`std` only, ponytail).
//! Parses `tesseract <image> stdout tsv` into `OcrRegion` word bounding boxes.

use std::process::Command;

use crate::computer_use::OcrRegion;

/// Parse Tesseract TSV output into `OcrRegion` word boxes.
/// Hostile/malformed lines are skipped or return typed errors without panicking.
pub fn parse_tesseract_tsv(tsv: &str) -> Result<Vec<OcrRegion>, String> {
    let mut regions = Vec::new();
    for (idx, line) in tsv.lines().enumerate() {
        if idx == 0 && line.starts_with("level\t") {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 12 {
            continue;
        }
        let level: i32 = cols[0].trim().parse().unwrap_or(0);
        if level != 5 {
            continue; // level 5 = word
        }
        let left: i32 = cols[6].trim().parse().map_err(|_| "invalid tsv left")?;
        let top: i32 = cols[7].trim().parse().map_err(|_| "invalid tsv top")?;
        let width: i32 = cols[8].trim().parse().map_err(|_| "invalid tsv width")?;
        let height: i32 = cols[9].trim().parse().map_err(|_| "invalid tsv height")?;
        let conf: f32 = cols[10].trim().parse().unwrap_or(-1.0);
        let text = cols[11].trim();
        if text.is_empty() || conf < 0.0 {
            continue;
        }
        regions.push(OcrRegion {
            text: text.to_string(),
            bounds: [left, top, left.saturating_add(width), top.saturating_add(height)],
            confidence: (conf / 100.0).clamp(0.0, 1.0),
        });
    }
    Ok(regions)
}

pub struct TesseractOcrEngine {
    pub lang: String,
}

impl Default for TesseractOcrEngine {
    fn default() -> Self {
        Self { lang: "eng".into() }
    }
}

impl TesseractOcrEngine {
    pub fn is_available() -> bool {
        Command::new("tesseract")
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    pub fn recognize_file(&self, image_path: &str) -> Result<Vec<OcrRegion>, String> {
        let out = Command::new("tesseract")
            .args([image_path, "stdout", "-l", &self.lang, "tsv"])
            .output()
            .map_err(|e| format!("tesseract exec failed: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(format!("tesseract error: {err}"));
        }
        let tsv = String::from_utf8_lossy(&out.stdout);
        parse_tesseract_tsv(&tsv)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_and_hostile_tsv_without_panic() {
        let sample = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
                      5\t1\t1\t1\t1\t1\t100\t200\t80\t24\t96.5\tSubmit\n\
                      5\t1\t1\t1\t1\t2\t190\t200\t60\t24\t-1\t\n\
                      malformed\tline\n";
        let res = parse_tesseract_tsv(sample).unwrap();
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].text, "Submit");
        assert_eq!(res[0].bounds, [100, 200, 180, 224]);
        assert!((res[0].confidence - 0.965).abs() < 0.01);
    }

    #[test]
    fn rejects_corrupt_coordinates_with_typed_error() {
        let bad = "5\t1\t1\t1\t1\t1\tNaN\t200\t80\t24\t90\tBad\n";
        assert!(parse_tesseract_tsv(bad).is_err());
    }
}
