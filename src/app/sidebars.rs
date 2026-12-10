use super::*;

impl RedBimApp {
    pub(super) fn draw_sidebars(&mut self, ui: &mut egui::Ui, actions: &mut Vec<UiAction>) {
        egui::Panel::left("redbim_left_rail")
            .resizable(false)
            .exact_size(SIDEBAR_RAIL_WIDTH)
            .frame(
                egui::Frame::new()
                    .fill(self.theme.window_bg)
                    .inner_margin(egui::Margin::symmetric(4, 6))
                    .stroke(Stroke::new(1.0, self.theme.border)),
            )
            .show(ui, |ui| {
                draw_left_rail(
                    ui,
                    &mut self.left_tab,
                    &mut self.panels.left_open,
                    &self.theme,
                );
            });

        let open_sidebar_count = u8::from(self.panels.left_open) + u8::from(self.panels.right_open);
        let sidebar_budget = ui.available_width()
            - SIDEBAR_RAIL_WIDTH
            - CANVAS_MIN_WIDTH
            - SIDEBAR_GRIP_WIDTH * f32::from(open_sidebar_count);
        let right_reserve = if self.panels.right_open {
            RIGHT_PANEL_MIN_WIDTH
        } else {
            0.0
        };
        let left_limit = (sidebar_budget - right_reserve).clamp(LEFT_PANEL_MIN_WIDTH, 380.0);
        let left_width = self
            .left_panel_width
            .clamp(LEFT_PANEL_MIN_WIDTH, left_limit);

        // Left Panel
        if self.panels.left_open {
            let panel = egui::Panel::left("redbim_left_panel")
                .resizable(false)
                .exact_size(left_width)
                .show_separator_line(false)
                .frame(
                    egui::Frame::new()
                        .fill(self.theme.panel_bg)
                        .inner_margin(egui::Margin::same(8))
                        .stroke(Stroke::new(1.0, self.theme.border)),
                )
                .show(ui, |ui| {
                    let tab_mut = self.tabs.get_mut(self.active_tab);
                    draw_left_panel(
                        ui,
                        self.left_tab,
                        tab_mut,
                        &mut self.tool_chest,
                        &mut self.chest_search,
                        self.active_chest_item,
                        &mut self.new_layer_name,
                        &self.thumb_textures,
                        &mut self.settings,
                        &self.theme,
                        actions,
                    );
                });
            draw_sidebar_grip(
                ui,
                Sidebar::Left,
                panel.response.rect,
                &mut self.left_panel_width,
                egui::Rangef::new(LEFT_PANEL_MIN_WIDTH, left_limit),
                &self.theme,
            );
        }

        // Right Activity Rail (always visible — 1-click open/close for Right Panel)
        egui::Panel::right("redbim_right_rail")
            .resizable(false)
            .exact_size(SIDEBAR_RAIL_WIDTH)
            .frame(
                egui::Frame::new()
                    .fill(self.theme.window_bg)
                    .inner_margin(egui::Margin::symmetric(4, 6))
                    .stroke(Stroke::new(1.0, self.theme.border)),
            )
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for (kind, icon, tip) in [
                        (
                            RightPanelTab::Properties,
                            IconKind::Properties,
                            "Propiedades de marca y cotas (clic de nuevo para ocultar)",
                        ),
                        (
                            RightPanelTab::Measurements,
                            IconKind::Measurements,
                            "Escala y Mediciones (clic de nuevo para ocultar)",
                        ),
                        (
                            RightPanelTab::Search,
                            IconKind::Search,
                            "Buscar en documento y marcas (Ctrl+F)",
                        ),
                        (RightPanelTab::Notes, IconKind::Note, "Notas y textos"),
                    ] {
                        let is_active = self.panels.right_open && self.right_tab == kind;
                        if icon_button(ui, 28.0, icon, is_active, true, tip, &self.theme).clicked()
                        {
                            if is_active {
                                self.panels.right_open = false;
                            } else {
                                self.right_tab = kind;
                                self.panels.right_open = true;
                                self.search.focus = kind == RightPanelTab::Search;
                            }
                        }
                    }

                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                        let arrow = if self.panels.right_open { "»" } else { "«" };
                        let tip = if self.panels.right_open {
                            "Cerrar panel derecho (F10)"
                        } else {
                            "Abrir panel derecho (F10)"
                        };
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(arrow)
                                        .size(14.0)
                                        .color(self.theme.text_secondary),
                                )
                                .frame(false)
                                .min_size(egui::vec2(28.0, 26.0)),
                            )
                            .on_hover_text(tip)
                            .clicked()
                        {
                            self.panels.right_open = !self.panels.right_open;
                        }
                    });
                });
            });

        // Right Panel (Properties, Measurements & Scale, Search)
        if self.panels.right_open {
            let right_limit = (ui.available_width() - SIDEBAR_GRIP_WIDTH - CANVAS_MIN_WIDTH)
                .clamp(RIGHT_PANEL_MIN_WIDTH, 450.0);
            let right_width = self
                .right_panel_width
                .clamp(RIGHT_PANEL_MIN_WIDTH, right_limit);
            let theme = &self.theme;
            let panel_rect = draw_right_sidebar(ui, right_width, theme, |ui| {
                let header_title = match self.right_tab {
                    RightPanelTab::Properties => "Propiedades",
                    RightPanelTab::Measurements => "Escala y Mediciones",
                    RightPanelTab::Search => "Buscar",
                    RightPanelTab::Notes => "Notas y textos",
                };
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(header_title)
                            .strong()
                            .size(12.5)
                            .color(self.theme.text_primary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("»")
                                        .size(13.0)
                                        .color(self.theme.text_secondary),
                                )
                                .frame(false)
                                .min_size(egui::vec2(22.0, 22.0)),
                            )
                            .on_hover_text("Ocultar panel derecho (F10)")
                            .clicked()
                        {
                            self.panels.right_open = false;
                        }
                    });
                });
                ui.separator();

                match self.right_tab {
                    RightPanelTab::Properties => {
                        let tab_mut = self.tabs.get_mut(self.active_tab);
                        draw_properties_panel(
                            ui,
                            tab_mut,
                            &self.settings.author_name,
                            &mut self.reply_draft,
                            &self.image_textures,
                            &self.theme,
                            actions,
                        );
                    }
                    RightPanelTab::Measurements => {
                        let tab_mut = self.tabs.get_mut(self.active_tab);
                        draw_measurements_panel(
                            ui,
                            tab_mut,
                            self.active_tool,
                            &mut self.apply_scale_all_pages,
                            &self.theme,
                            actions,
                        );
                    }
                    RightPanelTab::Search => {
                        let tab_ref = self.tabs.get(self.active_tab);
                        draw_search_panel(ui, tab_ref, &mut self.search, &self.theme, actions);
                    }
                    RightPanelTab::Notes => {
                        draw_notes_panel(ui, self.tabs.get(self.active_tab), theme, actions);
                    }
                }
            });
            draw_sidebar_grip(
                ui,
                Sidebar::Right,
                panel_rect,
                &mut self.right_panel_width,
                egui::Rangef::new(RIGHT_PANEL_MIN_WIDTH, right_limit),
                &self.theme,
            );
        }
    }
}
