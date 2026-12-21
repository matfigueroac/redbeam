mod actions;
mod images;
mod jobs;
mod ocr;
mod recovery;
mod render;
mod sidebars;
use crate::geometry::math::Point2;
#[cfg(test)]
use crate::geometry::math::Rect2;
use crate::geometry::snap::{SnapIndex, snap_markup_points_to_index};
use crate::model::document::{DocumentTab, SplitViewMode};
use crate::model::markup::{Markup, MarkupAttachment, MarkupKind, MarkupStyle, MeasurementOptions};
use crate::model::settings::{AppSettings, ThemeMode};
use crate::model::tool_chest::{ActiveTool, ToolChest, ToolSet};
use crate::model::units::PT_PER_MM;
use crate::pdf::color_process::apply_color_process_in_tab_with_cancel;
use crate::pdf::demo_blueprint::create_blank_pdf_bytes;
use crate::pdf::export::{
    export_markups_csv_file, export_markups_json_file, import_markups_json_file,
};
use crate::pdf::flatten::{
    flatten_in_place_in_tab, flatten_pdf_file, flatten_pdf_to_bytes, unflatten_pdf_in_tab,
};
use crate::pdf::headers_footers::{apply_headers_footers_in_tab, remove_headers_footers_in_tab};
use crate::pdf::io::{
    RotatedPdfPage, apply_deleted_page, apply_rotated_page, apply_text_page_scales,
    combine_pdf_files, delete_pdf_page, extract_pages_to_pdf, insert_blank_page_in_doc,
    open_demo_chile_document, open_pdf_file, open_pdf_from_bytes, replace_page_content_in_doc,
    rotate_pdf_page, save_pdf_file, strip_annots_for_render,
};
use crate::pdf::optimize::reduce_pdf_file_size_in_tab_with_cancel;
use crate::pdf::redact::apply_redactions_in_tab_with_cancel;
use crate::pdf::renderer::{
    PdfRenderWorker, RenderCommand, RenderResult, default_interpreter_settings, render_tile_rgba,
};
use crate::ui::actions::UiAction;
use crate::ui::canvas::{
    CachedTile, CanvasResources, CanvasState, InlineTextEdit, PendingTile, TileRequest,
    draw_document_workspace, fit_callout_text,
};
use crate::ui::dialogs::{ActiveModal, draw_active_modal};
use crate::ui::document_tabs::draw_document_tabs;
use crate::ui::icons::{IconKind, icon_button};
use crate::ui::left_panels::{LeftPanelTab, draw_left_panel, draw_left_rail};
use crate::ui::markups_list::{MarkupsListState, draw_markups_list_panel};
use crate::ui::measurements_panel::draw_measurements_panel;
use crate::ui::menu_bar::{PanelVisibility, draw_menu_bar};
use crate::ui::notes_panel::draw_notes_panel;
use crate::ui::properties_panel::draw_properties_panel;
use crate::ui::search_panel::{SearchPanel, draw_search_panel};
use crate::ui::status_bar::draw_status_bar;
use crate::ui::theme::RedBimTheme;
use crate::ui::toolbars::{apply_tool_item_to_selection, draw_main_toolbar};
use crate::updates::UpdateCheck;
use eframe::egui::{
    self, Color32, ColorImage, CornerRadius, RichText, Stroke, TextureHandle, TextureOptions,
};
use jobs::PdfJob;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use uuid::Uuid;

const SIDEBAR_RAIL_WIDTH: f32 = 38.0;
const SIDEBAR_GRIP_WIDTH: f32 = 8.0;
const LEFT_PANEL_MIN_WIDTH: f32 = 172.0;
const RIGHT_PANEL_MIN_WIDTH: f32 = 230.0;
const CANVAS_MIN_WIDTH: f32 = 240.0;

#[derive(Clone, Copy)]
enum Sidebar {
    Left,
    Right,
}

fn draw_right_sidebar(
    ui: &mut egui::Ui,
    width: f32,
    theme: &RedBimTheme,
    contents: impl FnOnce(&mut egui::Ui),
) -> egui::Rect {
    egui::Panel::right("redbim_right_panel")
        .resizable(false)
        .exact_size(width)
        .show_separator_line(false)
        .frame(
            egui::Frame::new()
                .fill(theme.panel_bg)
                .inner_margin(egui::Margin::same(8))
                .stroke(Stroke::new(1.0, theme.border)),
        )
        .show(ui, |ui| {
            // Wide contents must not shift the fixed edge of the right panel.
            let bounds = ui.available_rect_before_wrap();
            let mut content = ui.new_child(egui::UiBuilder::new().max_rect(bounds));
            content.shrink_clip_rect(bounds);
            contents(&mut content);
        })
        .response
        .rect
}

fn locate_text_markup(tab: &mut DocumentTab, id: Uuid, viewport: (f64, f64)) -> Option<usize> {
    let markup = tab.markups.iter().find(|markup| markup.id == id)?;
    let page = markup.page_index;
    tab.pages.get(page)?;
    let bounds = crate::geometry::hit_test::markup_bounds(markup);
    let hidden_layer = tab
        .layers
        .iter()
        .position(|layer| layer.name == markup.layer && !layer.visible);
    if let Some(index) = hidden_layer {
        tab.push_undo();
        tab.layers[index].visible = true;
    }

    let camera = tab.active_camera();
    if camera.fit_page {
        tab.active_camera_mut().page_index = page;
    } else {
        let zoom = camera.zoom.max(0.05);
        let visible = crate::geometry::math::Rect2::from_xywh(
            camera.pan.x,
            camera.pan.y,
            viewport.0 / zoom,
            viewport.1 / zoom,
        );
        if camera.page_index != page || !visible.contains(bounds.center()) {
            tab.jump_to_rect(page, bounds, viewport);
        }
    }
    tab.select_only(id);
    Some(page)
}

fn draw_sidebar_grip(
    ui: &mut egui::Ui,
    side: Sidebar,
    panel_rect: egui::Rect,
    width: &mut f32,
    limits: egui::Rangef,
    theme: &RedBimTheme,
) {
    let (grip, fixed_edge, direction, label) = match side {
        Sidebar::Left => (
            egui::Panel::left("left_sidebar_grip"),
            panel_rect.left(),
            1.0,
            "Ajustar ancho del panel izquierdo",
        ),
        Sidebar::Right => (
            egui::Panel::right("right_sidebar_grip"),
            panel_rect.right(),
            -1.0,
            "Ajustar ancho del panel derecho",
        ),
    };
    grip.resizable(false)
        .exact_size(SIDEBAR_GRIP_WIDTH)
        .show_separator_line(false)
        .frame(egui::Frame::new().fill(theme.canvas_bg))
        .show(ui, |ui| {
            let rect = ui.max_rect();
            let response = ui
                .interact(rect, ui.scope_id().with("drag"), egui::Sense::drag())
                .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Splitter, true, label));

            let offset_id = response.id.with("offset");
            if response.drag_started() {
                let offset = ui
                    .input(|i| i.pointer.press_origin())
                    .map_or(0.0, |press| press.x - rect.center().x);
                ui.data_mut(|data| data.insert_temp(offset_id, offset));
            }
            if response.dragged() || response.drag_stopped() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                if let Some(pointer) = ui.input(|i| i.pointer.interact_pos()) {
                    let offset = ui
                        .data(|data| data.get_temp::<f32>(offset_id))
                        .unwrap_or(0.0);
                    let requested =
                        direction * (pointer.x - offset - fixed_edge) - SIDEBAR_GRIP_WIDTH * 0.5;
                    let resized = requested.clamp(limits.min, limits.max);
                    if resized != *width {
                        *width = resized;
                        ui.ctx().request_repaint();
                    }
                }
            }

            let color = if response.dragged() {
                theme.accent_red
            } else if response.hovered() {
                theme.border_strong
            } else {
                theme.border
            };
            ui.painter()
                .vline(rect.center().x, rect.y_range(), Stroke::new(1.0, color));
        });
}

#[cfg(test)]
mod sidebar_tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, RawInput, pos2, vec2};

    #[test]
    fn zoom_shortcuts_only_affect_the_document_and_split_exit_resets_the_target() {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = RedBimApp::for_benchmark(
            &cc,
            LaunchConfig {
                files: vec![],
                demo: true,
                light_theme: false,
                open_measurements_tab: false,
                screenshot_out: None,
            },
        );
        let input = RawInput {
            events: vec![Event::Key {
                key: egui::Key::Equals,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            }],
            ..Default::default()
        };
        let mut actions = vec![];
        let _ = ctx.run_ui(input, |_| {
            app.handle_global_shortcuts(&ctx, &mut actions);
            assert!(!ctx.input(|i| i.key_pressed(egui::Key::Equals)));
        });
        assert!(matches!(actions.as_slice(), [UiAction::ZoomStep(1.25)]));
        app.execute_actions(&ctx, vec![UiAction::ToggleSplitVertical]);
        app.tabs[0].active_pane_secondary = true;
        app.execute_actions(&ctx, actions);
        assert!(app.canvas.smooth_zoom.is_some());
        app.execute_actions(&ctx, vec![UiAction::ToggleSplitVertical]);
        assert!(!app.tabs[0].active_pane_secondary);
        assert!(app.canvas.smooth_zoom.is_none());
    }

    #[test]
    fn compact_bars_fit_scaled_displays() {
        for (width, scale) in [
            (722., 1.5),
            (740., 1.5),
            (820., 1.25),
            (910., 1.5),
            (1024., 1.25),
            (1120., 1.25),
            (1366., 1.),
        ] {
            let ctx = egui::Context::default();
            let theme = RedBimTheme::from_mode(ThemeMode::Dark);
            theme.apply(&ctx);
            let mut input = RawInput {
                screen_rect: Some(egui::Rect::from_min_size(pos2(0., 0.), vec2(width, 470.))),
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(scale);
            let mut tab = open_demo_chile_document().unwrap();
            tab.split_mode = SplitViewMode::Vertical;
            tab.selected_ids = tab.markups.iter().map(|m| m.id).collect();
            let mut settings = AppSettings::default();
            let mut panels = PanelVisibility {
                left_open: true,
                right_open: true,
                markups_open: false,
            };
            let _ = ctx.run_ui(input, |ui| {
                let bounds = ui.available_rect_before_wrap();
                draw_menu_bar(
                    ui,
                    Some(&tab),
                    &mut settings,
                    &mut panels,
                    None,
                    &theme,
                    &mut vec![],
                );
                draw_main_toolbar(
                    ui,
                    Some(&mut tab),
                    ActiveTool::Select,
                    &mut MarkupStyle::default(),
                    &mut MeasurementOptions::default(),
                    &mut panels,
                    &theme,
                    &mut vec![],
                );
                draw_status_bar(
                    ui,
                    Some(&tab),
                    ActiveTool::Select,
                    false,
                    &mut settings,
                    &theme,
                    &mut vec![],
                );
                assert!(
                    ui.min_rect().right() <= bounds.right() + 1.0,
                    "{width} at {scale}x: {:?}",
                    ui.min_rect()
                );
                assert!(ui.min_rect().height() < 115.);
            });
        }
    }

    #[test]
    fn image_textures_follow_edits_panes_and_photo_previews() {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = RedBimApp::new(
            &cc,
            LaunchConfig {
                files: vec![],
                demo: false,
                light_theme: false,
                open_measurements_tab: false,
                screenshot_out: None,
            },
        );
        let mut tab = open_demo_chile_document().unwrap();
        let bytes = crate::ui::icons::REDBIM_LOGO_PNG;
        let mut mark = Markup::new(
            1,
            "Foto",
            "Test",
            MarkupStyle::default(),
            MarkupKind::Image {
                rect: Rect2::from_xywh(1., 1., 10., 10.),
                png_b64: crate::pdf::base64_encode(bytes).into(),
                caption: String::new(),
            },
        );
        let photo = MarkupAttachment::from_image_bytes("Foto", bytes).unwrap();
        let mid = mark.id;
        let aid = photo.id;
        mark.attachments.push(photo);
        tab.markups.push(mark);
        let settle = |app: &mut RedBimApp| {
            let deadline = Instant::now() + std::time::Duration::from_secs(5);
            app.ensure_image_textures(&ctx);
            while app.image_decoder.pending.is_some() {
                assert!(Instant::now() < deadline);
                std::thread::sleep(std::time::Duration::from_millis(1));
                app.ensure_image_textures(&ctx);
                if app.image_decoder.pending.is_none() {
                    app.ensure_image_textures(&ctx);
                }
            }
        };
        app.tabs.push(tab);
        settle(&mut app);
        assert!(!app.image_textures.contains_key(&mid));
        app.tabs[0].split_mode = SplitViewMode::Vertical;
        app.tabs[0].secondary_camera.page_index = 1;
        app.tabs[0].select_only(mid);
        settle(&mut app);
        assert!(app.image_textures.contains_key(&mid) && app.image_textures.contains_key(&aid));
        app.tabs[0].push_undo();
        if let MarkupKind::Image { png_b64, .. } = &mut app.tabs[0].markups.last_mut().unwrap().kind
        {
            *png_b64 = "invalid".into();
        }
        settle(&mut app);
        assert!(!app.image_textures.contains_key(&mid) && app.failed_image_textures.contains(&mid));
        assert!(app.tabs[0].undo());
        settle(&mut app);
        assert!(app.image_textures.contains_key(&mid) && !app.failed_image_textures.contains(&mid));
        app.tabs[0].selected_ids.clear();
        app.modal = Some(ActiveModal::PhotoPreview {
            attachment_id: aid,
            caption: String::new(),
        });
        settle(&mut app);
        assert!(app.image_textures.contains_key(&aid));
        app.modal = None;
        settle(&mut app);
        assert!(!app.image_textures.contains_key(&aid));
        app.close_tab_immediate(0);
        settle(&mut app);
        assert!(app.image_sources.is_empty() && app.image_textures.is_empty());
    }

    #[test]
    fn render_cache_preserves_neighbors_and_the_second_pane() {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = RedBimApp::new(
            &cc,
            LaunchConfig {
                files: vec![],
                demo: false,
                light_theme: false,
                open_measurements_tab: false,
                screenshot_out: None,
            },
        );
        let mut tab = open_demo_chile_document().unwrap();
        let doc = tab.id;
        let other = Uuid::new_v4();
        tab.camera.page_index = 0;
        tab.secondary_camera.page_index = 2;
        tab.split_mode = SplitViewMode::Vertical;
        app.tabs.push(tab);
        let keys = [(doc, 0), (doc, 1), (doc, 2), (other, 0)];
        app.requested_base.extend(keys);
        app.requested_snaps.extend(keys);
        let texture = ctx.load_texture("cache-test", ColorImage::example(), TextureOptions::LINEAR);
        app.base_textures
            .extend(keys.map(|key| (key, texture.clone())));
        app.update_visible_pages();
        assert_eq!(app.base_textures.len(), 3);
        let visible = app.visible_pages.unwrap();
        assert!(visible.keep_tile(doc, 2, true));
        assert!(!visible.keep_tile(doc, 2, false));
        app.tabs[0].split_mode = SplitViewMode::None;
        app.update_visible_pages();
        app.requested_snaps.remove(&(doc, 1));
        app.ensure_page_requested(doc, 1);
        assert!(!app.requested_snaps.contains(&(doc, 1)));
        assert_eq!(app.base_textures.len(), 2);
        assert!(!app.requested_base.contains(&(doc, 2)));
        assert!(!app.requested_snaps.contains(&(doc, 2)));
        app.tabs[0].camera.page_index = 2;
        app.update_visible_pages();
        app.ensure_page_requested(doc, 2);
        assert!(app.requested_snaps.contains(&(doc, 2)));
        assert!(app.requested_base.contains(&(doc, 2)));
        assert!(!app.base_textures.contains_key(&(doc, 0)));
    }

    #[test]
    fn opening_switching_and_closing_tabs_preserves_pending_note_edits() {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = RedBimApp::new(
            &cc,
            LaunchConfig {
                files: Vec::new(),
                demo: false,
                light_theme: false,
                open_measurements_tab: false,
                screenshot_out: None,
            },
        );
        app.execute_actions(&ctx, vec![UiAction::NewBlankDocument]);
        let note = Markup::new(
            0,
            "Nota",
            "Autor",
            MarkupStyle::default(),
            MarkupKind::Note {
                pos: Point2::new(50.0, 50.0),
            },
        );
        let id = note.id;
        app.tabs[0].markups.push(note);
        app.canvas.inline_edit = Some(InlineTextEdit::new(id, "Primera revisión".into()));
        app.execute_actions(&ctx, vec![UiAction::SelectTab(0)]);
        assert!(app.canvas.inline_edit.is_some());
        app.execute_actions(&ctx, vec![UiAction::NewBlankDocument]);
        assert_eq!(app.tabs[0].markups[0].comment, "Primera revisión");
        assert!(app.canvas.inline_edit.is_none());
        app.execute_actions(&ctx, vec![UiAction::SelectTab(0)]);
        app.canvas.inline_edit = Some(InlineTextEdit::new(id, "Segunda revisión".into()));
        app.execute_actions(&ctx, vec![UiAction::SelectTab(1)]);
        assert_eq!(app.tabs[0].markups[0].comment, "Segunda revisión");
        app.execute_actions(&ctx, vec![UiAction::SelectTab(0)]);
        app.tabs[0].dirty = false;
        app.canvas.inline_edit = Some(InlineTextEdit::new(id, "Revisión final".into()));
        app.execute_actions(&ctx, vec![UiAction::CloseTab(0)]);
        assert!(app.modal.is_some());
        assert!(app.tabs[0].dirty);
        assert_eq!(app.tabs[0].markups[0].comment, "Revisión final");
    }

    #[test]
    fn failed_background_save_preserves_changes_and_can_be_retried() {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = RedBimApp::new(
            &cc,
            LaunchConfig {
                files: vec![],
                demo: false,
                light_theme: false,
                open_measurements_tab: false,
                screenshot_out: None,
            },
        );
        app.execute_actions(&ctx, vec![UiAction::NewBlankDocument]);
        app.tabs[0].dirty = true;
        let original = Arc::clone(&app.tabs[0].raw_pdf_bytes);
        let dir = tempfile::tempdir().unwrap();

        let finish_save = |app: &mut RedBimApp| {
            let deadline = Instant::now() + std::time::Duration::from_secs(5);
            while app.pdf_job.is_some() {
                assert!(Instant::now() < deadline, "PDF job did not finish");
                app.poll_pdf_job(&ctx);
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        };

        app.save_document_to(dir.path().to_path_buf(), false, &ctx);
        assert!(app.pdf_job.is_some());
        app.execute_actions(&ctx, vec![UiAction::ForceCloseTab(0)]);
        assert_eq!(app.tabs.len(), 1);
        finish_save(&mut app);
        assert!(
            app.toast
                .as_ref()
                .unwrap()
                .0
                .starts_with("No se pudo guardar")
        );
        assert!(app.tabs[0].dirty);
        assert!(app.tabs[0].file_path.is_none());
        assert!(Arc::ptr_eq(&original, &app.tabs[0].raw_pdf_bytes));

        let target = dir.path().join("plano.pdf");
        app.save_document_to(target.clone(), false, &ctx);
        finish_save(&mut app);
        assert_eq!(app.tabs[0].file_path.as_ref(), Some(&target));
        assert!(!app.tabs[0].dirty);
        assert!(lopdf::Document::load(target).is_ok());
    }

    #[test]
    fn locating_text_opens_its_page_and_keeps_its_view_when_already_visible() {
        let page = crate::model::document::PageModel::new;
        let mut tab = DocumentTab::new_with_pages(
            "Prueba",
            None,
            Vec::new(),
            vec![page(0, 600.0, 400.0), page(1, 600.0, 400.0)],
        );
        let mut note = Markup::new(
            1,
            "Nota",
            "",
            MarkupStyle::default(),
            MarkupKind::Note {
                pos: Point2::new(100.0, 100.0),
            },
        );
        note.layer = "Revisión".into();
        tab.ensure_layer(&note.layer);
        let layer = tab
            .layers
            .iter_mut()
            .find(|layer| layer.name == note.layer)
            .unwrap();
        layer.visible = false;
        let id = note.id;
        tab.markups.push(note);
        assert_eq!(locate_text_markup(&mut tab, id, (400.0, 300.0)), Some(1));
        assert_eq!(tab.camera.page_index, 1);
        assert!(tab.camera.fit_page);
        assert!(tab.is_layer_visible("Revisión"));
        assert_eq!(tab.selected_ids, [id]);

        tab.camera.fit_page = false;
        tab.camera.zoom = 1.0;
        tab.camera.pan = Point2::new(10.0, 30.0);
        let visible_camera = tab.camera.clone();
        locate_text_markup(&mut tab, id, (400.0, 300.0));
        assert_eq!(tab.camera, visible_camera);
        tab.camera.pan = Point2::new(300.0, 200.0);
        locate_text_markup(&mut tab, id, (400.0, 300.0));
        assert_eq!(tab.camera.pan, Point2::new(-40.0, -40.0));
        assert_eq!(tab.camera.zoom, 1.0);
    }

    #[test]
    fn note_selection_keeps_the_canvas_rect() {
        let ctx = egui::Context::default();
        let theme = RedBimTheme::from_mode(ThemeMode::Dark);
        theme.apply(&ctx);
        let mut tab = DocumentTab::new_with_pages(
            "Prueba",
            None,
            Vec::new(),
            vec![crate::model::document::PageModel::new(0, 600.0, 400.0)],
        );
        let mut note = Markup::new(
            0,
            "Nota de revisión",
            "Autor",
            MarkupStyle::default(),
            MarkupKind::Note {
                pos: Point2::new(100.0, 100.0),
            },
        );
        note.comment = "Revisar fijaciones".into();
        let id = note.id;
        tab.markups.push(note);
        let mut canvas_rect = egui::Rect::NOTHING;
        let mut render = |selected| {
            tab.selected_ids = if selected { vec![id] } else { Vec::new() };
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        pos2(0.0, 0.0),
                        vec2(1300.0, 800.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    draw_right_sidebar(ui, RIGHT_PANEL_MIN_WIDTH, &theme, |ui| {
                        draw_properties_panel(
                            ui,
                            Some(&mut tab),
                            "Autor",
                            &mut String::new(),
                            &HashMap::new(),
                            &theme,
                            &mut Vec::new(),
                        );
                    });
                    canvas_rect = ui.available_rect_before_wrap();
                },
            );
            output.textures_delta.clear();
            canvas_rect
        };
        assert_eq!(render(false), render(true));
    }

    #[test]
    fn sidebar_width_survives_release_and_reopen() {
        for side in [Sidebar::Left, Sidebar::Right] {
            let ctx = egui::Context::default();
            let theme = RedBimTheme::from_mode(ThemeMode::Dark);
            let mut width = 250.0;
            let mut grip_center = 0.0;
            let mut frame = |events, open: bool| {
                let mut output = ctx.run_ui(
                    RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            pos2(0.0, 0.0),
                            vec2(960.0, 620.0),
                        )),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        if !open {
                            return;
                        }
                        let panel = match side {
                            Sidebar::Left => egui::Panel::left("test_panel"),
                            Sidebar::Right => egui::Panel::right("test_panel"),
                        };
                        let panel = panel
                            .resizable(false)
                            .show_separator_line(false)
                            .exact_size(width)
                            .show(ui, |_| ());
                        let rect = panel.response.rect;
                        grip_center = match side {
                            Sidebar::Left => rect.right() + SIDEBAR_GRIP_WIDTH * 0.5,
                            Sidebar::Right => rect.left() - SIDEBAR_GRIP_WIDTH * 0.5,
                        };
                        draw_sidebar_grip(
                            ui,
                            side,
                            rect,
                            &mut width,
                            egui::Rangef::new(172.0, 380.0),
                            &theme,
                        );
                    },
                );
                output.textures_delta.clear();
                (width, grip_center)
            };
            let (_, x) = frame(vec![], true);
            let direction = match side {
                Sidebar::Left => 1.0,
                Sidebar::Right => -1.0,
            };
            let start = pos2(x, 300.0);
            let during = pos2(x + direction * 47.0, 300.0);
            let end = pos2(x + direction * 70.0, 300.0);
            let pointer_button = |pos, pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            frame(vec![Event::PointerMoved(start)], true);
            frame(vec![pointer_button(start, true)], true);
            assert_eq!(frame(vec![Event::PointerMoved(during)], true).0, 297.0);
            assert_eq!(
                frame(
                    vec![Event::PointerMoved(end), pointer_button(end, false)],
                    true
                )
                .0,
                320.0
            );
            frame(vec![], false);
            assert_eq!(frame(vec![], true), (320.0, end.x));
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RightPanelTab {
    #[default]
    Properties,
    Measurements,
    Search,
    Notes,
}

pub struct LaunchConfig {
    pub files: Vec<PathBuf>,
    pub demo: bool,
    pub light_theme: bool,
    pub open_measurements_tab: bool,
    pub screenshot_out: Option<PathBuf>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct VisiblePages {
    document: Uuid,
    primary: usize,
    secondary: Option<usize>,
}

impl VisiblePages {
    fn keep_base(self, document: Uuid, page: usize) -> bool {
        self.document == document
            && (self.primary.abs_diff(page) <= 1 || self.secondary == Some(page))
    }

    fn keep_tile(self, document: Uuid, page: usize, secondary: bool) -> bool {
        let visible = if secondary {
            self.secondary
        } else {
            Some(self.primary)
        };
        self.document == document && visible == Some(page)
    }
}

struct CachedImageSource {
    source: Arc<str>,
    visible: bool,
}

pub struct RedBimApp {
    recovery: Option<recovery::Recovery>,
    close_after_save: Option<bool>,
    pdf_job: Option<PdfJob>,
    pending_files: std::collections::VecDeque<PathBuf>,
    visible_pages: Option<VisiblePages>,
    pub settings: AppSettings,
    pub theme: RedBimTheme,
    pub tool_chest: ToolChest,
    pub tabs: Vec<DocumentTab>,
    pub active_tab: usize,
    pub active_tool: ActiveTool,
    pub active_chest_item: Option<Uuid>,
    pub default_style: MarkupStyle,
    pub default_meas_opts: MeasurementOptions,

    pub panels: PanelVisibility,
    pub focus_mode: bool,
    show_measurements_on_open: bool,
    interactive: bool,
    pub left_tab: LeftPanelTab,
    pub right_tab: RightPanelTab,
    left_panel_width: f32,
    right_panel_width: f32,
    pub canvas: CanvasState,
    pub markups_list_state: MarkupsListState,
    pub chest_search: String,
    pub search: SearchPanel,
    pub new_layer_name: String,
    pub reply_draft: String,
    pub apply_scale_all_pages: bool,
    pub modal: Option<ActiveModal>,
    pub clipboard: Vec<Markup>,
    pub paste_count: usize,
    pub force_close_allowed: bool,
    pub last_window_title: String,

    pub worker: PdfRenderWorker,
    pub base_textures: HashMap<(Uuid, usize), TextureHandle>,
    pub thumb_textures: HashMap<(Uuid, usize), TextureHandle>,
    pub tile_textures: HashMap<(Uuid, usize, bool), CachedTile>,
    pub in_flight_tiles: HashMap<(Uuid, usize, bool), PendingTile>,
    image_sources: HashMap<Uuid, CachedImageSource>,
    image_decoder: images::ImageDecoder,
    pub image_textures: HashMap<Uuid, TextureHandle>,
    pub failed_image_textures: HashSet<Uuid>,
    pub logo_texture: Option<TextureHandle>,
    pub(crate) demo_preview: Option<TextureHandle>,
    pub snap_indices: HashMap<(Uuid, usize), SnapIndex>,
    pub requested_base: HashSet<(Uuid, usize)>,
    pub requested_thumbs: HashSet<(Uuid, usize)>,
    pub requested_snaps: HashSet<(Uuid, usize)>,
    pub generation_counter: u64,

    pub toast: Option<(String, Instant)>,
    updates: UpdateCheck,
    pub screenshot_out: Option<PathBuf>,
    pub screenshot_frames_waited: u32,
    pub screenshot_requested: bool,
    pub screenshot_done: Arc<std::sync::atomic::AtomicBool>,
}

impl RedBimApp {
    pub fn new(cc: &eframe::CreationContext<'_>, launch: LaunchConfig) -> Self {
        let interactive = launch.screenshot_out.is_none();
        Self::initialize(cc, launch, interactive)
    }

    /// Exercise the regular UI without startup update checks or recent file writes.
    pub fn for_benchmark(cc: &eframe::CreationContext<'_>, launch: LaunchConfig) -> Self {
        Self::initialize(cc, launch, false)
    }

    fn initialize(
        cc: &eframe::CreationContext<'_>,
        launch: LaunchConfig,
        interactive: bool,
    ) -> Self {
        let mut settings = AppSettings::load_or_default();
        if launch.light_theme {
            settings.theme = ThemeMode::Light;
        }
        let theme = RedBimTheme::from_mode(settings.theme);
        theme.apply(&cc.egui_ctx);

        let ctx_clone = cc.egui_ctx.clone();
        let worker = PdfRenderWorker::spawn(move || {
            ctx_clone.request_repaint();
        });

        let panels = PanelVisibility {
            left_open: false,
            right_open: false,
            markups_open: false,
        };

        let mut app = Self {
            recovery: None,
            close_after_save: None,
            left_panel_width: settings.panel_left_width,
            right_panel_width: settings.panel_right_width,
            settings,
            theme,
            tool_chest: ToolChest::load_or_default(),
            tabs: Vec::new(),
            active_tab: 0,
            active_tool: ActiveTool::Select,
            active_chest_item: None,
            default_style: MarkupStyle::default(),
            default_meas_opts: MeasurementOptions::default(),
            panels,
            focus_mode: false,
            show_measurements_on_open: launch.open_measurements_tab,
            interactive,
            left_tab: LeftPanelTab::ToolChest,
            right_tab: if launch.open_measurements_tab {
                RightPanelTab::Measurements
            } else {
                RightPanelTab::Properties
            },
            canvas: CanvasState::default(),
            markups_list_state: MarkupsListState::default(),
            chest_search: String::new(),
            search: SearchPanel::default(),
            new_layer_name: String::new(),
            reply_draft: String::new(),
            apply_scale_all_pages: false,
            modal: None,
            clipboard: Vec::new(),
            paste_count: 0,
            force_close_allowed: false,
            last_window_title: String::new(),
            worker,
            visible_pages: None,
            pdf_job: None,
            pending_files: Default::default(),
            base_textures: HashMap::new(),
            thumb_textures: HashMap::new(),
            tile_textures: HashMap::new(),
            in_flight_tiles: HashMap::new(),
            image_sources: HashMap::new(),
            image_decoder: images::ImageDecoder::default(),
            image_textures: HashMap::new(),
            failed_image_textures: HashSet::new(),
            demo_preview: None,
            logo_texture: image::load_from_memory(crate::ui::icons::REDBIM_LOGO_PNG)
                .ok()
                .map(|img| {
                    let rgba = img.to_rgba8();
                    let (w, h) = rgba.dimensions();
                    let ci =
                        ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
                    cc.egui_ctx
                        .load_texture("redbim_app_logo", ci, TextureOptions::LINEAR)
                }),
            snap_indices: HashMap::new(),
            requested_base: HashSet::new(),
            requested_thumbs: HashSet::new(),
            requested_snaps: HashSet::new(),
            generation_counter: 1,
            toast: None,
            updates: UpdateCheck::default(),
            screenshot_out: launch.screenshot_out,
            screenshot_frames_waited: 0,
            screenshot_requested: false,
            screenshot_done: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        };

        if launch.demo {
            match open_demo_chile_document() {
                Ok(tab) => app.add_and_activate_tab(tab, &cc.egui_ctx),
                Err(err) => app.show_toast(err),
            }
        }
        app.open_files(launch.files, &cc.egui_ctx);
        if interactive {
            if !cfg!(test) {
                match recovery::Recovery::new() {
                    Ok(manager) => app.recovery = Some(manager),
                    Err(error) => app.show_toast(error),
                }
            }
            app.updates.check_on_startup(&cc.egui_ctx);
        }
        app
    }

    fn commit_active_edit(&mut self, ctx: &egui::Context) {
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            self.canvas.commit_inline_edit(tab, ctx);
        }
    }

    fn reset_canvas_interaction(&mut self) {
        self.canvas = CanvasState {
            active_chest_template: self.canvas.active_chest_template.take(),
            last_viewport_size: self.canvas.last_viewport_size,
            ..Default::default()
        };
    }

    pub fn add_and_activate_tab(&mut self, tab: DocumentTab, ctx: &egui::Context) {
        self.commit_active_edit(ctx);
        self.reset_canvas_interaction();
        if self.tabs.is_empty() {
            self.panels.left_open = self.settings.panel_left_open;
            self.panels.right_open =
                self.settings.panel_right_open || self.show_measurements_on_open;
            self.show_measurements_on_open = false;
        }
        let doc_id = tab.id;
        let revision = tab.render_revision;
        let source = Arc::clone(&tab.raw_pdf_bytes);
        self.worker.send(RenderCommand::LoadDocument {
            doc_id,
            revision,
            clean_pdf_bytes: Arc::clone(&source),
        });
        let detect_scales = tab.pages.iter().any(|page| !page.scale.is_set);
        self.demo_preview = None;
        self.tabs.push(tab);
        self.active_tab = self.tabs.len() - 1;
        let page = self.tabs[self.active_tab].active_page_index();
        self.update_visible_pages();
        self.ensure_page_requested(doc_id, page);
        self.worker.send(RenderCommand::ExtractSearchText {
            doc_id,
            revision,
            raw_pdf_bytes: source,
            detect_scales,
        });
    }

    fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    fn close_tab_immediate(&mut self, idx: usize) {
        if idx >= self.tabs.len() {
            return;
        }
        let doc_id = self.tabs[idx].id;
        if let Some(recovery) = &mut self.recovery {
            recovery.forget(doc_id);
        }
        let was_active = idx == self.active_tab;
        self.worker.send(RenderCommand::CloseDocument { doc_id });
        self.tabs.remove(idx);
        self.markups_list_state.forget_document(doc_id);
        self.search.clear_results();
        self.clear_render_cache(doc_id);
        if idx < self.active_tab {
            self.active_tab -= 1;
        }
        if self.active_tab >= self.tabs.len() && !self.tabs.is_empty() {
            self.active_tab = self.tabs.len() - 1;
        }
        if self.tabs.is_empty() {
            self.active_tab = 0;
            self.focus_mode = false;
            self.panels.left_open = false;
            self.panels.right_open = false;
        }
        if was_active {
            self.reset_canvas_interaction();
        }
    }
}

impl eframe::App for RedBimApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_pdf_job(&ctx);
        let busy = self.pdf_job.is_some();
        self.draw_pdf_job(&ctx);
        // Intercept OS window close when any tab has unsaved changes
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        if busy && close_requested {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        let closing = close_requested && !busy && !self.force_close_allowed;
        if closing {
            self.commit_active_edit(&ctx);
        }
        if closing && self.tabs.iter().any(|t| t.dirty) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.modal = Some(ActiveModal::from_request(
                crate::ui::actions::DialogRequest::ConfirmClose { tab_idx: None },
                self.tabs.get(self.active_tab),
            ));
        }

        // Keep OS window title synced with active document name & dirty indicator
        let desired_title = if let Some(tab) = self.tabs.get(self.active_tab) {
            let star = if tab.dirty { "*" } else { "" };
            format!("{}{star} — RedBeam", tab.title)
        } else {
            "RedBeam — Visor y Cubicación de Planos PDF (Chile / Métrico)".to_string()
        };
        if desired_title != self.last_window_title {
            self.last_window_title = desired_title.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(desired_title));
        }

        self.update_visible_pages();
        if !busy {
            self.process_worker_results(&ctx);
        }
        self.ensure_image_textures(&ctx);

        // Handle dropped PDFs
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| {
                    let p = f.path();
                    (!p.as_os_str().is_empty()).then(|| p.to_path_buf())
                })
                .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")))
                .collect()
        });
        if !dropped.is_empty() {
            self.open_files(dropped, &ctx);
        }

        let mut actions = Vec::new();
        self.handle_global_shortcuts(&ctx, &mut actions);

        // Ensure active page & thumbnails are requested
        if let Some(tab) = self.tabs.get(self.active_tab) {
            let doc_id = tab.id;
            let p0 = tab.camera.page_index;
            let p1 = tab.secondary_camera.page_index;
            let split = tab.split_mode;
            let page_count = tab.pages.len();
            self.ensure_page_requested(doc_id, p0);
            if split != SplitViewMode::None {
                self.ensure_page_requested(doc_id, p1);
            }
            // Prefetch neighbour pages once the current one is ready → instant page flips
            if self.base_textures.contains_key(&(doc_id, p0)) {
                if p0 + 1 < page_count {
                    self.ensure_page_requested(doc_id, p0 + 1);
                }
                if p0 > 0 {
                    self.ensure_page_requested(doc_id, p0 - 1);
                }
            }
        }

        // Window header and menus
        let previous_panels = self.panels;
        egui::Panel::top("redbim_menu_bar")
            .frame(
                egui::Frame::new()
                    .fill(self.theme.window_bg)
                    .inner_margin(egui::Margin::symmetric(8, 3)),
            )
            .show(ui, |ui| {
                let tab_ref = self.tabs.get(self.active_tab);
                draw_menu_bar(
                    ui,
                    tab_ref,
                    &mut self.settings,
                    &mut self.panels,
                    self.logo_texture.as_ref().map(|t| t.id()),
                    &self.theme,
                    &mut actions,
                );
            });

        if previous_panels != self.panels {
            self.focus_mode = false;
        }

        // Document tools only apply to an open plan.
        if !self.tabs.is_empty() && !self.focus_mode {
            egui::Panel::top("redbim_main_toolbar")
                .frame(
                    egui::Frame::new()
                        .fill(self.theme.toolbar_bg)
                        .inner_margin(egui::Margin::symmetric(8, 4))
                        .stroke(Stroke::new(1.0, self.theme.border)),
                )
                .show(ui, |ui| {
                    draw_main_toolbar(
                        ui,
                        self.tabs.get_mut(self.active_tab),
                        self.active_tool,
                        &mut self.default_style,
                        &mut self.default_meas_opts,
                        &mut self.panels,
                        &self.theme,
                        &mut actions,
                    );
                });

            draw_document_tabs(ui, &self.tabs, self.active_tab, &self.theme, &mut actions);
        }

        // Bottom Status Bar (outermost bottom!)
        egui::Panel::bottom("redbim_status_bar")
            .frame(
                egui::Frame::new()
                    .fill(self.theme.window_bg)
                    .inner_margin(egui::Margin::symmetric(8, 4))
                    .stroke(Stroke::new(1.0, self.theme.border)),
            )
            .show(ui, |ui| {
                let tab_ref = self.tabs.get(self.active_tab);
                draw_status_bar(
                    ui,
                    tab_ref,
                    self.active_tool,
                    self.focus_mode,
                    &mut self.settings,
                    &self.theme,
                    &mut actions,
                );
            });

        if !self.focus_mode
            && (!self.tabs.is_empty() || self.panels.left_open || self.panels.right_open)
        {
            self.draw_sidebars(ui, &mut actions);
        }

        // Central Workspace (Welcome screen or PDF Canvas)
        let mut tile_requests: Vec<TileRequest> = Vec::new();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(self.theme.canvas_bg))
            .show(ui, |ui| {
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    draw_document_workspace(
                        ui,
                        tab,
                        &mut self.canvas,
                        &mut self.active_tool,
                        &self.default_style,
                        &self.default_meas_opts,
                        &self.settings,
                        CanvasResources {
                            base_textures: &self.base_textures,
                            tile_textures: &self.tile_textures,
                            in_flight_tiles: &self.in_flight_tiles,
                            thumb_textures: &self.thumb_textures,
                            image_textures: &self.image_textures,
                            snap_indices: &self.snap_indices,
                            modal_open: busy || self.modal.is_some(),
                        },
                        &self.theme,
                        &mut actions,
                        &mut tile_requests,
                    );
                } else {
                    self.draw_welcome_screen(ui, &mut actions);
                }
            });

        // Submit any high-res zoom tile renders needed (deduplicated via in_flight_tiles)
        for req in tile_requests {
            self.generation_counter += 1;
            self.in_flight_tiles.insert(
                (req.doc_id, req.page_index, req.is_secondary),
                PendingTile {
                    crop: req.crop_rect_pt,
                    size: (req.out_w, req.out_h),
                    generation: self.generation_counter,
                },
            );
            self.worker.send(RenderCommand::RenderTile {
                doc_id: req.doc_id,
                page_index: req.page_index,
                is_secondary: req.is_secondary,
                crop_rect_pt: req.crop_rect_pt,
                out_w: req.out_w,
                out_h: req.out_h,
                generation: self.generation_counter,
            });
        }

        if let Some(tab) = self.tabs.get_mut(self.active_tab)
            && !self.focus_mode
        {
            egui::Window::new("Lista de marcas")
                .id(egui::Id::unique("redbim_markups_window"))
                .open(&mut self.panels.markups_open)
                .default_size([(ctx.content_rect().width() - 48.).min(860.), 270.0])
                .max_size(
                    (ctx.content_rect().size() - egui::vec2(32., 60.)).max(egui::vec2(420., 170.)),
                )
                .min_size([420.0, 170.0])
                .collapsible(false)
                .show(&ctx, |ui| {
                    draw_markups_list_panel(
                        ui,
                        tab,
                        &mut self.markups_list_state,
                        &self.theme,
                        &mut actions,
                    );
                });
        } else if self.tabs.is_empty() {
            self.panels.markups_open = false;
        }

        // Active modal dialog
        {
            let tab_mut = self.tabs.get_mut(self.active_tab);
            draw_active_modal(
                &ctx,
                &mut self.modal,
                tab_mut,
                &mut self.tool_chest,
                &self.image_textures,
                &mut self.settings,
                &self.theme,
                &mut actions,
            );
        }

        self.recovery_ui(&ctx);
        self.updates.poll();
        if self.modal.is_none()
            && !busy
            && !close_requested
            && !self.recovery.as_ref().is_some_and(|r| r.has_pending())
            && self.updates.show(&ctx)
        {
            self.commit_active_edit(&ctx);
            if self.tabs.iter().any(|tab| tab.dirty) {
                self.show_toast("Guarda los cambios de tus planos para instalar la actualización.");
            } else {
                match self.updates.launch() {
                    Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                    Err(message) => self.show_toast(message),
                }
            }
        }

        // Animated Floating Toast Banner (smooth slide-up + fade-in/out)
        if let Some((msg, t0)) = &self.toast {
            let elapsed = t0.elapsed().as_secs_f32();
            let total = 3.8_f32;
            if elapsed < total {
                let fade_in = (elapsed / 0.18).clamp(0.0, 1.0);
                let fade_out = ((total - elapsed) / 0.35).clamp(0.0, 1.0);
                let ease = |t: f32| 1.0 - (1.0 - t).powi(3);
                let alpha = (ease(fade_in) * fade_out).clamp(0.0, 1.0);
                let slide_y = -44.0 + (1.0 - ease(fade_in)) * 12.0 + (1.0 - fade_out) * 8.0;

                if elapsed < 0.22 || elapsed > total - 0.38 {
                    ctx.request_repaint();
                } else {
                    ctx.request_repaint_after(Duration::from_secs_f32(total - 0.38 - elapsed));
                }

                egui::Area::new(egui::Id::unique("redbim_toast"))
                    .anchor(egui::Align2::CENTER_BOTTOM, [0.0, slide_y])
                    .order(egui::Order::Foreground)
                    .show(&ctx, |ui| {
                        egui::Frame::new()
                            .fill(self.theme.panel_bg.gamma_multiply(alpha))
                            .stroke(Stroke::new(
                                1.0,
                                self.theme.border_strong.gamma_multiply(alpha),
                            ))
                            .corner_radius(CornerRadius::same(7))
                            .shadow(egui::Shadow {
                                offset: [0, 4],
                                blur: 14,
                                spread: 0,
                                color: Color32::from_black_alpha((110.0 * alpha) as u8),
                            })
                            .inner_margin(egui::Margin::symmetric(14, 8))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("●")
                                            .size(10.0)
                                            .color(self.theme.accent_red.gamma_multiply(alpha)),
                                    );
                                    ui.label(
                                        RichText::new(msg)
                                            .color(self.theme.text_primary.gamma_multiply(alpha))
                                            .strong(),
                                    );
                                });
                            });
                    });
            } else {
                self.toast = None;
            }
        }

        self.execute_actions(&ctx, actions);

        let commit_panel_widths = !ctx.input(|i| i.pointer.primary_down())
            && (self.settings.panel_left_width != self.left_panel_width
                || self.settings.panel_right_width != self.right_panel_width);
        if commit_panel_widths {
            self.settings.panel_left_width = self.left_panel_width;
            self.settings.panel_right_width = self.right_panel_width;
        }
        if self.interactive
            && !self.tabs.is_empty()
            && (commit_panel_widths
                || self.settings.panel_left_open != self.panels.left_open
                || self.settings.panel_right_open != self.panels.right_open)
        {
            self.settings.panel_left_open = self.panels.left_open;
            self.settings.panel_right_open = self.panels.right_open;
            self.settings.save();
        }

        #[cfg(target_os = "windows")]
        crate::ui::menu_bar::handle_window_resize(&ctx);

        // Optional automated screenshot capture for visual verification (`--screenshot path.png`)
        if let Some(ref out_path) = self.screenshot_out {
            let ready = !busy
                && self.tabs.get(self.active_tab).is_none_or(|t| {
                    self.base_textures
                        .contains_key(&(t.id, t.active_page_index()))
                });
            if ready {
                self.screenshot_frames_waited += 1;
            }
            if ready && self.screenshot_frames_waited >= 4 && !self.screenshot_requested {
                self.screenshot_requested = true;
                let p = out_path.clone();
                let done_flag = self.screenshot_done.clone();
                let ctx_close = ctx.clone();
                ctx.request_screenshot(move |img| {
                    let w = img.width() as u32;
                    let h = img.height() as u32;
                    let raw = img.as_raw().to_vec();
                    if let Some(buf) = image::RgbaImage::from_raw(w, h, raw) {
                        let _ = buf.save(&p);
                    }
                    done_flag.store(true, std::sync::atomic::Ordering::SeqCst);
                    ctx_close.send_viewport_cmd(egui::ViewportCommand::Close);
                });
                ctx.request_repaint();
            } else if self
                .screenshot_done
                .load(std::sync::atomic::Ordering::SeqCst)
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                ctx.request_repaint_after(Duration::from_millis(60));
            }
        }
    }
}
