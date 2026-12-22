//! Offline rounded-module SVG QR code generator styled for tliminal.

use qrcode::{Color, EcLevel, QrCode};

/// Generates a crisp inline SVG QR code with rounded squircle modules matching
/// the tliminal aesthetic (`#000000` ink on `#ffffff` background).
pub fn generate_qr_svg(content: &str) -> Result<String, String> {
    let code = QrCode::with_error_correction_level(content.as_bytes(), EcLevel::M)
        .map_err(|e| format!("Failed to encode QR code: {e}"))?;
    let width = code.width();
    let colors = code.to_colors();
    let quiet = 3usize;
    let total = width + quiet * 2;

    let mut path = String::with_capacity(width * width * 16);
    for y in 0..width {
        for x in 0..width {
            if colors[y * width + x] == Color::Dark {
                let px = x + quiet;
                let py = y + quiet;
                // Slightly rounded square module (0.88x0.88) for crisp tactile density
                path.push_str(&format!(
                    "M{:.2},{:.2}h.88a.22,.22 0 0 1 .22,.22v.44a.22,.22 0 0 1 -.22,.22h-.44a.22,.22 0 0 1 -.22,-.22v-.44a.22,.22 0 0 1 .22,-.22Z",
                    px as f32 + 0.06,
                    py as f32 + 0.06
                ));
            }
        }
    }

    // Cleaner exact rounded rect elements are tiny and pixel-sharp on all WebViews
    let mut rects = String::with_capacity(width * width * 40);
    for y in 0..width {
        for x in 0..width {
            if colors[y * width + x] == Color::Dark {
                let px = x + quiet;
                let py = y + quiet;
                rects.push_str(&format!(
                    "<rect x=\"{px}\" y=\"{py}\" width=\"0.92\" height=\"0.92\" rx=\"0.24\" ry=\"0.24\"/>"
                ));
            }
        }
    }
    let _ = path;

    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {total} {total}\" role=\"img\" aria-label=\"Pairing QR code\" shape-rendering=\"geometricPrecision\"><rect width=\"{total}\" height=\"{total}\" rx=\"2.2\" fill=\"#ffffff\"/><g fill=\"#000000\">{rects}</g></svg>"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_svg() {
        let svg = generate_qr_svg("tliminal://pair?host=192.168.1.10&port=47821&pin=123456").unwrap();
        assert!(svg.starts_with("<svg"));
        assert!(svg.contains("<rect"));
        assert!(svg.ends_with("</svg>"));
    }
}
