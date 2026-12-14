use crate::model::document::DocumentTab;
use crate::model::search::{Hit, SearchResults, Target};
use crate::ui::actions::UiAction;
use crate::ui::theme::RedBimTheme;
use eframe::egui::{self, RichText, Stroke};

#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum Scope {
    #[default]
    All,
    Marks,
    Pages,
}

#[derive(Default)]
pub struct SearchPanel {
    pub query: String,
    pub focus: bool,
    results: SearchResults,
    scope: Scope,
    current: Option<usize>,
    last: Option<(uuid::Uuid, u64, u64, u64, bool, String)>,
}

impl SearchPanel {
    pub fn clear_results(&mut self) {
        self.results = SearchResults::default();
        self.last = None;
        self.current = None;
    }

    fn hits(&self) -> (&[Hit], &[Hit]) {
        let r = &self.results;
        match self.scope {
            Scope::All => (&r.mark_hits, &r.page_hits),
            Scope::Marks => (&r.mark_hits, &[]),
            Scope::Pages => (&[], &r.page_hits),
        }
    }

    fn hit(&self, index: usize) -> &Hit {
        let (marks, pages) = self.hits();
        if index < marks.len() {
            &marks[index]
        } else {
            &pages[index - marks.len()]
        }
    }

    fn activate(&mut self, index: usize, actions: &mut Vec<UiAction>) {
        self.current = Some(index);
        actions.push(match self.hit(index).target {
            Target::Markup(id) => UiAction::JumpToSearchMarkup(id),
            Target::Page(page) => UiAction::JumpToPageText(page),
        });
    }
}

fn next_index(current: Option<usize>, total: usize, backwards: bool) -> usize {
    if backwards {
        (current.unwrap_or(0) + total - 1) % total
    } else {
        current.map_or(0, |i| (i + 1) % total)
    }
}

pub fn draw_search_panel(
    ui: &mut egui::Ui,
    tab: Option<&DocumentTab>,
    search: &mut SearchPanel,
    theme: &RedBimTheme,
    actions: &mut Vec<UiAction>,
) {
    let Some(tab) = tab else {
        ui.label(RichText::new("Sin documento abierto").color(theme.text_muted));
        return;
    };

    let id = ui.make_persistent_id("search_query");
    let mut step = None;
    if ui.memory(|m| m.has_focus(id)) {
        step = ui.input_mut(|i| {
            if i.consume_key(egui::Modifiers::SHIFT, egui::Key::Enter) {
                Some(true)
            } else if i.consume_key(egui::Modifiers::NONE, egui::Key::Enter) {
                Some(false)
            } else {
                None
            }
        });
    }
    ui.horizontal(|ui| {
        let mut field = egui::TextEdit::singleline(&mut search.query)
            .id(id)
            .hint_text("Texto, código o medida")
            .desired_width(ui.available_width() - 34.0)
            .show(ui);
        if std::mem::take(&mut search.focus) {
            field.response.request_focus();
            field
                .state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::select_all(&field.galley)));
            field.state.store(ui.ctx(), id);
        }
        if ui
            .add_enabled(
                !search.query.is_empty(),
                egui::Button::new("×").min_size(egui::vec2(24., 22.)),
            )
            .on_hover_text("Limpiar búsqueda")
            .clicked()
        {
            search.query.clear();
            field.response.request_focus();
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.strong("OCR");
        for (label, all_pages) in [("Lámina", false), ("Todo el PDF", true)] {
            if ui.button(label).on_hover_text("Reconocer texto de escaneos en este equipo. Válido hasta cerrar o modificar el PDF.").clicked() {
                search.scope = Scope::All;
                actions.push(UiAction::RecognizeText { all_pages });
            }
        }
    });
    if !tab.ocr_pages.is_empty() {
        ui.small(format!(
            "OCR local · {} láminas procesadas",
            tab.ocr_pages.len()
        ));
    }
    if search.query.trim().is_empty() {
        search.clear_results();
        search.scope = Scope::All;
        ui.add_space(6.);
        ui.label(RichText::new("Busca en el texto de las láminas y en las marcas, incluidos comentarios y autores.").color(theme.text_secondary));
        return;
    }

    // Repainting a search panel must not involve visiting thousands of markups.
    let changed = if search
        .last
        .as_ref()
        .is_some_and(|(id, edit, render, ocr, ready, query)| {
            *id == tab.id
                && *edit == tab.edit_revision
                && *render == tab.render_revision
                && *ocr == tab.ocr_revision
                && *ready == tab.search_ready
                && query == &search.query
        }) {
        false
    } else {
        search.last = Some((
            tab.id,
            tab.edit_revision,
            tab.render_revision,
            tab.ocr_revision,
            tab.search_ready,
            search.query.clone(),
        ));
        search.results.refresh(tab, &search.query)
    };
    let old_scope = search.scope;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 3.;
        ui.selectable_value(&mut search.scope, Scope::All, "Todo");
        ui.selectable_value(
            &mut search.scope,
            Scope::Marks,
            format!("Marcas {}", search.results.mark_hits.len()),
        );
        ui.selectable_value(
            &mut search.scope,
            Scope::Pages,
            format!("PDF {}", search.results.page_hits.len()),
        );
    });
    let reset = changed || old_scope != search.scope;
    if reset {
        search.current = None;
    }
    let pending = !tab.search_ready && search.scope != Scope::Marks;
    if pending {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label("Leyendo texto del PDF…");
        });
    }
    let (marks, pages) = search.hits();
    let total = marks.len() + pages.len();
    if total == 0 {
        if !pending {
            ui.separator();
            ui.label(RichText::new("Sin coincidencias").strong());
            ui.label(
                RichText::new("Prueba otra palabra o cambia el filtro.")
                    .color(theme.text_secondary),
            );
        }
        return;
    }

    ui.horizontal(|ui| {
        let count = match search.current {
            Some(i) => format!("{} de {total}", i + 1),
            None if total == 1 => "1 resultado".to_owned(),
            None => format!("{total} resultados"),
        };
        ui.label(RichText::new(count).strong().color(theme.text_secondary));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            for (label, tip, backwards) in [
                ("↓", "Siguiente (Enter)", false),
                ("↑", "Anterior (Mayús+Enter)", true),
            ] {
                if ui
                    .add_sized([26., 22.], egui::Button::new(label))
                    .on_hover_text(tip)
                    .clicked()
                {
                    step = Some(backwards);
                    ui.memory_mut(|m| m.request_focus(id));
                }
            }
        });
    });
    ui.separator();
    const HEIGHT: f32 = 54.;
    let mut scroll = egui::ScrollArea::vertical().id_salt("search_results_scroll");
    if let Some(backwards) = step {
        let index = next_index(search.current, total, backwards);
        search.activate(index, actions);
        let top = index as f32 * (HEIGHT + ui.spacing().item_spacing.y);
        scroll =
            scroll.vertical_scroll_offset((top - (ui.available_height() - HEIGHT) / 2.).max(0.));
    } else if reset {
        scroll = scroll.vertical_scroll_offset(0.);
    }
    scroll.show_rows(ui, HEIGHT, total, |ui, range| {
        for i in range {
            let hit = search.hit(i);
            let (kind, color) = match hit.target {
                Target::Markup(_) => ("Marca", theme.accent_cyan),
                Target::Page(_) => ("PDF", theme.accent_green),
            };
            let title = format!("{kind}  ·  {}", tab.page_display_label(hit.page));
            let (rect, response) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), HEIGHT),
                egui::Sense::click(),
            );
            let active = search.current == Some(i);
            let fill = if active {
                theme.accent_red_soft
            } else if response.hovered() {
                theme.control_hover
            } else {
                theme.card_bg
            };
            let border = if active || response.has_focus() {
                theme.accent_red
            } else {
                theme.border
            };
            ui.painter().rect(
                rect,
                5.,
                fill,
                Stroke::new(1., border),
                egui::StrokeKind::Inside,
            );
            let mut row =
                ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(egui::vec2(9., 7.))));
            row.add(
                egui::Label::new(RichText::new(&title).strong().size(12.).color(color))
                    .truncate()
                    .selectable(false),
            );
            row.add(
                egui::Label::new(
                    RichText::new(&hit.snippet)
                        .size(12.)
                        .color(theme.text_primary),
                )
                .truncate()
                .selectable(false),
            );
            response.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::Role::Button,
                    true,
                    format!("{title} {}", hit.snippet),
                )
            });
            if response
                .on_hover_text(&hit.snippet)
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                search.activate(i, actions);
                ui.memory_mut(|m| m.request_focus(id));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::settings::ThemeMode;
    use crate::pdf::io::open_demo_chile_document;

    #[test]
    fn focused_search_wraps_in_both_directions_and_replaces_selection() {
        let ctx = egui::Context::default();
        let theme = RedBimTheme::from_mode(ThemeMode::Light);
        let mut tab = open_demo_chile_document().unwrap();
        tab.search_ready = true;
        tab.search_text_by_page = vec!["Z99".into(), "Z99".into(), "Y88".into()];
        let mut search = SearchPanel {
            query: "Z99".into(),
            focus: true,
            ..Default::default()
        };
        let mut frame = |events| {
            let mut actions = vec![];
            let _ = ctx.run_ui(
                egui::RawInput {
                    events,
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(212., 430.),
                    )),
                    ..Default::default()
                },
                |ui| draw_search_panel(ui, Some(&tab), &mut search, &theme, &mut actions),
            );
            actions
        };
        let enter = |modifiers| {
            vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }]
        };
        frame(vec![]);
        assert!(matches!(
            frame(enter(egui::Modifiers::NONE)).as_slice(),
            [UiAction::JumpToPageText(0)]
        ));
        assert!(matches!(
            frame(enter(egui::Modifiers::SHIFT)).as_slice(),
            [UiAction::JumpToPageText(1)]
        ));
        frame(vec![egui::Event::Text("Y88".into())]);
        assert!(matches!(
            frame(enter(egui::Modifiers::NONE)).as_slice(),
            [UiAction::JumpToPageText(2)]
        ));
    }
}
