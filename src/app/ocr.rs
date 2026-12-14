//! Local OCR. Operate on one raster at a time, never serialize recognized text.
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub(super) fn recognize(
    raw: Arc<Vec<u8>>,
    pages: std::ops::Range<usize>,
    cancel: &AtomicBool,
) -> Result<Vec<(usize, String)>, String> {
    let pdf = hayro::hayro_syntax::Pdf::new(raw).map_err(|e| format!("PDF inválido: {e:?}"))?;
    let settings = crate::pdf::renderer::default_interpreter_settings();
    let mut results = Vec::new();
    let engine = Engine::new()?;
    for page in pages {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let image = crate::pdf::renderer::render_page_from_pdf(
            &pdf,
            page,
            engine.limit,
            &settings,
            &Default::default(),
        )?;
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let text = engine.read(image)?;
        results.push((page, text));
    }
    Ok(results)
}

struct Engine {
    limit: u32,
    #[cfg(windows)]
    engine: windows::Media::Ocr::OcrEngine,
}

impl Engine {
    #[cfg(windows)]
    fn new() -> Result<Self, String> {
        use windows::Media::Ocr::OcrEngine;
        // windows-core initializes the MTA on demand. Its cached WinRT factories
        // outlive individual jobs, so never tear down the apartment between calls.
        let engine = OcrEngine::TryCreateFromUserProfileLanguages()
            .or_else(|_| OcrEngine::TryCreateFromLanguage(&OcrEngine::AvailableRecognizerLanguages()?.GetAt(0)?))
            .map_err(|_| "Instala el reconocimiento óptico de caracteres de tu idioma en Configuración de Windows.")?;
        let limit = OcrEngine::MaxImageDimension()
            .map_err(|e| e.to_string())?
            .min(3200);
        Ok(Self { engine, limit })
    }

    #[cfg(windows)]
    fn read(&self, image: crate::pdf::renderer::RgbaImageData) -> Result<String, String> {
        use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
        use windows::Security::Cryptography::CryptographicBuffer;
        if image.width.max(image.height) > self.limit as usize {
            return Err("El tamaño de la lámina supera el límite de OCR de Windows.".into());
        }
        let gray: Vec<u8> = image
            .premul_rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| {
                ((77 * u32::from(p[0]) + 150 * u32::from(p[1]) + 29 * u32::from(p[2])) >> 8) as u8
            })
            .collect();
        let run = || -> windows::core::Result<String> {
            let buf = CryptographicBuffer::CreateFromByteArray(&gray)?;
            let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
                &buf,
                BitmapPixelFormat::Gray8,
                image.width as i32,
                image.height as i32,
            )?;
            let text = self.engine.RecognizeAsync(&bitmap)?.join()?.Text()?;
            Ok(text.to_string_lossy())
        };
        run().map_err(|e| format!("Error de OCR: {e}"))
    }

    #[cfg(not(windows))]
    fn new() -> Result<Self, String> {
        Err("OCR requiere Windows".into())
    }
    #[cfg(not(windows))]
    fn read(&self, _: crate::pdf::renderer::RgbaImageData) -> Result<String, String> {
        unreachable!()
    }
}

#[cfg(all(test, windows))]
#[test]
#[ignore = "requires Windows OCR language pack"]
fn reads_rendered_plan_locally() {
    let tab = crate::pdf::io::open_demo_chile_document().unwrap();
    let pages = tab.pages.len();
    assert!(
        recognize(tab.raw_pdf_bytes.clone(), 0..pages, &AtomicBool::new(true))
            .unwrap()
            .is_empty()
    );
    let raw = tab.raw_pdf_bytes.clone();
    let first = std::thread::spawn(move || recognize(raw, 0..1, &AtomicBool::new(false)))
        .join()
        .unwrap()
        .unwrap();
    let results = recognize(tab.raw_pdf_bytes, 0..pages, &AtomicBool::new(false)).unwrap();
    assert_eq!(first[0], results[0]);
    assert_eq!(results.len(), pages);
    assert!(
        results
            .iter()
            .enumerate()
            .all(|(i, (page, text))| i == *page && !text.trim().is_empty())
    );
    let text = results[0].1.to_lowercase();
    println!("OCR: {}", text.chars().take(240).collect::<String>());
    assert!(
        text.len() > 50
            && [
                "planta",
                "plano",
                "escala",
                "cubierta",
                "chile",
                "arquitectura"
            ]
            .iter()
            .any(|s| text.contains(s))
    );
}
