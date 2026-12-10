use crate::app::RedBimApp;
use crate::ui::actions::UiAction;
use eframe::egui::{self, RichText, Stroke, vec2};

impl RedBimApp {
    pub(crate) fn draw_welcome_screen(&mut self, ui: &mut egui::Ui, actions: &mut Vec<UiAction>) {
        let theme = &self.theme;
        let area = ui.available_rect_before_wrap();
        let width = (area.width() - 48.).clamp(1., 880.);
        let wide = width >= 700.;
        let column =
            egui::Align2::CENTER_TOP.align_size_within_rect(vec2(width, area.height()), area);
        let recent = self.screenshot_out.is_none() && !self.settings.recent_files.is_empty();
        ui.scope_builder(egui::UiBuilder::new().max_rect(column), |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add_space(
                    ((area.height() - if recent { 560. } else { 360. }) * 0.42).clamp(16., 210.),
                );
                ui.horizontal_top(|ui| {
                    let left = if wide { width * 0.43 } else { width };
                    ui.allocate_ui_with_layout(
                        vec2(left, 0.),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(left);
                            ui.add_space(8.);
                            ui.horizontal(|ui| {
                                if let Some(logo) = &self.logo_texture {
                                    ui.image((logo.id(), vec2(43., 43.)));
                                }
                                ui.add_space(4.);
                                ui.label(
                                    RichText::new("RedBeam")
                                        .strong()
                                        .size(34.)
                                        .color(theme.text_primary),
                                );
                            });
                            ui.add_space(7.);
                            ui.label(
                                RichText::new("Revisa, anota y mide planos PDF.")
                                    .size(17.)
                                    .color(theme.text_secondary),
                            );
                            ui.add_space(19.);
                            for (label, action, primary) in [
                                (
                                    "Abrir archivos PDF     Ctrl+O",
                                    UiAction::OpenPdfDialog,
                                    true,
                                ),
                                (
                                    "Nuevo plano A1 en blanco",
                                    UiAction::NewBlankDocument,
                                    false,
                                ),
                                ("Abrir plano de ejemplo", UiAction::OpenDemoChile, false),
                            ] {
                                let text =
                                    RichText::new(label).strong().size(14.).color(if primary {
                                        theme.text_on_accent
                                    } else {
                                        theme.text_primary
                                    });
                                let button = egui::Button::new(text)
                                    .fill(if primary {
                                        theme.accent_red
                                    } else {
                                        theme.control_bg
                                    })
                                    .corner_radius(7.)
                                    .min_size(vec2(left, 41.));
                                if ui.add(button).clicked() {
                                    actions.push(action);
                                }
                                ui.add_space(3.);
                            }
                            ui.add_space(4.);
                            ui.label(
                                RichText::new("También puedes arrastrar varios PDF a la ventana.")
                                    .size(12.5)
                                    .color(theme.text_muted),
                            );
                        },
                    );
                    if wide {
                        ui.add_space(36.);
                        let texture = self.demo_preview.get_or_insert_with(|| {
                            let img = image::load_from_memory(include_bytes!(
                                "../../assets/plano-inicio.jpg"
                            ))
                            .expect("bundled demo preview")
                            .into_rgba8();
                            let image = egui::ColorImage::from_rgba_unmultiplied(
                                [img.width() as usize, img.height() as usize],
                                img.as_raw(),
                            );
                            ui.ctx().load_texture(
                                "demo-preview",
                                image,
                                egui::TextureOptions::LINEAR,
                            )
                        });
                        egui::Frame::new()
                            .fill(theme.panel_bg)
                            .stroke(Stroke::new(1., theme.border))
                            .corner_radius(10.)
                            .inner_margin(egui::Margin::same(13))
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                    let w = ui.available_width();
                                    let response = ui.add(
                                        egui::Image::new((texture.id(), vec2(w, w * 580. / 820.)))
                                            .corner_radius(4.)
                                            .sense(egui::Sense::click()),
                                    );
                                    response.widget_info(|| {
                                        egui::WidgetInfo::labeled(
                                            egui::Role::Button,
                                            true,
                                            "Abrir plano de ejemplo",
                                        )
                                    });
                                    if response
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        actions.push(UiAction::OpenDemoChile);
                                    }
                                    ui.add_space(4.);
                                    ui.horizontal(|ui| {
                                        ui.strong("Cubierta fotovoltaica");
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new("3 láminas   ·   1:100")
                                                        .color(theme.text_secondary),
                                                );
                                            },
                                        );
                                    });
                                });
                            });
                    }
                });
                if recent {
                    ui.add_space(18.);
                    ui.separator();
                    ui.add_space(5.);
                    ui.label(RichText::new("Recientes").strong().size(15.));
                    for path in self.settings.recent_files.iter().take(5) {
                        let name = path
                            .file_name()
                            .and_then(|f| f.to_str())
                            .unwrap_or("Archivo.pdf");
                        if ui
                            .add(
                                egui::Button::new(name)
                                    .truncate()
                                    .min_size(vec2(width, 27.)),
                            )
                            .on_hover_text(path.display().to_string())
                            .clicked()
                        {
                            actions.push(UiAction::OpenPdfPath(path.clone()));
                        }
                    }
                }
                ui.add_space(12.);
            });
        });
    }
}
