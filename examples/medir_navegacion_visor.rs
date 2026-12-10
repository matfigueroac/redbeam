//! Repite rueda y arrastre en la ventana nativa con el mismo PDF.
use eframe::egui;
use redbim::{
    app::{LaunchConfig, RedBimApp},
    geometry::math::{Point2, Rect2},
    pdf::io::open_pdf_file,
};
use serde_json::json;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

const CYCLES: usize = 10;
const WHEEL_STEPS: usize = 4;
const PAN_STEPS: usize = 12;
const INPUT_INTERVAL: Duration = Duration::from_millis(20);
const ANCHOR: egui::Pos2 = egui::pos2(630., 410.);

#[derive(Clone, Copy)]
enum Gesture {
    Zoom,
    Pan,
}

impl Gesture {
    fn name(self) -> &'static str {
        match self {
            Self::Zoom => "zoom",
            Self::Pan => "desplazar",
        }
    }

    fn inputs(self) -> usize {
        match self {
            Self::Zoom => WHEEL_STEPS,
            Self::Pan => PAN_STEPS + 2,
        }
    }

    fn events(self, step: usize, input: &mut egui::RawInput) {
        match self {
            Self::Zoom => {
                input.events.push(egui::Event::PointerMoved(ANCHOR));
                input.events.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0., 130.),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            Self::Pan => {
                let x = 990. - 55. * step.min(PAN_STEPS) as f32;
                let pos = egui::pos2(x, 400.);
                input.events.push(egui::Event::PointerMoved(pos));
                if step == 0 || step > PAN_STEPS {
                    input.events.push(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Middle,
                        pressed: step == 0,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
            }
        }
    }
}

struct Sample {
    gesture: Gesture,
    start_zoom: f64,
    start_pan: Point2,
    sent: usize,
    next_input: Instant,
    last_input: Instant,
    settled: Option<Instant>,
    requests: usize,
    frames_ms: Vec<f64>,
    frame_gaps_ms: Vec<f64>,
    previous_frame: Option<Instant>,
}

fn ms(elapsed: Duration) -> f64 {
    elapsed.as_secs_f64() * 1000.
}

fn p95(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    values[(values.len() as f64 * 0.95).ceil() as usize - 1]
}

struct Walk {
    app: RedBimApp,
    started: Instant,
    sample: Option<Sample>,
    generation: Option<u64>,
    cycles: usize,
    warm: usize,
    capture: Option<PathBuf>,
    capture_requested: bool,
    last_progress: Instant,
}

impl Walk {
    fn start(&mut self, gesture: Gesture) {
        let cam = &self.app.tabs[0].camera;
        let now = Instant::now();
        self.last_progress = now;
        self.sample = Some(Sample {
            gesture,
            start_zoom: cam.zoom,
            start_pan: cam.pan,
            sent: 0,
            next_input: now,
            last_input: now,
            settled: None,
            requests: 0,
            frames_ms: vec![],
            frame_gaps_ms: vec![],
            previous_frame: None,
        });
    }

    fn reset_camera(&mut self) {
        let tab = &mut self.app.tabs[0];
        tab.camera.fit_page = false;
        tab.camera.zoom = 2.1;
        tab.camera.pan = Point2::new(tab.pages[0].width_pt * 0.16, tab.pages[0].height_pt * 0.21);
    }
}

impl eframe::App for Walk {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        if let Some(sample) = &mut self.sample
            && sample.sent < sample.gesture.inputs()
            && Instant::now() >= sample.next_input
        {
            sample.gesture.events(sample.sent, input);
            sample.sent += 1;
            sample.last_input = Instant::now();
            sample.next_input = sample.last_input + INPUT_INTERVAL;
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let start = Instant::now();
        self.app.ui(ui, frame);
        let end = Instant::now();
        assert!(self.started.elapsed() < Duration::from_secs(100));
        if self.cycles == CYCLES {
            self.app.force_close_allowed = true;
            if let Some(path) = self.capture.take() {
                let ctx = ui.ctx().clone();
                ui.ctx().request_screenshot(move |img| {
                    image::save_buffer(
                        path,
                        img.as_raw(),
                        img.width() as u32,
                        img.height() as u32,
                        image::ColorType::Rgba8,
                    )
                    .unwrap();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                });
                self.capture_requested = true;
                ui.ctx().request_repaint();
            }
            if self.capture_requested {
                return;
            }
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        ui.ctx().request_repaint_after(Duration::from_millis(6));
        let tab = &self.app.tabs[0];
        let cam = &tab.camera;
        let page = &tab.pages[0];
        let page_key = (tab.id, 0, false);
        let (width, height) = self.app.canvas.last_viewport_size;
        let view = Rect2::from_min_max(
            Point2::new(cam.pan.x.max(0.), cam.pan.y.max(0.)),
            Point2::new(
                (cam.pan.x + width / cam.zoom).min(page.width_pt),
                (cam.pan.y + height / cam.zoom).min(page.height_pt),
            ),
        );
        let fully_sharp = self.app.tile_textures.get(&page_key).is_some_and(|tile| {
            let crop = tile.crop_rect_pt;
            crop.min_x <= view.min_x + 1.0
                && crop.min_y <= view.min_y + 1.0
                && crop.max_x >= view.max_x - 1.0
                && crop.max_y >= view.max_y - 1.0
                && tile.scale_px_per_pt >= 0.75 * cam.zoom * f64::from(ui.ctx().pixels_per_point())
        });
        let generation = self
            .app
            .in_flight_tiles
            .get(&page_key)
            .map(|pending| pending.generation);
        let new_request = generation.is_some() && generation != self.generation;
        self.generation = generation;
        assert!(
            self.last_progress.elapsed() < Duration::from_secs(10),
            "Sin avance: ciclo {}, gesto {:?}, zoom {:.3}, pan {:?}, tamaño {:?}, búsqueda {}, cobertura {}, tile {:?}, pendiente {:?}",
            self.cycles,
            self.sample
                .as_ref()
                .map(|sample| (sample.gesture.name(), sample.sent)),
            cam.zoom,
            cam.pan,
            (width, height),
            tab.search_ready,
            fully_sharp,
            self.app
                .tile_textures
                .get(&page_key)
                .map(|tile| (tile.crop_rect_pt, tile.scale_px_per_pt)),
            self.app
                .in_flight_tiles
                .get(&page_key)
                .map(|tile| (tile.crop, tile.size)),
        );
        let Some(sample) = &mut self.sample else {
            if tab.search_ready && fully_sharp {
                self.warm += 1;
                if self.warm == 4 {
                    self.start(Gesture::Zoom);
                }
            }
            return;
        };
        if sample.sent == 0 {
            return;
        }
        sample.requests += usize::from(new_request);
        if sample.settled.is_none() {
            sample.frames_ms.push(ms(end - start));
            if let Some(previous) = sample.previous_frame.replace(start) {
                sample.frame_gaps_ms.push(ms(start - previous));
            }
        }
        if sample.sent < sample.gesture.inputs() || self.app.canvas.smooth_zoom.is_some() {
            return;
        }
        let settled = *sample.settled.get_or_insert(end);
        if !fully_sharp {
            return;
        }
        match sample.gesture {
            Gesture::Zoom => assert!(cam.zoom > sample.start_zoom * 1.5),
            Gesture::Pan => assert!(cam.pan.x > sample.start_pan.x + 50.),
        }
        println!(
            "{}",
            json!({
                "cycle": self.cycles + 1, "gesture": sample.gesture.name(),
                "input_to_sharp_ms": ms(end - sample.last_input),
                "settle_to_sharp_ms": ms(end - settled),
                "inputs": sample.sent, "tile_requests": sample.requests,
                "ui_p95_ms": p95(&mut sample.frames_ms),
                "frame_gap_p95_ms": p95(&mut sample.frame_gaps_ms),
                "zoom": cam.zoom, "pan_x": cam.pan.x, "pan_y": cam.pan.y
            })
        );
        match sample.gesture {
            Gesture::Zoom => self.start(Gesture::Pan),
            Gesture::Pan => {
                self.cycles += 1;
                self.warm = 0;
                self.last_progress = end;
                self.sample = None;
                if self.cycles < CYCLES {
                    self.reset_camera();
                } else {
                    ui.ctx().request_repaint();
                }
            }
        }
    }
}

fn main() -> eframe::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let path = PathBuf::from(args.next().expect("ruta del PDF"));
    let capture = args.next().map(PathBuf::from);
    let tab = open_pdf_file(&path).unwrap();
    eframe::run_native(
        "RedBeam · zoom y desplazamiento",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size([1280., 800.]),
            persist_window: false,
            ..Default::default()
        },
        Box::new(move |cc| {
            let mut app = RedBimApp::for_benchmark(
                cc,
                LaunchConfig {
                    files: vec![],
                    demo: false,
                    light_theme: false,
                    open_measurements_tab: false,
                    screenshot_out: None,
                },
            );
            app.add_and_activate_tab(tab, &cc.egui_ctx);
            app.panels.left_open = false;
            app.panels.right_open = false;
            app.panels.markups_open = false;
            let mut walk = Walk {
                app,
                started: Instant::now(),
                sample: None,
                generation: None,
                cycles: 0,
                warm: 0,
                capture,
                capture_requested: false,
                last_progress: Instant::now(),
            };
            walk.reset_camera();
            Ok(Box::new(walk))
        }),
    )
}
