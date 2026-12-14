//! cargo run --release --locked --example auditar_visor [-- modo captura.png]
use eframe::egui;
use redbim::app::{LaunchConfig, RedBimApp, RightPanelTab};
use redbim::model::{document::SplitViewMode, settings::ThemeMode};
use redbim::pdf::io::open_demo_chile_document;
use redbim::ui::{
    left_panels::{LeftPanelTab, draw_left_panel},
    theme::RedBimTheme,
};
use std::time::Instant;

fn main() -> eframe::Result<()> {
    let mut args = std::env::args().skip(1);
    let Some(mode) = args.next() else {
        let mut tab = open_demo_chile_document().unwrap();
        tab.pages.resize(1000, tab.pages[0].clone());
        for (i, page) in tab.pages.iter_mut().enumerate() {
            page.page_index = i;
            page.label = None;
        }
        let ctx = egui::Context::default();
        let theme = RedBimTheme::from_mode(ThemeMode::Dark);
        let mut settings = Default::default();
        let mut chest = Default::default();
        let mut times = Vec::new();
        let mut shapes = 0;
        for _ in 0..31 {
            let start = Instant::now();
            let out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(240., 700.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    draw_left_panel(
                        ui,
                        LeftPanelTab::Thumbnails,
                        Some(&mut tab),
                        &mut chest,
                        &mut String::new(),
                        None,
                        &mut String::new(),
                        &Default::default(),
                        &mut settings,
                        &theme,
                        &mut vec![],
                    );
                },
            );
            times.push(start.elapsed());
            shapes = out.shapes.len();
        }
        times.remove(0);
        times.sort();
        println!(
            "1000 láminas, 30 frames, mediana {:?}, p95 {:?}, formas {}",
            (times[14] + times[15]) / 2,
            times[28],
            shapes
        );
        return Ok(());
    };
    let path = args.next().expect("ruta PNG");
    let size = if mode == "ocr" {
        [740., 470.]
    } else if mode.ends_with("compacto") {
        [960., 620.]
    } else {
        [1440., 880.]
    };
    eframe::run_native(
        "RedBeam · validación",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size(size),
            persist_window: false,
            ..Default::default()
        },
        Box::new(move |cc| {
            let mut app = RedBimApp::new(
                cc,
                LaunchConfig {
                    demo: mode != "portada",
                    files: vec![],
                    light_theme: mode == "medir",
                    open_measurements_tab: mode == "medir",
                    screenshot_out: Some(path.into()),
                },
            );
            if app.tabs.is_empty() {
                return Ok(Box::new(app));
            }
            app.left_tab = if mode == "medir" {
                LeftPanelTab::ToolChest
            } else {
                LeftPanelTab::Thumbnails
            };
            app.panels.left_open = true;
            app.settings.panel_left_open = true;
            app.panels.right_open = mode != "dividir";
            app.settings.panel_right_open = app.panels.right_open;
            let tab = &mut app.tabs[0];
            match mode.as_str() {
                "enfoque" => app.focus_mode = true,
                "dividir" => {
                    tab.split_mode = SplitViewMode::Vertical;
                    tab.secondary_camera.page_index = 1;
                }
                "marcas" | "marcas-compacto" => app.panels.markups_open = true,
                "notas" => app.right_tab = RightPanelTab::Notes,
                "ocr" => app.right_tab = RightPanelTab::Search,
                "medir" => {}
                _ => {
                    tab.selected_ids = tab.markups.iter().take(2).map(|m| m.id).collect();
                }
            }
            Ok(Box::new(app))
        }),
    )
}
