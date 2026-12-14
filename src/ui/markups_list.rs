use crate::model::document::DocumentTab;
use crate::model::markup::MarkupStatus;
use crate::model::units::{format_area, format_length, format_volume};
use crate::ui::actions::{DialogRequest, UiAction};
use crate::ui::theme::RedBimTheme;
use eframe::egui::{self, RichText};
use uuid::Uuid;

mod rows;
use rows::{MarkupRows, MarkupsTable};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortColumn {
    #[default]
    Page,
    Space,
    Type,
    Subject,
    Author,
    Status,
    Measurement,
    Total,
}

#[derive(Debug, PartialEq, Eq)]
struct ListKey {
    document: Uuid,
    edit_revision: u64,
    render_revision: u64,
    page_filter: Option<usize>,
    status: Option<MarkupStatus>,
    query: String,
    sort: SortColumn,
    ascending: bool,
}

impl ListKey {
    fn refines(&self, old: &Self) -> bool {
        self.document == old.document
            && self.edit_revision == old.edit_revision
            && self.render_revision == old.render_revision
            && self.sort == old.sort
            && self.ascending == old.ascending
            && self.status == old.status
            && self.page_filter == old.page_filter
            && self.query.starts_with(&old.query)
    }
}

#[derive(Debug)]
pub struct MarkupsListState {
    pub filter_text: String,
    pub status_filter: Option<MarkupStatus>,
    pub current_page_only: bool,
    pub sort_col: SortColumn,
    pub sort_asc: bool,
    table: Option<(ListKey, MarkupsTable)>,
    row_cache: MarkupRows,
}

impl Default for MarkupsListState {
    fn default() -> Self {
        Self {
            filter_text: String::new(),
            status_filter: None,
            current_page_only: false,
            sort_col: SortColumn::Page,
            sort_asc: true,
            table: None,
            row_cache: MarkupRows::default(),
        }
    }
}

impl MarkupsListState {
    pub(crate) fn forget_document(&mut self, id: Uuid) {
        if self
            .table
            .as_ref()
            .is_some_and(|(key, _)| key.document == id)
        {
            *self = Self::default();
        }
    }
}

pub fn draw_markups_list_panel(
    ui: &mut egui::Ui,
    tab: &mut DocumentTab,
    state: &mut MarkupsListState,
    theme: &RedBimTheme,
    actions: &mut Vec<UiAction>,
) {
    let mut export_view = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
        ui.add(
            egui::TextEdit::singleline(&mut state.filter_text)
                .hint_text("Buscar en las marcas…")
                .desired_width(165.0),
        )
        .on_hover_text(
            "Busca por asunto, tipo, etiqueta, autor, capa, comentario, espacio o lámina",
        );
        egui::ComboBox::from_id_salt("ml_status_filter")
            .selected_text(
                state
                    .status_filter
                    .map(|s| s.label())
                    .unwrap_or("Todos los estados"),
            )
            .width(125.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut state.status_filter, None, "Todos los estados");
                for &st in MarkupStatus::ALL {
                    ui.selectable_value(&mut state.status_filter, Some(st), st.label());
                }
            });
        ui.checkbox(&mut state.current_page_only, "Solo esta lámina");
        if (!state.filter_text.is_empty()
            || state.status_filter.is_some()
            || state.current_page_only)
            && ui.button("Quitar filtros").clicked()
        {
            state.filter_text.clear();
            state.status_filter = None;
            state.current_page_only = false;
        }

        ui.separator();
        if ui
            .small_button("Leyenda")
            .on_hover_text("Insertar tabla de leyenda de marcas en la página actual")
            .clicked()
            && let Some(p) = tab.active_page()
        {
            actions.push(UiAction::InsertLegendOnCurrentPage(
                crate::geometry::math::Point2::new(p.width_pt * 0.08, p.height_pt * 0.12),
            ));
        }
        if ui
            .small_button("⚙ Columnas")
            .on_hover_text("Gestionar columnas personalizadas y fórmulas de cubicación")
            .clicked()
        {
            actions.push(UiAction::OpenDialog(DialogRequest::ManageCustomColumns));
        }
    });

    ui.separator();

    let key = ListKey {
        document: tab.id,
        edit_revision: tab.edit_revision,
        render_revision: tab.render_revision,
        page_filter: state.current_page_only.then(|| tab.active_page_index()),
        status: state.status_filter,
        query: state.filter_text.trim().to_lowercase(),
        sort: state.sort_col,
        ascending: state.sort_asc,
    };
    if state
        .table
        .as_ref()
        .is_none_or(|(previous, _)| *previous != key)
    {
        let table = match &state.table {
            Some((old, previous)) if key.refines(old) => previous.narrow(&key.query),
            _ => state.row_cache.project(tab, &key),
        };
        state.table = Some((key, table));
    }
    let (_, table) = state.table.as_ref().expect("prepared markups table");
    let MarkupsTable {
        rows,
        visible_cols,
        custom_sums,
        sum_len_m,
        sum_perim_m,
        sum_area_m2,
        sum_vol_m3,
        sum_count,
        sum_cost,
    } = table;

    ui.horizontal(|ui| {
        ui.strong(format!("{} de {} marcas", rows.len(), tab.markups.len()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            export_view = ui.add_enabled(!rows.is_empty(), egui::Button::new("Exportar vista CSV"))
                .on_hover_text("Guarda las filas filtradas en el orden actual. Para exportar todo, usa Archivo.")
                .clicked();
        });
    });
    if export_view {
        actions.push(UiAction::ExportListCsv {
            document: tab.id,
            rows: rows.iter().map(|row| row.id).collect(),
        });
    }

    if rows.is_empty() {
        let message = if tab.markups.is_empty() {
            "El documento todavía no tiene marcas."
        } else {
            "Sin coincidencias. Prueba otra búsqueda o elige «Quitar filtros»."
        };
        ui.label(RichText::new(message).color(theme.text_muted));
        return;
    }

    let mut status_update: Option<(Uuid, MarkupStatus)> = None;
    let selected_ids = &tab.selected_ids;
    let scroll_h = (ui.available_height() - 56.0).max(40.0);

    egui::ScrollArea::horizontal()
        .id_salt("markups_list_hscroll")
        .show(ui, |ui| {
            // Header row
            ui.horizontal(|ui| {
                for (col, title, w) in [
                    (SortColumn::Type, "Tipo", 94.0),
                    (SortColumn::Subject, "Asunto", 125.0),
                    (SortColumn::Page, "Lámina", 76.0),
                    (SortColumn::Space, "Espacio", 112.0),
                    (SortColumn::Author, "Autor", 90.0),
                    (SortColumn::Status, "Estado", 98.0),
                    (SortColumn::Measurement, "Medición", 108.0),
                    (SortColumn::Total, "Total ($)", 82.0),
                ] {
                    let arrow = if state.sort_col == col {
                        if state.sort_asc { " ▲" } else { " ▼" }
                    } else {
                        ""
                    };
                    if ui
                        .add_sized(
                            [w, 20.0],
                            egui::Button::new(
                                RichText::new(format!("{title}{arrow}")).strong().size(11.5),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        if state.sort_col == col {
                            state.sort_asc = !state.sort_asc;
                        } else {
                            state.sort_col = col;
                            state.sort_asc = true;
                        }
                    }
                }
                for col in visible_cols {
                    ui.add_sized(
                        [98.0, 20.0],
                        egui::Label::new(
                            RichText::new(&col.name)
                                .strong()
                                .size(11.5)
                                .color(theme.accent_amber),
                        )
                        .truncate(),
                    );
                }
                ui.label(RichText::new("Capa / Comentario").strong().size(11.5));
            });
            ui.separator();

            egui::ScrollArea::vertical()
                .id_salt("markups_list_rows")
                .max_height(scroll_h)
                .show_rows(
                    ui,
                    ui.spacing().interact_size.y.max(20.0),
                    rows.len(),
                    |ui, range| {
                        for row in &rows[range] {
                            let is_sel = selected_ids.contains(&row.id);
                            let meas_txt = row.primary_display.as_deref().unwrap_or("—");

                            ui.horizontal(|ui| {
                                if ui
                                    .add_sized(
                                        [94.0, 20.0],
                                        egui::Button::new(RichText::new(row.kind).size(11.5))
                                            .selected(is_sel)
                                            .frame(is_sel),
                                    )
                                    .clicked()
                                {
                                    actions.push(UiAction::JumpToMarkup(row.id));
                                }

                                let subj_disp = if row.label.is_empty() {
                                    row.subject.clone()
                                } else {
                                    format!("{} ({})", row.subject, row.label)
                                };
                                if ui
                                    .add_sized(
                                        [125.0, 20.0],
                                        egui::Label::new(RichText::new(&subj_disp).size(11.5))
                                            .truncate()
                                            .sense(egui::Sense::click()),
                                    )
                                    .on_hover_text(&subj_disp)
                                    .clicked()
                                {
                                    actions.push(UiAction::JumpToMarkup(row.id));
                                }

                                ui.add_sized(
                                    [76.0, 20.0],
                                    egui::Label::new(RichText::new(&row.page_label).size(11.0))
                                        .truncate(),
                                )
                                .on_hover_text(&row.page_label);
                                ui.add_sized(
                                    [112.0, 20.0],
                                    egui::Label::new(
                                        RichText::new(if row.space.is_empty() {
                                            "—"
                                        } else {
                                            &row.space
                                        })
                                        .size(11.0)
                                        .color(
                                            if row.space.is_empty() {
                                                theme.text_muted
                                            } else {
                                                theme.accent_amber
                                            },
                                        ),
                                    )
                                    .truncate(),
                                );
                                ui.add_sized(
                                    [90.0, 20.0],
                                    egui::Label::new(RichText::new(&row.author).size(11.5))
                                        .truncate(),
                                );

                                ui.add_enabled_ui(!row.locked, |ui| {
                                    let mut st_cur = row.status;
                                    let color = match st_cur {
                                        MarkupStatus::None | MarkupStatus::Cancelled => {
                                            theme.text_secondary
                                        }
                                        MarkupStatus::Pending => theme.accent_amber,
                                        MarkupStatus::Accepted => theme.accent_green,
                                        MarkupStatus::Completed => theme.accent_cyan,
                                        MarkupStatus::Rejected => theme.accent_red,
                                    };
                                    egui::ComboBox::from_id_salt(("ml_st", row.id))
                                        .selected_text(
                                            RichText::new(st_cur.label()).size(11.0).color(color),
                                        )
                                        .width(94.0)
                                        .show_ui(ui, |ui| {
                                            for &opt in MarkupStatus::ALL {
                                                if ui
                                                    .selectable_value(&mut st_cur, opt, opt.label())
                                                    .changed()
                                                {
                                                    status_update = Some((row.id, st_cur));
                                                }
                                            }
                                        });
                                });

                                ui.add_sized(
                                    [108.0, 20.0],
                                    egui::Label::new(
                                        RichText::new(meas_txt)
                                            .size(11.5)
                                            .strong()
                                            .color(theme.accent_cyan),
                                    ),
                                );

                                let cost_txt = row
                                    .total_cost
                                    .map(|c| format!("$ {:.0}", c))
                                    .unwrap_or_else(|| "—".to_string());
                                ui.add_sized(
                                    [82.0, 20.0],
                                    egui::Label::new(RichText::new(cost_txt).size(11.5).color(
                                        if row.total_cost.is_some() {
                                            theme.accent_green
                                        } else {
                                            theme.text_muted
                                        },
                                    )),
                                );

                                for cell in &row.custom_cells {
                                    let val = if cell.display.is_empty() {
                                        "—"
                                    } else {
                                        &cell.display
                                    };
                                    ui.add_sized(
                                        [98.0, 20.0],
                                        egui::Label::new(RichText::new(val).size(11.0)).truncate(),
                                    );
                                }

                                let text_preview =
                                    format!("[{}] {}", row.layer, row.comment.replace('\n', " "));
                                if ui
                                    .add(
                                        egui::Label::new(
                                            RichText::new(text_preview)
                                                .size(11.5)
                                                .color(theme.text_secondary),
                                        )
                                        .truncate()
                                        .sense(egui::Sense::click()),
                                    )
                                    .clicked()
                                {
                                    actions.push(UiAction::JumpToMarkup(row.id));
                                }
                            });
                        }
                    },
                );
        });

    if let Some((id, new_status)) = status_update
        && let Some(index) = tab.markups.iter().position(|m| m.id == id)
        && tab.markups[index].status != new_status
        && !tab.is_markup_locked(&tab.markups[index])
    {
        tab.push_undo();
        tab.markups[index].status = new_status;
        tab.markups[index].modified_at = chrono::Utc::now();
    }

    // Sticky Totals Footer
    ui.separator();
    if let Some(page) = tab.active_page() {
        let s = &page.scale;
        ui.horizontal_wrapped(|ui| {
            let cost_footer = if *sum_cost != 0.0 {
                format!("   ·   Total: $ {:.0}", sum_cost)
            } else {
                String::new()
            };
            let mut custom_footer = String::new();
            for (ci, col) in visible_cols.iter().enumerate() {
                let (sum, cnt) = custom_sums[ci];
                if col.include_in_totals() && cnt > 0 {
                    custom_footer.push_str(&format!(
                        "   ·   {}: {}",
                        col.name,
                        col.format_numeric(sum)
                    ));
                }
            }
            ui.label(
                RichText::new(format!(
                    "Longitud: {}   ·   Perímetro: {}   ·   Área: {}   ·   Volumen: {}   ·   Conteo: {} und{}{}",
                    format_length(*sum_len_m, s.display_unit, s.precision),
                    format_length(*sum_perim_m, s.display_unit, s.precision),
                    format_area(*sum_area_m2, s.area_unit, s.precision),
                    format_volume(*sum_vol_m3, s.volume_unit, s.precision),
                    sum_count,
                    cost_footer,
                    custom_footer
                ))
                .strong()
                .size(11.5)
                .color(theme.accent_cyan),
            );
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::custom_columns::CustomColumnKind;
    use crate::model::markup::MarkupKind;
    use crate::model::scale::PageScale;
    use crate::model::settings::ThemeMode;
    use crate::pdf::io::open_demo_chile_document;
    use std::sync::Arc;

    #[test]
    fn list_refreshes_after_edits_undo_and_filters() {
        let ctx = egui::Context::default();
        let theme = RedBimTheme::from_mode(ThemeMode::Dark);
        let mut tab = open_demo_chile_document().unwrap();
        let mut state = MarkupsListState::default();
        let draw = |tab: &mut DocumentTab, state: &mut MarkupsListState| {
            let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                draw_markups_list_panel(ui, tab, state, &theme, &mut vec![]);
            });
        };

        draw(&mut tab, &mut state);
        let rows = state.table.as_ref().unwrap().1.rows.len();
        assert!(rows > 1);
        tab.push_undo();
        tab.markups[0].subject = "Revisión de cimentaciones".into();
        state.filter_text = "cimentaciones".into();
        draw(&mut tab, &mut state);
        assert_eq!(state.table.as_ref().unwrap().1.rows.len(), 1);
        state.filter_text.push('x');
        draw(&mut tab, &mut state);
        assert!(state.table.as_ref().unwrap().1.rows.is_empty());
        state.filter_text.pop();
        draw(&mut tab, &mut state);
        assert_eq!(state.table.as_ref().unwrap().1.rows.len(), 1);
        assert!(tab.undo());
        draw(&mut tab, &mut state);
        assert!(state.table.as_ref().unwrap().1.rows.is_empty());
        assert!(tab.redo());
        draw(&mut tab, &mut state);
        assert_eq!(state.table.as_ref().unwrap().1.rows.len(), 1);
        state.status_filter = MarkupStatus::ALL
            .iter()
            .copied()
            .find(|&status| status != tab.markups[0].status);
        draw(&mut tab, &mut state);
        assert!(state.table.as_ref().unwrap().1.rows.is_empty());
        state.status_filter = None;
        state.filter_text.clear();
        draw(&mut tab, &mut state);
        assert_eq!(state.table.as_ref().unwrap().1.rows.len(), rows);
        state.forget_document(Uuid::new_v4());
        assert!(state.table.is_some());
        let row = Arc::downgrade(&state.table.as_ref().unwrap().1.rows[0]);
        state.forget_document(tab.id);
        assert!(state.table.is_none());
        assert!(row.upgrade().is_none());
    }

    #[test]
    fn reuses_unchanged_rows_and_updates_measurements_and_formulas() {
        let mut tab = open_demo_chile_document().unwrap();
        let index = tab
            .markups
            .iter()
            .position(|markup| matches!(markup.kind, MarkupKind::MeasureLength { .. }))
            .unwrap();
        let id = tab.markups[index].id;
        let page = tab.markups[index].page_index;
        tab.markups[index].unit_cost = Some(1200.0);
        let mut key = ListKey {
            document: tab.id,
            edit_revision: 0,
            render_revision: 0,
            page_filter: None,
            status: None,
            query: String::new(),
            sort: SortColumn::Page,
            ascending: true,
        };
        let mut cache = MarkupRows::default();
        let before = cache.project(&tab, &key);
        let formula = before
            .visible_cols
            .iter()
            .position(|col| matches!(col.kind, CustomColumnKind::Formula { .. }))
            .unwrap();
        let measure_row = before.rows.iter().position(|row| row.id == id).unwrap();

        tab.push_undo();
        let MarkupKind::MeasureLength { end, .. } = &mut tab.markups[index].kind else {
            unreachable!();
        };
        end.x += 120.0;
        let moved = cache.project(&tab, &key);
        assert_eq!(before.rows.len(), moved.rows.len());
        for (old, new) in before.rows.iter().zip(&moved.rows) {
            assert_eq!(old.id, new.id);
            assert_eq!(Arc::ptr_eq(old, new), old.id != id);
        }
        assert!(moved.sum_len_m > before.sum_len_m);
        assert!(moved.sum_cost > before.sum_cost);
        assert!(moved.custom_sums[formula].0 > before.custom_sums[formula].0);
        assert_ne!(
            before.rows[measure_row].primary_display,
            moved.rows[measure_row].primary_display
        );

        assert!(tab.undo());
        let undone = cache.project(&tab, &key);
        assert_eq!(undone.sum_len_m, before.sum_len_m);
        assert_eq!(undone.sum_cost, before.sum_cost);
        assert_eq!(undone.custom_sums, before.custom_sums);
        assert!(tab.redo());
        let redone = cache.project(&tab, &key);
        assert_eq!(redone.sum_len_m, moved.sum_len_m);
        assert_eq!(redone.sum_cost, moved.sum_cost);
        assert_eq!(redone.custom_sums, moved.custom_sums);

        key.page_filter = Some(page);
        let filtered = cache.project(&tab, &key);
        let fresh = MarkupRows::default().project(&tab, &key);
        assert_eq!(filtered.sum_len_m, fresh.sum_len_m);
        assert_eq!(filtered.custom_sums, fresh.custom_sums);
        assert_eq!(
            filtered.rows.iter().map(|row| row.id).collect::<Vec<_>>(),
            fresh.rows.iter().map(|row| row.id).collect::<Vec<_>>()
        );

        tab.pages[page].scale = PageScale::from_metric_ratio(200.0);
        let rescaled = cache.project(&tab, &key);
        assert_ne!(rescaled.sum_len_m, filtered.sum_len_m);

        let formula_id = before.visible_cols[formula].id;
        let column = tab
            .custom_columns
            .iter_mut()
            .find(|col| col.id == formula_id)
            .unwrap();
        let CustomColumnKind::Formula { expression, .. } = &mut column.kind else {
            unreachable!();
        };
        *expression = "2".into();
        let changed_formula = cache.project(&tab, &key);
        assert_eq!(
            changed_formula.custom_sums[formula],
            (
                2.0 * changed_formula.rows.len() as f64,
                changed_formula.rows.len()
            )
        );
    }
}
