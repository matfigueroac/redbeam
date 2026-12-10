//! Carga una foto del PDF escaneado y mide su primera vista previa nativa.
use eframe::egui;
use redbim::app::{LaunchConfig, RedBimApp};
use redbim::geometry::math::Rect2;
use redbim::model::markup::{Markup, MarkupKind, MarkupStyle};
use redbim::pdf::base64_encode;
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Preview {
    app: RedBimApp,
    image: Option<Markup>,
    id: uuid::Uuid,
    started: Option<Instant>,
    max_frame: Duration,
    frames: usize,
}

impl eframe::App for Preview {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let start = Instant::now();
        self.app.ui(ui, frame);
        let elapsed = start.elapsed();
        if let Some(started) = self.started {
            self.frames += 1;
            self.max_frame = self.max_frame.max(elapsed);
            if let Some(texture) = self.app.image_textures.get(&self.id) {
                println!(
                    "{}",
                    serde_json::json!({
                        "preview_ms": started.elapsed().as_secs_f64() * 1000.,
                        "max_app_frame_ms": self.max_frame.as_secs_f64() * 1000.,
                        "app_frames": self.frames,
                        "texture_size": texture.size()
                    })
                );
                self.started = None;
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                assert!(
                    started.elapsed() < Duration::from_secs(10),
                    "Vista previa pendiente"
                );
            }
            return;
        }

        if self.app.base_textures.is_empty() {
            return;
        }
        if let Some(image) = self.image.take() {
            self.app.tabs[0].markups.push(image);
            self.started = Some(Instant::now());
            ui.ctx().request_repaint();
        }
    }
}

fn main() -> eframe::Result<()> {
    let path = std::env::args_os().nth(1).expect("PDF escaneado de prueba");
    let pdf = lopdf::Document::load(path).unwrap();
    let source: Arc<str> = base64_encode(
        &pdf.objects
            .values()
            .filter_map(|obj| obj.as_stream().ok())
            .find(|stream| {
                stream
                    .dict
                    .get(b"Subtype")
                    .and_then(lopdf::Object::as_name)
                    .ok()
                    == Some(b"Image")
            })
            .unwrap()
            .content,
    )
    .into();
    drop(pdf);
    let image = Markup::new(
        0,
        "Foto de terreno",
        "RedBeam",
        MarkupStyle::default(),
        MarkupKind::Image {
            rect: Rect2::from_xywh(40., 40., 600., 425.),
            png_b64: source,
            caption: "Foto de prueba".into(),
        },
    );
    let id = image.id;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1280., 800.]),
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native(
        "RedBeam · Imagen de alta resolución",
        options,
        Box::new(|cc| {
            Ok(Box::new(Preview {
                app: RedBimApp::for_benchmark(
                    cc,
                    LaunchConfig {
                        files: vec![],
                        demo: true,
                        light_theme: false,
                        open_measurements_tab: false,
                        screenshot_out: None,
                    },
                ),
                image: Some(image),
                id,
                started: None,
                max_frame: Duration::ZERO,
                frames: 0,
            }))
        }),
    )
}
