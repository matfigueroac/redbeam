use crate::model::document::DocumentTab;
use crate::model::scale::parse_page_range;
use crate::pdf::renderer::{default_interpreter_settings, render_page_from_pdf};
use hayro::RenderSettings;
use lopdf::content::{Content, Operation};
use lopdf::{Document, Object, Stream, dictionary};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorProcessMode {
    /// Clean grayscale conversion (preserves line weights & shading).
    Grayscale,
    /// High-contrast pure Black & White with luminance threshold (ideal for scans & faint CAD).
    BlackAndWhite { threshold: u8 },
    /// Remaps all dark linework to a single tint color (e.g. cool gray or blueprint blue).
    TintColor { color: [u8; 3] },
    /// Inverts page colors (useful for dark-background CAD sheets).
    Invert,
}

impl ColorProcessMode {
    pub fn label_es(self) -> &'static str {
        match self {
            Self::Grayscale => "Escala de grises",
            Self::BlackAndWhite { .. } => "Blanco y Negro puro (Alto contraste)",
            Self::TintColor { .. } => "Colorear líneas del plano (Tinte único)",
            Self::Invert => "Invertir colores (Fondo oscuro ↔ claro)",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ColorProcessConfig {
    pub mode: ColorProcessMode,
    /// Empty string = all pages; `"current"` handled by caller or explicit range like `"1-3, 5"`.
    pub page_range: String,
    pub max_side_px: u32,
}

impl Default for ColorProcessConfig {
    fn default() -> Self {
        Self {
            mode: ColorProcessMode::Grayscale,
            page_range: String::new(),
            max_side_px: 2200,
        }
    }
}

/// Processes colors on selected pages of `tab` (mirroring Bluebeam's `SCmdColorProcess`)
/// while preserving all live markups, measurements, scales, spaces, and labels intact.
pub fn apply_color_process_in_tab(
    tab: &mut DocumentTab,
    cfg: &ColorProcessConfig,
) -> Result<usize, String> {
    apply_color_process_in_tab_with_cancel(tab, cfg, || false)
}

pub(crate) fn apply_color_process_in_tab_with_cancel(
    tab: &mut DocumentTab,
    cfg: &ColorProcessConfig,
    cancelled: impl Fn() -> bool,
) -> Result<usize, String> {
    let total_pages = tab.pages.len();
    if total_pages == 0 {
        return Err("El documento no contiene páginas.".to_string());
    }

    let targets: Vec<usize> = if cfg.page_range.trim().is_empty() {
        (0..total_pages).collect()
    } else {
        let p = parse_page_range(&cfg.page_range, total_pages);
        if p.is_empty() {
            return Err("Rango de páginas inválido (ej: 1-3, 5).".to_string());
        }
        p
    };

    let mut doc =
        Document::load_mem(&tab.raw_pdf_bytes).map_err(|e| format!("Error lopdf: {e}"))?;
    let source = hayro::hayro_syntax::Pdf::new(tab.raw_pdf_bytes.clone())
        .map_err(|e| format!("PDF inv\u{e1}lido: {e:?}"))?;
    let pages_map = doc.get_pages();
    let interp = default_interpreter_settings();
    let rs = RenderSettings::default();
    let max_px = cfg.max_side_px.clamp(800, 3600);
    let mut processed = Vec::with_capacity(targets.len());

    for page_idx in targets {
        if cancelled() {
            return Err("Operaci\u{f3}n cancelada.".into());
        }
        let Some(&page_id) = pages_map.get(&(page_idx as u32 + 1)) else {
            continue;
        };
        let Some(page_model) = tab.pages.get(page_idx) else {
            continue;
        };
        let w_pt = page_model.width_pt;
        let h_pt = page_model.height_pt;

        let rendered = render_page_from_pdf(&source, page_idx, max_px, &interp, &rs)?;
        let w = rendered.width;
        let h = rendered.height;
        if w == 0 || h == 0 {
            continue;
        }

        let img_stream = match cfg.mode {
            ColorProcessMode::Grayscale => {
                let mut gray = Vec::with_capacity(w * h);
                for px in rendered.premul_rgba.as_chunks::<4>().0 {
                    let lum = (0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    gray.push(lum);
                }
                let mut s = Stream::new(
                    dictionary! {
                        "Type" => "XObject",
                        "Subtype" => "Image",
                        "Width" => (w as i64),
                        "Height" => (h as i64),
                        "ColorSpace" => "DeviceGray",
                        "BitsPerComponent" => 8i64,
                    },
                    gray,
                );
                let _ = s.compress();
                s
            }
            ColorProcessMode::BlackAndWhite { threshold } => {
                let mut gray = vec![0; w.div_ceil(8) * h];
                pack_monochrome(&rendered.premul_rgba, w, threshold, &mut gray);
                let mut s = Stream::new(
                    dictionary! {
                        "Type" => "XObject",
                        "Subtype" => "Image",
                        "Width" => (w as i64),
                        "Height" => (h as i64),
                        "ColorSpace" => "DeviceGray",
                        "BitsPerComponent" => 1i64,
                    },
                    gray,
                );
                let _ = s.compress();
                s
            }
            ColorProcessMode::TintColor {
                color: [tr, tg, tb],
            } => {
                let mut rgb = Vec::with_capacity(w * h * 3);
                for px in rendered.premul_rgba.as_chunks::<4>().0 {
                    let lum = 0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32;
                    let ink = ((255.0 - lum) / 255.0).clamp(0.0, 1.0);
                    rgb.push((255.0 - ink * (255.0 - tr as f32)).round() as u8);
                    rgb.push((255.0 - ink * (255.0 - tg as f32)).round() as u8);
                    rgb.push((255.0 - ink * (255.0 - tb as f32)).round() as u8);
                }
                let mut s = Stream::new(
                    dictionary! {
                        "Type" => "XObject",
                        "Subtype" => "Image",
                        "Width" => (w as i64),
                        "Height" => (h as i64),
                        "ColorSpace" => "DeviceRGB",
                        "BitsPerComponent" => 8i64,
                    },
                    rgb,
                );
                let _ = s.compress();
                s
            }
            ColorProcessMode::Invert => {
                let mut rgb = Vec::with_capacity(w * h * 3);
                for px in rendered.premul_rgba.as_chunks::<4>().0 {
                    rgb.push(255u8.saturating_sub(px[0]));
                    rgb.push(255u8.saturating_sub(px[1]));
                    rgb.push(255u8.saturating_sub(px[2]));
                }
                let mut s = Stream::new(
                    dictionary! {
                        "Type" => "XObject",
                        "Subtype" => "Image",
                        "Width" => (w as i64),
                        "Height" => (h as i64),
                        "ColorSpace" => "DeviceRGB",
                        "BitsPerComponent" => 8i64,
                    },
                    rgb,
                );
                let _ = s.compress();
                s
            }
        };

        let img_id = doc.add_object(img_stream);
        let ops = vec![
            Operation::new("q", vec![]),
            Operation::new(
                "cm",
                vec![
                    w_pt.into(),
                    0.0.into(),
                    0.0.into(),
                    h_pt.into(),
                    0.0.into(),
                    0.0.into(),
                ],
            ),
            Operation::new("Do", vec![Object::Name(b"CP_IMG".to_vec())]),
            Operation::new("Q", vec![]),
        ];
        let content_bytes = Content { operations: ops }.encode().unwrap_or_default();
        let mut cstream = Stream::new(dictionary! {}, content_bytes);
        let _ = cstream.compress();
        let content_id = doc.add_object(cstream);

        if let Ok(page_dict) = doc.get_dictionary_mut(page_id) {
            page_dict.set(
                "MediaBox",
                vec![0.0.into(), 0.0.into(), w_pt.into(), h_pt.into()],
            );
            page_dict.remove(b"CropBox");
            page_dict.set("Rotate", 0i64);
            page_dict.set("Contents", content_id);
            page_dict.set(
                "Resources",
                dictionary! {
                    "XObject" => dictionary! { "CP_IMG" => img_id },
                },
            );
        }
        processed.push(page_idx);
    }

    doc.prune_objects();
    let mut out = Vec::new();
    doc.save_to(&mut out)
        .map_err(|e| format!("Error guardando PDF procesado: {e}"))?;
    if cancelled() {
        return Err("Operaci\u{f3}n cancelada.".into());
    }
    for &page_idx in &processed {
        let pm = &mut tab.pages[page_idx];
        pm.pdf_crop_box = Some([0., 0., pm.width_pt, pm.height_pt]);
        pm.pdf_native_rotation = 0;
        pm.rotation_deg = 0;
    }
    tab.raw_pdf_bytes = out.into();
    tab.undo_stack.clear();
    tab.redo_stack.clear();
    tab.dirty = true;
    Ok(processed.len())
}

/// PDF rows start on byte boundaries. White pixels set the corresponding high bit.
fn pack_monochrome(rgba: &[u8], width: usize, threshold: u8, out: &mut [u8]) {
    for (row, dst) in rgba
        .chunks_exact(width * 4)
        .zip(out.chunks_exact_mut(width.div_ceil(8)))
    {
        for (pixels, byte) in row.chunks(32).zip(dst) {
            for (bit, px) in pixels.as_chunks::<4>().0.iter().enumerate() {
                let lum = (0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32)
                    .round() as u8;
                *byte |= u8::from(lum >= threshold) << (7 - bit);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monochrome_keeps_threshold_and_row_padding() {
        let rgba: Vec<_> = [0, 128, 255, 128, 127, 255]
            .into_iter()
            .flat_map(|level| [level, level, level, 255])
            .collect();
        let mut out = [0; 2];
        pack_monochrome(&rgba, 3, 128, &mut out);
        assert_eq!(out, [0b0110_0000, 0b1010_0000]);
    }
}
