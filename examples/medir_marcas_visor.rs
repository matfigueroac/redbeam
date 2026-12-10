//! Mide la ventana de marcas mediante el ciclo normal del visor nativo.
use eframe::egui;
use redbim::app::{LaunchConfig, RedBimApp};
use redbim::geometry::math::Point2;
use redbim::model::document::DocumentTab;
use redbim::pdf::{
    demo_blueprint::create_blank_pdf_bytes,
    io::{open_demo_chile_document, open_pdf_from_bytes},
};
use serde_json::json;
use std::time::{Duration, Instant};

const MARKS: usize = 10_000;
const PAGES: usize = 100;
const CYCLES: usize = 12;
const STEPS: usize = CYCLES * 4;

fn fixture() -> DocumentTab {
    let demo = open_demo_chile_document().unwrap();
    let page = &demo.pages[0];
    let mut tab = open_pdf_from_bytes(
        "Auditoría de 10.000 marcas",
        None,
        create_blank_pdf_bytes(page.width_pt, page.height_pt, PAGES),
    )
    .unwrap();
    for page_model in &mut tab.pages {
        page_model.scale = page.scale.clone();
    }
    tab.custom_columns = demo.custom_columns;
    for i in 0..MARKS {
        let mut mark = demo.markups[i % demo.markups.len()].clone();
        mark.id = uuid::Uuid::new_v4();
        mark.page_index = i / (MARKS / PAGES);
        tab.markups.push(mark);
    }
    let measure = tab
        .markups
        .iter()
        .find(|m| m.measurement_opts().is_some())
        .unwrap();
    tab.selected_ids = vec![measure.id];
    tab
}

struct Walk {
    app: RedBimApp,
    warm: usize,
    step: usize,
    active: Option<(&'static str, f64)>,
    started: Instant,
}

impl eframe::App for Walk {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let start = Instant::now();
        self.app.ui(ui, frame);
        let frame_ms = start.elapsed().as_secs_f64() * 1000.0;
        if self.step > STEPS {
            return;
        }
        assert!(self.started.elapsed() < Duration::from_secs(120));
        ui.ctx().request_repaint_after(Duration::from_millis(20));
        if self.app.base_textures.is_empty() || !self.app.tabs[0].search_ready {
            return;
        }
        self.warm += 1;
        if self.warm < 12 {
            return;
        }
        if let Some((edit, change_ms)) = self.active.take() {
            println!(
                "{}",
                json!({"edit": edit, "marks": MARKS, "pages": PAGES, "step": self.step, "change_ms": change_ms, "frame_ms": frame_ms})
            );
        }
        if self.step == STEPS {
            self.step += 1;
            self.app.force_close_allowed = true;
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        let tab = &mut self.app.tabs[0];
        let start = Instant::now();
        let action = match self.step % 4 {
            0 => {
                tab.push_undo();
                tab.markups[0].subject = format!("Revisión {}", self.step);
                "asunto"
            }
            1 => {
                assert!(tab.move_selection(Point2::new(1., 2.)));
                "mover"
            }
            2 => {
                assert!(tab.undo());
                "deshacer"
            }
            _ => {
                assert!(tab.redo());
                "rehacer"
            }
        };
        assert_eq!(tab.markups.len(), MARKS);
        self.active = Some((action, start.elapsed().as_secs_f64() * 1000.0));
        self.step += 1;
    }
}

fn main() -> eframe::Result<()> {
    let tab = fixture();
    eframe::run_native(
        "RedBeam · Medición de la lista de marcas",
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
            app.panels.markups_open = true;
            Ok(Box::new(Walk {
                app,
                warm: 0,
                step: 0,
                active: None,
                started: Instant::now(),
            }))
        }),
    )
}
