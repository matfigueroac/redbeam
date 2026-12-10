//! Mide cuadros de la lista con 10.000 marcas y una edición a mitad del recorrido.
use eframe::egui;
use redbim::model::settings::ThemeMode;
use redbim::pdf::io::open_demo_chile_document;
use redbim::ui::markups_list::{MarkupsListState, draw_markups_list_panel};
use redbim::ui::theme::RedBimTheme;
use std::time::Instant;

fn main() {
    let mut tab = open_demo_chile_document().unwrap();
    let samples = std::mem::take(&mut tab.markups);
    for i in 0..10_000 {
        let mut markup = samples[i % samples.len()].clone();
        markup.id = uuid::Uuid::new_v4();
        tab.markups.push(markup);
    }
    let ctx = egui::Context::default();
    let theme = RedBimTheme::from_mode(ThemeMode::Dark);
    let mut state = MarkupsListState::default();
    let mut times = Vec::new();
    let mut rebuilds = Vec::new();
    let mut filters = Vec::new();
    for frame in 0..101 {
        if frame >= 61 {
            state.filter_text = ["a", "ar", "sin coincidencias", ""][frame % 4].into();
        }
        if frame == 31 {
            tab.push_undo();
            tab.markups[0].subject = "Nueva revisión".into();
        }
        let start = Instant::now();
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1240., 340.),
                )),
                ..Default::default()
            },
            |ui| draw_markups_list_panel(ui, &mut tab, &mut state, &theme, &mut vec![]),
        );
        assert!(!output.shapes.is_empty());
        let elapsed = start.elapsed().as_secs_f64() * 1000.;
        if frame >= 61 {
            filters.push(elapsed);
        } else if matches!(frame, 0 | 31) {
            rebuilds.push(elapsed);
        } else {
            times.push(elapsed);
        }
    }
    times.sort_by(f64::total_cmp);
    filters.sort_by(f64::total_cmp);
    println!(
        "{{\"mediana_ms\":{:.3},\"p95_ms\":{:.3},\"actualizacion_ms\":{:.3},\"filtro_ms\":{:.3},\"filtro_p95_ms\":{:.3}}}",
        times[times.len() / 2],
        times[times.len() * 95 / 100],
        rebuilds[1],
        filters[filters.len() / 2],
        filters[filters.len() * 95 / 100],
    );
}
