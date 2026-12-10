//! Genera un PDF escaneado reproducible y mide sus transformaciones.
use image::codecs::jpeg::JpegEncoder;
use lopdf::{Document, Object, Stream, dictionary};
use redbim::pdf::{
    color_process::{ColorProcessConfig, ColorProcessMode, apply_color_process_in_tab},
    io::open_pdf_file,
    optimize::{OptimizePreset, reduce_pdf_file_size_in_tab},
};
use std::{path::Path, time::Instant};

mod support;

fn generate(path: &Path) {
    let (width, height) = (3200, 2264);
    let mut pdf = Document::with_version("1.7");
    let root = pdf.new_object_id();
    let mut pages = Vec::new();
    let mut noise = 7u32;
    for page in 0..12 {
        let image = image::RgbImage::from_fn(width, height, |x, y| {
            noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
            let grain = (noise >> 27) as u8;
            let shade = if (x + page * 11) % 317 < 7 || y % 193 < 5 {
                28 + grain
            } else {
                222 + grain
            };
            image::Rgb([shade, shade.saturating_sub((x % 17) as u8), shade])
        });
        let mut jpg = Vec::new();
        JpegEncoder::new_with_quality(&mut jpg, 93)
            .encode_image(&image)
            .unwrap();
        let object = pdf.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject", "Subtype" => "Image", "Width" => width as i64,
                "Height" => height as i64, "ColorSpace" => "DeviceRGB",
                "BitsPerComponent" => 8, "Filter" => "DCTDecode"
            },
            jpg,
        ));
        let content = pdf.add_object(Stream::new(
            dictionary! {},
            b"q 2384 0 0 1684 0 0 cm /Scan Do Q".to_vec(),
        ));
        let id = pdf.add_object(dictionary! {
            "Type" => "Page", "Parent" => root, "Contents" => content,
            "Resources" => dictionary! { "XObject" => dictionary! { "Scan" => object } },
            "MediaBox" => vec![0.into(), 0.into(), 2384.into(), 1684.into()]
        });
        pages.push(Object::Reference(id));
    }
    pdf.objects.insert(
        root,
        Object::Dictionary(dictionary! {
            "Type" => "Pages", "Count" => pages.len() as i64, "Kids" => pages
        }),
    );
    let catalog = pdf.add_object(dictionary! { "Type" => "Catalog", "Pages" => root });
    pdf.trailer.set("Root", catalog);
    pdf.save(path).unwrap();
}

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let mode = args[0].to_str().unwrap();
    let path = Path::new(&args[1]);
    if mode == "generar" {
        generate(path);
        return;
    }
    let started = Instant::now();
    let mut doc = open_pdf_file(path).unwrap();
    let open_ms = started.elapsed().as_secs_f64() * 1000.0;
    let input_bytes = doc.raw_pdf_bytes.len();
    let start = Instant::now();
    let count = match mode {
        "color" => apply_color_process_in_tab(
            &mut doc,
            &ColorProcessConfig {
                mode: ColorProcessMode::BlackAndWhite { threshold: 180 },
                ..Default::default()
            },
        )
        .unwrap(),
        "reducir" => {
            reduce_pdf_file_size_in_tab(&mut doc, OptimizePreset::Balanced)
                .unwrap()
                .images_reencoded
        }
        _ => panic!("Usa generar, color o reducir"),
    };
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(count, 12);
    let bytes_out = doc.raw_pdf_bytes.len();
    let memory = support::memory();
    let image = redbim::pdf::renderer::render_page_rgba(
        &doc.raw_pdf_bytes,
        count - 1,
        800,
        &Default::default(),
        &Default::default(),
    )
    .unwrap();
    let pixels = image.premul_rgba.as_chunks::<4>().0;
    assert!(pixels.iter().any(|pixel| pixel[0] < 60));
    assert!(pixels.iter().any(|pixel| pixel[0] > 220));
    if mode == "color" {
        assert!(
            pixels
                .iter()
                .all(|pixel| pixel[0] == pixel[1] && pixel[1] == pixel[2])
        );
    }
    println!(
        "{}",
        serde_json::json!({
            "mode": mode, "pages": doc.pages.len(), "open_ms": open_ms,
            "operation_ms": elapsed_ms, "bytes_in": input_bytes, "bytes_out": bytes_out,
            "memory": memory
        })
    );
}
