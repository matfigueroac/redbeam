//! cargo run --locked --release --example buscar_planos [-- captura.png]
use eframe::egui;
use redbim::app::{LaunchConfig, RedBimApp, RightPanelTab};
use redbim::model::settings::ThemeMode;
use redbim::pdf::io::open_demo_chile_document;
use redbim::ui::{search_panel::draw_search_panel, theme::RedBimTheme};
use std::time::Instant;

fn main() -> eframe::Result<()> {
    let mut tab = open_demo_chile_document().unwrap();
    tab.pages.resize(500, tab.pages[0].clone());
    tab.search_text_by_page =
        vec![format!("{} CUBIERTA FV", "Plano de estructura 1:100 ".repeat(300)); 500];
    tab.search_ready = true;
    let mut search = redbim::ui::search_panel::SearchPanel::default();
    search.query = "cubierta".to_owned();
    let ctx = egui::Context::default();
    let theme = RedBimTheme::from_mode(ThemeMode::Dark);
    let mut times = Vec::new();
    for _ in 0..31 {
        let start = Instant::now();
        let _ = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(300., 650.),
                )),
                ..Default::default()
            },
            |ui| {
                draw_search_panel(ui, Some(&tab), &mut search, &theme, &mut vec![]);
            },
        );
        times.push(start.elapsed());
    }
    println!("Primera consulta {:?}", times.remove(0));
    times.sort();
    println!(
        "30 repintados, mediana {:?}, p95 {:?}",
        (times[14] + times[15]) / 2,
        times[28]
    );
    let Some(path) = std::env::args_os().nth(1) else {
        return Ok(());
    };
    eframe::run_native(
        "RedBeam - Buscar",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size([1280., 800.]),
            ..Default::default()
        },
        Box::new(move |cc| {
            let mut app = RedBimApp::new(
                cc,
                LaunchConfig {
                    demo: true,
                    light_theme: false,
                    open_measurements_tab: false,
                    files: vec![],
                    screenshot_out: Some(path.into()),
                },
            );
            app.right_tab = RightPanelTab::Search;
            app.settings.panel_right_open = true;
            app.panels.right_open = true;
            app.search.query = search.query;
            Ok(Box::new(app))
        }),
    )
}
