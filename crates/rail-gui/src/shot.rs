//! Writes a picture of the window as a BMP file, so that the drawing can be checked.

use eframe::egui;
use std::io::Write;

/// Saves `image` as an uncompressed 24-bit BMP.
pub fn save(path: &std::path::Path, image: &egui::ColorImage) -> std::io::Result<()> {
    let [w, h] = image.resolution();
    let row = (w * 3).div_ceil(4) * 4;
    let size = u32::try_from(54 + row * h).unwrap_or(u32::MAX);
    let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
    out.write_all(b"BM")?;
    for v in [size, 0, 54, 40] {
        out.write_all(&v.to_le_bytes())?;
    }
    for v in [w, h] {
        out.write_all(&i32::try_from(v).unwrap_or(0).to_le_bytes())?;
    }
    out.write_all(&1u16.to_le_bytes())?;
    out.write_all(&24u16.to_le_bytes())?;
    out.write_all(&[0; 24])?;
    for y in (0..h).rev() {
        let mut line = Vec::with_capacity(row);
        for p in &image.pixels()[y * w..(y + 1) * w] {
            line.extend_from_slice(&[p.b(), p.g(), p.r()]);
        }
        line.resize(row, 0);
        out.write_all(&line)?;
    }
    out.flush()
}
