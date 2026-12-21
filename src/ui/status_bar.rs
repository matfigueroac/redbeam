use crate::model::document::{DocumentTab, SplitViewMode};
use crate::model::settings::AppSettings;
use crate::model::tool_chest::ActiveTool;
use crate::model::units::format_page_dimensions;
use crate::ui::actions::{DialogRequest, UiAction};
use crate::ui::icons::{IconKind, icon_button};
use crate::ui::theme::RedBimTheme;
use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke};

#[allow(clippy::too_many_arguments)]
pub fn draw_status_bar(
    ui: &mut egui::Ui,
    tab: Option<&DocumentTab>,
    active_tool: ActiveTool,
    focus_mode: bool,
    settings: &mut AppSettings,
    theme: &RedBimTheme,
    actions: &mut Vec<UiAction>,
) {
    let compact = ui.available_width() < 1120.;
    let zoom_buttons = ui.available_width() >= 820.;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;

        if let Some(tab) = tab {
            if ui
                .selectable_label(
                    focus_mode,
                    if focus_mode {
                        "Volver · F11"
                    } else {
                        "Enfoque"
                    },
                )
                .on_hover_text("Ocultar o restaurar las herramientas (F11)")
                .clicked()
            {
                actions.push(UiAction::ToggleFocusMode);
            }
            if !compact {
                let split = tab.split_mode;
                if icon_button(
                    ui,
                    22.0,
                    IconKind::SplitVertical,
                    split == SplitViewMode::Vertical,
                    true,
                    "Dividir vista verticalmente",
                    theme,
                )
                .clicked()
                {
                    actions.push(UiAction::ToggleSplitVertical);
                }
                if icon_button(
                    ui,
                    22.0,
                    IconKind::SplitHorizontal,
                    split == SplitViewMode::Horizontal,
                    true,
                    "Dividir vista horizontalmente",
                    theme,
                )
                .clicked()
                {
                    actions.push(UiAction::ToggleSplitHorizontal);
                }
                if split != SplitViewMode::None {
                    let sync_btn = ui
                        .selectable_label(
                            tab.sync_split_views,
                            RichText::new("🔗 Sinc.").size(11.0),
                        )
                        .on_hover_text("Sincronizar desplazamiento y zoom entre paneles divididos");
                    if sync_btn.clicked() {
                        actions.push(UiAction::ToggleSyncSplitViews);
                    }
                }
            }
            if icon_button(
                ui,
                22.0,
                IconKind::FitPage,
                tab.active_camera().fit_page,
                true,
                "Ajustar página (Ctrl+0)",
                theme,
            )
            .clicked()
            {
                actions.push(UiAction::FitPage);
            }
            if icon_button(
                ui,
                22.0,
                IconKind::FitWidth,
                false,
                true,
                "Ajustar al ancho",
                theme,
            )
            .clicked()
            {
                actions.push(UiAction::FitWidth);
            }

            let zoom = tab.active_camera().zoom;
            let zoom_pct = (zoom * 100.0).round() as i32;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                if zoom_buttons
                    && ui
                        .add_enabled(
                            zoom > 0.05,
                            egui::Button::new("−").min_size(egui::vec2(24., 22.)),
                        )
                        .on_hover_text("Alejar (Ctrl+−)")
                        .clicked()
                {
                    actions.push(UiAction::ZoomStep(0.8));
                }
                if ui
                    .add_sized(
                        [56., 22.],
                        egui::Button::new(RichText::new(format!("{zoom_pct}%")).size(12.).strong()),
                    )
                    .on_hover_text("Volver al 100 % (Ctrl+1)")
                    .clicked()
                {
                    actions.push(UiAction::Zoom100);
                }
                if zoom_buttons
                    && ui
                        .add_enabled(
                            zoom < 16.,
                            egui::Button::new("+").min_size(egui::vec2(24., 22.)),
                        )
                        .on_hover_text("Acercar (Ctrl++)")
                        .clicked()
                {
                    actions.push(UiAction::ZoomStep(1.25));
                }
            });

            ui.separator();

            if !compact {
                if icon_button(
                    ui,
                    22.0,
                    IconKind::Pan,
                    active_tool == ActiveTool::Pan,
                    true,
                    "Desplazar / Mano",
                    theme,
                )
                .clicked()
                {
                    actions.push(UiAction::SetTool(ActiveTool::Pan));
                }
                if icon_button(
                    ui,
                    22.0,
                    IconKind::Select,
                    active_tool == ActiveTool::Select,
                    true,
                    "Seleccionar (V)",
                    theme,
                )
                .clicked()
                {
                    actions.push(UiAction::SetTool(ActiveTool::Select));
                }
                if icon_button(
                    ui,
                    22.0,
                    IconKind::ZoomWindow,
                    active_tool == ActiveTool::ZoomWindow,
                    true,
                    "Zoom de ventana (Z)",
                    theme,
                )
                .clicked()
                {
                    actions.push(UiAction::SetTool(ActiveTool::ZoomWindow));
                }

                ui.separator();
            }
            // Page navigation (direct sheet jump + prev/next)
            let cur_page = tab.active_page_index();
            let total_pages = tab.pages.len();
            if ui
                .add_enabled(
                    cur_page > 0,
                    egui::Button::new(RichText::new("‹").size(17.).strong())
                        .min_size(egui::vec2(24., 22.)),
                )
                .on_hover_text("Página anterior (Re Pág)")
                .clicked()
            {
                actions.push(UiAction::GoToPage(cur_page - 1));
            }
            let page_input_id =
                ui.make_persistent_id(("sb_page_input", tab.id, tab.active_pane_secondary));
            let mut page_buf = if ui.memory(|m| m.has_focus(page_input_id)) {
                ui.data(|data| data.get_temp::<String>(page_input_id))
            } else {
                None
            }
            .unwrap_or_else(|| (cur_page + 1).to_string());
            let mut field = egui::TextEdit::singleline(&mut page_buf)
                .id(page_input_id)
                .desired_width(36.)
                .align(egui::Align2::CENTER_CENTER)
                .show(ui);
            let resp = field
                .response
                .response
                .on_hover_text("Ir a la página indicada con Enter");
            if resp.gained_focus() {
                field
                    .state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::select_all(&field.galley)));
                field.state.store(ui.ctx(), page_input_id);
            }
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                if let Ok(p) = page_buf.trim().parse::<usize>()
                    && (1..=total_pages).contains(&p)
                {
                    actions.push(UiAction::GoToPage(p - 1));
                } else {
                    actions.push(UiAction::ShowToast(format!(
                        "Ingresa una página entre 1 y {total_pages}"
                    )));
                }
            } else if resp.has_focus() {
                ui.data_mut(|d| d.insert_temp(page_input_id, page_buf));
            }
            ui.label(
                RichText::new(format!("/ {total_pages}"))
                    .size(11.5)
                    .color(theme.text_secondary),
            );
            if ui
                .add_enabled(
                    cur_page + 1 < total_pages,
                    egui::Button::new(RichText::new("›").size(17.).strong())
                        .min_size(egui::vec2(24., 22.)),
                )
                .on_hover_text("Página siguiente (Av Pág)")
                .clicked()
            {
                actions.push(UiAction::GoToPage(cur_page + 1));
            }
            if let Some(page) = tab.active_page() {
                let lbl_text = page
                    .label
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("Etiqueta...");
                let lbl_color = if page.label.as_deref().is_some_and(|s| !s.trim().is_empty()) {
                    theme.text_primary
                } else {
                    theme.text_muted
                };
                if ui
                    .add_sized(
                        [
                            (ui.available_width() - if compact { 335. } else { 425. })
                                .clamp(40., 220.),
                            22.,
                        ],
                        egui::Button::new(RichText::new(lbl_text).size(12.0).color(lbl_color))
                            .truncate()
                            .fill(theme.control_bg)
                            .corner_radius(CornerRadius::same(4)),
                    )
                    .on_hover_text(
                        "Etiqueta de lámina (clic para editar, ej: ARQ-01 · Planta Cubierta)",
                    )
                    .clicked()
                {
                    actions.push(UiAction::OpenDialog(DialogRequest::EditPageLabel {
                        page_index: cur_page,
                    }));
                }
            }

            // Right-aligned Chilean scale, sheet dimensions in mm, snaps & reuse
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(page) = tab.active_page() {
                    let dim_str = format_page_dimensions(
                        page.width_pt,
                        page.height_pt,
                        settings.sheet_display_unit,
                    );
                    if ui
                        .button(
                            RichText::new(dim_str)
                                .size(11.5)
                                .color(theme.text_secondary),
                        )
                        .on_hover_text("Tamaño de lámina (clic para alternar mm / cm / in)")
                        .clicked()
                    {
                        settings.sheet_display_unit = settings.sheet_display_unit.next();
                        settings.save();
                    }

                    ui.separator();

                    let scale_set = page.scale.is_set;
                    let scale_text = page.scale.label();
                    let pill_bg = if scale_set {
                        Color32::from_rgba_unmultiplied(34, 197, 94, 34)
                    } else {
                        Color32::from_rgba_unmultiplied(245, 158, 11, 36)
                    };
                    let pill_fg = if scale_set {
                        theme.accent_green
                    } else {
                        theme.accent_amber
                    };
                    let scale_caption = if compact {
                        if scale_set {
                            scale_text
                        } else {
                            "Calibrar".to_string()
                        }
                    } else if scale_set {
                        format!("Escala: {scale_text}")
                    } else {
                        "⚠ Sin escala · Calibrar".to_string()
                    };
                    let resp = egui::Frame::new()
                        .fill(pill_bg)
                        .stroke(Stroke::new(1.0, pill_fg))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(egui::Margin::symmetric(8, 2))
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(scale_caption)
                                        .size(11.5)
                                        .strong()
                                        .color(pill_fg),
                                )
                                .sense(egui::Sense::click()),
                            )
                        })
                        .inner;
                    if resp
                        .on_hover_text(
                            "Clic para configurar o calibrar escala (métrico Chile / imperial)",
                        )
                        .clicked()
                    {
                        actions.push(UiAction::OpenDialog(DialogRequest::SetScale));
                    }
                }

                ui.separator();

                if compact {
                    let mut changed = false;
                    ui.menu_button("Más", |ui| {
                        if ui.button("Dividir verticalmente").clicked() {
                            actions.push(UiAction::ToggleSplitVertical);
                            ui.close();
                        }
                        if ui.button("Dividir horizontalmente").clicked() {
                            actions.push(UiAction::ToggleSplitHorizontal);
                            ui.close();
                        }
                        if tab.split_mode != SplitViewMode::None
                            && ui
                                .selectable_label(tab.sync_split_views, "Sincronizar vistas")
                                .clicked()
                        {
                            actions.push(UiAction::ToggleSyncSplitViews);
                            ui.close();
                        }
                        ui.separator();
                        for (name, tool) in [
                            ("Mano", ActiveTool::Pan),
                            ("Seleccionar", ActiveTool::Select),
                            ("Zoom de ventana", ActiveTool::ZoomWindow),
                        ] {
                            if ui.selectable_label(active_tool == tool, name).clicked() {
                                actions.push(UiAction::SetTool(tool));
                                ui.close();
                            }
                        }
                        ui.separator();
                        for (name, enabled) in [
                            ("Reutilizar herramienta", &mut settings.reuse_tool),
                            ("Atenuar plano", &mut settings.dimmer_enabled),
                            ("Ajustar a grilla", &mut settings.snap.snap_to_grid),
                            ("Ajustar a marcas", &mut settings.snap.snap_to_markup),
                            ("Ajustar al PDF", &mut settings.snap.snap_to_content),
                        ] {
                            changed |= ui.checkbox(enabled, name).changed();
                        }
                    });
                    if changed {
                        settings.save();
                    }
                    return;
                }
                if icon_button(
                    ui,
                    22.0,
                    IconKind::Reuse,
                    settings.reuse_tool,
                    true,
                    "Reutilizar herramienta tras dibujar",
                    theme,
                )
                .clicked()
                {
                    settings.reuse_tool = !settings.reuse_tool;
                    settings.save();
                }

                if icon_button(
                    ui,
                    22.0,
                    IconKind::Dimmer,
                    settings.dimmer_enabled,
                    true,
                    "Atenuar plano de fondo (Dimmer)",
                    theme,
                )
                .clicked()
                {
                    settings.dimmer_enabled = !settings.dimmer_enabled;
                    settings.save();
                }

                if icon_button(
                    ui,
                    22.0,
                    IconKind::SnapGrid,
                    settings.snap.snap_to_grid,
                    true,
                    "Snap a grilla",
                    theme,
                )
                .clicked()
                {
                    settings.snap.snap_to_grid = !settings.snap.snap_to_grid;
                    settings.save();
                }

                if icon_button(
                    ui,
                    22.0,
                    IconKind::SnapMarkup,
                    settings.snap.snap_to_markup,
                    true,
                    "Snap a marcas existentes",
                    theme,
                )
                .clicked()
                {
                    settings.snap.snap_to_markup = !settings.snap.snap_to_markup;
                    settings.save();
                }

                if icon_button(
                    ui,
                    22.0,
                    IconKind::SnapContent,
                    settings.snap.snap_to_content,
                    true,
                    "Snap al contenido vectorial del PDF",
                    theme,
                )
                .clicked()
                {
                    settings.snap.snap_to_content = !settings.snap.snap_to_content;
                    settings.save();
                }
            });
        } else {
            ui.label(
                RichText::new("Ctrl+O   Abrir PDF      ·      Ctrl+K   Paleta de comandos")
                    .size(11.5)
                    .color(theme.text_muted),
            );
        }
    });
}
