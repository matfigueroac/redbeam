//! Translates editor commands into document, viewport and application changes.
use super::*;

impl RedBimApp {
    pub(super) fn handle_global_shortcuts(
        &mut self,
        ctx: &egui::Context,
        actions: &mut Vec<UiAction>,
    ) {
        if self.modal.is_some()
            || self.pdf_job.is_some()
            || self.recovery.as_ref().is_some_and(|r| r.has_pending())
        {
            return;
        }
        if self.canvas.inline_edit.is_some() {
            if ctx.input_mut(|i| {
                i.consume_key(
                    egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                    egui::Key::S,
                )
            }) {
                actions.push(UiAction::SaveDocumentAs);
            } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)) {
                actions.push(UiAction::SaveDocument);
            }
            return;
        }
        if !self.tabs.is_empty()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F11))
        {
            self.focus_mode = !self.focus_mode;
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
            self.focus_mode = false;
            self.panels.right_open = true;
            self.right_tab = RightPanelTab::Search;
            self.search.focus = true;
            return;
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        ctx.input(|i| {
            let ctrl = i.modifiers.ctrl || i.modifiers.command;
            let shift = i.modifiers.shift;
            let alt = i.modifiers.alt;
            let has_doc = !self.tabs.is_empty();
            let in_poly_creation = matches!(
                self.canvas.creation,
                Some(crate::ui::canvas::CreationState::Poly { .. })
            );

            if ctrl && i.key_pressed(egui::Key::O) {
                actions.push(UiAction::OpenPdfDialog);
            } else if ctrl && shift && i.key_pressed(egui::Key::S) {
                actions.push(UiAction::SaveDocumentAs);
            } else if ctrl && i.key_pressed(egui::Key::S) {
                actions.push(UiAction::SaveDocument);
            } else if ctrl && shift && i.key_pressed(egui::Key::Z) {
                actions.push(UiAction::Redo);
            } else if ctrl && i.key_pressed(egui::Key::Z) {
                actions.push(UiAction::Undo);
            } else if ctrl && i.key_pressed(egui::Key::Y) {
                actions.push(UiAction::Redo);
            } else if ctrl && i.key_pressed(egui::Key::X) {
                actions.push(UiAction::CutSelected);
            } else if ctrl && i.key_pressed(egui::Key::C) {
                actions.push(UiAction::CopySelected);
            } else if ctrl && shift && i.key_pressed(egui::Key::V) {
                actions.push(UiAction::PasteInPlace);
            } else if ctrl && i.key_pressed(egui::Key::V) {
                actions.push(UiAction::PasteClipboard);
            } else if ctrl && i.key_pressed(egui::Key::D) {
                actions.push(UiAction::DuplicateSelected);
            } else if ctrl && shift && i.key_pressed(egui::Key::G) {
                actions.push(UiAction::UngroupSelected);
            } else if ctrl && i.key_pressed(egui::Key::G) {
                actions.push(UiAction::GroupSelected);
            } else if ctrl && i.key_pressed(egui::Key::A) {
                actions.push(UiAction::SelectAllOnPage);
            } else if ctrl && i.key_pressed(egui::Key::K) {
                actions.push(UiAction::OpenDialog(
                    crate::ui::actions::DialogRequest::CommandPalette,
                ));
            } else if ctrl && i.key_pressed(egui::Key::Num0) {
                actions.push(UiAction::FitPage);
            } else if ctrl && i.key_pressed(egui::Key::Num1) {
                actions.push(UiAction::Zoom100);
            } else if ctrl && (i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals)) {
                actions.push(UiAction::ZoomStep(1.25));
            } else if ctrl && i.key_pressed(egui::Key::Minus) {
                actions.push(UiAction::ZoomStep(0.8));
            } else if has_doc && i.key_pressed(egui::Key::Home) {
                actions.push(UiAction::GoToPage(0));
            } else if has_doc && i.key_pressed(egui::Key::End) {
                actions.push(UiAction::GoToPage(
                    self.tabs[self.active_tab].pages.len().saturating_sub(1),
                ));
            } else if i.key_pressed(egui::Key::PageDown) {
                if let Some(t) = self.tabs.get(self.active_tab) {
                    let p = t.active_page_index();
                    if p + 1 < t.pages.len() {
                        actions.push(UiAction::GoToPage(p + 1));
                    }
                }
            } else if i.key_pressed(egui::Key::PageUp) {
                if let Some(t) = self.tabs.get(self.active_tab) {
                    let p = t.active_page_index();
                    if p > 0 {
                        actions.push(UiAction::GoToPage(p - 1));
                    }
                }
            } else if has_doc && i.key_pressed(egui::Key::F8) {
                self.focus_mode = false;
                self.panels.markups_open = !self.panels.markups_open;
            } else if i.key_pressed(egui::Key::F9) {
                self.focus_mode = false;
                self.panels.left_open = !self.panels.left_open;
            } else if i.key_pressed(egui::Key::F10) {
                self.focus_mode = false;
                self.panels.right_open = !self.panels.right_open;
            } else if has_doc
                && (i.key_pressed(egui::Key::Delete)
                    || (!in_poly_creation && i.key_pressed(egui::Key::Backspace)))
            {
                actions.push(UiAction::DeleteSelected);
            } else if has_doc && !ctrl && !shift && !alt {
                let single_map = [
                    (egui::Key::V, ActiveTool::Select),
                    (egui::Key::Z, ActiveTool::ZoomWindow),
                    (egui::Key::N, ActiveTool::Note),
                    (egui::Key::T, ActiveTool::TextBox),
                    (egui::Key::W, ActiveTool::Typewriter),
                    (egui::Key::Q, ActiveTool::Callout),
                    (egui::Key::C, ActiveTool::Cloud),
                    (egui::Key::K, ActiveTool::CloudPlus),
                    (egui::Key::A, ActiveTool::Arrow),
                    (egui::Key::L, ActiveTool::Line),
                    (egui::Key::R, ActiveTool::Rectangle),
                    (egui::Key::E, ActiveTool::Ellipse),
                    (egui::Key::P, ActiveTool::Polygon),
                    (egui::Key::H, ActiveTool::Highlight),
                    (egui::Key::S, ActiveTool::Stamp),
                    (egui::Key::I, ActiveTool::Image),
                    (egui::Key::G, ActiveTool::Snapshot),
                ];
                for (k, t) in single_map {
                    if i.key_pressed(k) {
                        actions.push(UiAction::SetTool(t));
                    }
                }
                let num_keys = [
                    egui::Key::Num1,
                    egui::Key::Num2,
                    egui::Key::Num3,
                    egui::Key::Num4,
                    egui::Key::Num5,
                    egui::Key::Num6,
                    egui::Key::Num7,
                    egui::Key::Num8,
                    egui::Key::Num9,
                ];
                for (idx, k) in num_keys.into_iter().enumerate() {
                    if i.key_pressed(k)
                        && let Some(my) = self.tool_chest.sets.iter().find(|s| s.is_my_tools)
                        && let Some(item) = my.items.get(idx)
                    {
                        actions.push(UiAction::ActivateToolChestItem(item.clone()));
                    }
                }
            } else if has_doc && !ctrl && shift && !alt {
                let shift_map = [
                    (egui::Key::N, ActiveTool::Polyline),
                    (egui::Key::C, ActiveTool::Arc),
                    (egui::Key::L, ActiveTool::MeasureLength),
                    (egui::Key::P, ActiveTool::MeasurePerimeter),
                    (egui::Key::A, ActiveTool::MeasureArea),
                    (egui::Key::V, ActiveTool::MeasureVolume),
                    (egui::Key::G, ActiveTool::MeasureAngle),
                    (egui::Key::U, ActiveTool::MeasureRadius),
                    (egui::Key::O, ActiveTool::MeasureCount),
                ];
                for (k, t) in shift_map {
                    if i.key_pressed(k) {
                        actions.push(UiAction::SetTool(t));
                    }
                }
            }
        });
    }

    fn choose_csv_destination(
        &mut self,
        ctx: &egui::Context,
        delimiter: crate::model::settings::CsvDelimiter,
        view: Option<(Uuid, Vec<Uuid>)>,
    ) {
        let name = if view.is_some() {
            "Vista_RedBeam.csv"
        } else {
            "Cubicación_RedBeam.csv"
        };
        if !self.tabs.is_empty()
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("CSV Excel", &["csv"])
                .set_file_name(name)
                .save_file()
        {
            self.export_csv_to(path, delimiter, view, ctx);
        }
    }

    pub(super) fn execute_actions(&mut self, ctx: &egui::Context, actions: Vec<UiAction>) {
        for action in actions {
            if self.pdf_job.is_some() {
                break;
            }
            match action {
                UiAction::NewBlankDocument => {
                    // Default Chilean ISO A1 landscape (841 x 594 mm)
                    let bytes = create_blank_pdf_bytes(841.0 * PT_PER_MM, 594.0 * PT_PER_MM, 1);
                    if let Ok(tab) = open_pdf_from_bytes("Nuevo_Plano_A1.pdf", None, bytes) {
                        self.add_and_activate_tab(tab, ctx);
                    }
                }
                UiAction::OpenPdfDialog => {
                    if let Some(paths) = rfd::FileDialog::new()
                        .add_filter("Documentos PDF", &["pdf"])
                        .pick_files()
                    {
                        self.open_files(paths, ctx);
                    }
                }
                UiAction::OpenPdfPath(path) => self.open_files([path], ctx),
                UiAction::OpenDemoChile => match open_demo_chile_document() {
                    Ok(tab) => self.add_and_activate_tab(tab, ctx),
                    Err(err) => self.show_toast(err),
                },
                UiAction::SaveAndClose(index) => {
                    self.commit_active_edit(ctx);
                    let target = index.or_else(|| self.tabs.iter().position(|t| t.dirty));
                    if let Some(i) = target.filter(|i| *i < self.tabs.len()) {
                        self.execute_actions(
                            ctx,
                            vec![UiAction::SelectTab(i), UiAction::SaveDocument],
                        );
                        if self.pdf_job.is_some() {
                            self.close_after_save = Some(index.is_none());
                        }
                    } else if index.is_none() {
                        self.execute_actions(ctx, vec![UiAction::ExitApp]);
                    }
                }
                UiAction::SaveDocument | UiAction::SaveDocumentAs => {
                    let Some(tab) = self.tabs.get(self.active_tab) else {
                        continue;
                    };
                    let target = if matches!(action, UiAction::SaveDocument) {
                        tab.file_path.clone()
                    } else {
                        None
                    };
                    let target = target.or_else(|| {
                        rfd::FileDialog::new()
                            .add_filter("PDF", &["pdf"])
                            .set_file_name(&tab.title)
                            .save_file()
                    });
                    if let Some(path) = target {
                        self.save_document_to(path, true, ctx);
                    }
                }
                UiAction::ExportFlattenedPdf => {
                    if !self.tabs.is_empty()
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter("PDF", &["pdf"])
                            .set_file_name("Plano_Aplanado_RedBeam.pdf")
                            .save_file()
                    {
                        self.export_flattened_to(path, ctx);
                    }
                }
                UiAction::FlattenInPlace { recoverable } => {
                    self.flatten_document(recoverable, ctx);
                }
                UiAction::UnflattenDocument => {
                    let res = if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        let doc_id = tab.id;
                        let pg = tab.active_page_index();
                        unflatten_pdf_in_tab(tab).map(|cnt| (doc_id, pg, cnt))
                    } else {
                        continue;
                    };
                    match res {
                        Ok((doc_id, pg, cnt)) => {
                            self.reload_doc_render_cache(doc_id);
                            self.ensure_page_requested(doc_id, pg);
                            self.show_toast(format!(
                                "Desaplanado completo: {cnt} marca(s) recuperada(s) como editables"
                            ));
                        }
                        Err(e) => self.show_toast(e),
                    }
                }
                UiAction::ReplaceCurrentPageContent => {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Documento PDF revisión nueva", &["pdf"])
                        .pick_file()
                    {
                        match std::fs::read(&path)
                            .map_err(|e| format!("Error leyendo PDF: {e}"))
                            .and_then(|src_bytes| {
                                let tab = self
                                    .tabs
                                    .get_mut(self.active_tab)
                                    .ok_or_else(|| "Sin documento activo".to_string())?;
                                let doc_id = tab.id;
                                let target_pg = tab.active_page_index();
                                let src_pg = lopdf::Document::load_mem(&src_bytes)
                                    .map(|d| target_pg.min(d.get_pages().len().saturating_sub(1)))
                                    .unwrap_or(0);
                                replace_page_content_in_doc(tab, target_pg, &src_bytes, src_pg)?;
                                Ok((doc_id, target_pg))
                            }) {
                            Ok((doc_id, target_pg)) => {
                                self.reload_doc_render_cache(doc_id);
                                self.ensure_page_requested(doc_id, target_pg);
                                self.show_toast(format!(
                                    "Contenido de lámina {} reemplazado conservando todas las marcas",
                                    target_pg + 1
                                ));
                            }
                            Err(e) => self.show_toast(e),
                        }
                    }
                }
                UiAction::RunOverlay {
                    pdf_b_path,
                    color_a,
                    color_b,
                    alignment,
                    all_pages,
                } => {
                    self.analyze_revision(
                        pdf_b_path,
                        Some((color_a, color_b, alignment, all_pages)),
                        ctx,
                    );
                }
                UiAction::RunVisualSearch(rect_pt) => self.search_region(rect_pt, ctx),
                UiAction::RecognizeText { all_pages } => self.run_ocr(all_pages, ctx),
                UiAction::CreateCountFromVisualSearch {
                    page_index,
                    subject,
                    points,
                } => {
                    if !points.is_empty()
                        && let Some(tab) = self.tabs.get_mut(self.active_tab)
                    {
                        let n = points.len();
                        tab.push_undo();
                        let m = Markup::new(
                            page_index,
                            subject.clone(),
                            &self.settings.author_name,
                            self.default_style.clone(),
                            MarkupKind::MeasureCount {
                                points,
                                opts: self.default_meas_opts.clone(),
                            },
                        );
                        let id = m.id;
                        tab.markups.push(m);
                        tab.select_only(id);
                        self.show_toast(format!(
                            "Conteo automático creado: {subject} ({n} unidades)"
                        ));
                    }
                }
                UiAction::ApplyHeadersFooters(cfg) => self.transform_pdf(
                    "Aplicando encabezados y pies…",
                    false,
                    ctx,
                    move |tab, _| {
                        apply_headers_footers_in_tab(tab, &cfg)
                            .map(|n| format!("Encabezados y pies aplicados en {n} pág."))
                    },
                ),
                UiAction::RemoveHeadersFooters => {
                    self.transform_pdf("Quitando encabezados y pies…", false, ctx, |tab, _| {
                        remove_headers_footers_in_tab(tab)
                            .map(|n| format!("Encabezados y pies quitados en {n} pág."))
                    })
                }
                UiAction::RunBatchJob(cfg) => self.process_batch(cfg, ctx),
                UiAction::InsertImage {
                    doc_id,
                    page,
                    point,
                    path,
                } => {
                    self.import_image(doc_id, page, point, path, ctx);
                }
                UiAction::AttachPhotoToSelected => {
                    let target = self.tabs.get(self.active_tab).and_then(|tab| {
                        let mark = tab.selected_ids.first().copied()?;
                        tab.editable_selection()
                            .contains(&mark)
                            .then_some((tab.id, mark))
                    });
                    if let Some((doc_id, markup_id)) = target {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("Fotos (PNG/JPG)", &["png", "jpg", "jpeg"])
                            .pick_file()
                        {
                            self.import_photo(doc_id, markup_id, path, ctx);
                        }
                    } else {
                        self.show_toast("Seleccione una marca editable para adjuntar una foto");
                    }
                }
                UiAction::DeleteAttachment {
                    markup_id,
                    attachment_id,
                } => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab)
                        && tab.markups.iter().any(|m| {
                            m.id == markup_id
                                && !tab.is_markup_locked(m)
                                && m.attachments.iter().any(|a| a.id == attachment_id)
                        })
                    {
                        tab.push_undo();
                        if let Some(m) = tab.markups.iter_mut().find(|x| x.id == markup_id) {
                            m.attachments.retain(|a| a.id != attachment_id);
                            m.modified_at = chrono::Utc::now();
                        }
                    }
                }
                UiAction::ConsumeToolSequence { item_id, markup_id } => {
                    if let Some(token) = self.tool_chest.advance_item_sequence(item_id) {
                        if let Some(tab) = self.tabs.get_mut(self.active_tab)
                            && let Some(m) = tab.markups.iter_mut().find(|x| x.id == markup_id)
                        {
                            m.label = token.clone();
                            m.set_text_content(token.clone());
                            fit_callout_text(ctx, m, false);
                            m.modified_at = chrono::Utc::now();
                            tab.mark_edited();
                        }
                        // Keep active_chest_template in sync with the incremented sequence
                        if let Some(ref mut tpl) = self.canvas.active_chest_template
                            && tpl.id == item_id
                            && let Some(ref mut seq) = tpl.sequence
                        {
                            let _ = seq.take_next();
                        }
                        self.show_toast(format!("Secuencia aplicada: {token}"));
                    }
                }
                UiAction::ExportToolSet(set_id) => {
                    if let Some(set) = self.tool_chest.sets.iter().find(|s| s.id == set_id) {
                        let safe_name = format!(
                            "{}.redbeam-tools.json",
                            set.title
                                .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_")
                        );
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("Conjunto RedBeam", &["json"])
                            .set_file_name(&safe_name)
                            .save_file()
                        {
                            match set.export_to_file(&path) {
                                Ok(()) => {
                                    self.show_toast(format!("Conjunto '{}' exportado", set.title))
                                }
                                Err(e) => self.show_toast(e),
                            }
                        }
                    }
                }
                UiAction::ImportToolSet => {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Conjunto RedBeam (.redbeam-tools.json)", &["json"])
                        .pick_file()
                    {
                        match ToolSet::import_from_file(&path) {
                            Ok(set) => {
                                let title = set.title.clone();
                                let cnt = set.items.len();
                                self.tool_chest.sets.push(set);
                                self.tool_chest.save();
                                self.show_toast(format!(
                                    "Conjunto '{title}' importado ({cnt} herramientas)"
                                ));
                            }
                            Err(e) => self.show_toast(e),
                        }
                    }
                }
                UiAction::ApplyRedactions { fill_color } => {
                    self.transform_pdf("Aplicando censura…", true, ctx, move |tab, cancel| {
                        apply_redactions_in_tab_with_cancel(tab, fill_color, || {
                            cancel.load(std::sync::atomic::Ordering::Relaxed)
                        })
                        .map(|r| {
                            format!(
                                "Censura aplicada en {} pág. · {} zonas",
                                r.pages_sanitized, r.redactions_applied
                            )
                        })
                    })
                }
                UiAction::RunColorProcess(cfg) => {
                    self.transform_pdf("Procesando color…", true, ctx, move |tab, cancel| {
                        apply_color_process_in_tab_with_cancel(tab, &cfg, || {
                            cancel.load(std::sync::atomic::Ordering::Relaxed)
                        })
                        .map(|n| format!("Color procesado en {n} pág. · {}", cfg.mode.label_es()))
                    })
                }
                UiAction::RunReduceFileSize(preset) => {
                    self.transform_pdf("Optimizando PDF…", false, ctx, move |tab, cancel| {
                        reduce_pdf_file_size_in_tab_with_cancel(tab, preset, || {
                            cancel.load(std::sync::atomic::Ordering::Relaxed)
                        })
                        .map(|r| {
                            format!(
                                "PDF optimizado · {:.1} KB → {:.1} KB · {} imágenes",
                                r.bytes_before as f64 / 1024.,
                                r.bytes_after as f64 / 1024.,
                                r.images_reencoded
                            )
                        })
                    })
                }
                UiAction::ExportCsv(delim) => self.choose_csv_destination(ctx, delim, None),
                UiAction::ExportListCsv { document, rows } => self.choose_csv_destination(
                    ctx,
                    crate::model::settings::CsvDelimiter::Semicolon,
                    Some((document, rows)),
                ),
                UiAction::ExportMarkupsJson => {
                    if let Some(tab) = self.tabs.get(self.active_tab)
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter("Marcas RedBeam", &["json"])
                            .set_file_name("marcas.redbeam.json")
                            .save_file()
                    {
                        match export_markups_json_file(tab, &path) {
                            Ok(()) => self.show_toast("Marcas exportadas"),
                            Err(e) => self.show_toast(e),
                        }
                    }
                }
                UiAction::ImportMarkupsJson => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab)
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter("Marcas RedBeam", &["json"])
                            .pick_file()
                    {
                        match import_markups_json_file(tab, &path) {
                            Ok(n) => self.show_toast(format!("{n} marcas importadas")),
                            Err(e) => self.show_toast(e),
                        }
                    }
                }
                UiAction::CombinePdfs => {
                    if let Some(paths) = rfd::FileDialog::new()
                        .add_filter("Documentos PDF", &["pdf"])
                        .pick_files()
                    {
                        self.combine_documents(paths, ctx);
                    }
                }
                UiAction::CompareWithPdf => {
                    if !self.tabs.is_empty()
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter("Documento PDF B", &["pdf"])
                            .pick_file()
                    {
                        self.analyze_revision(path, None, ctx);
                    }
                }
                UiAction::ExtractCurrentPage => {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        let pg = tab.active_page_index();
                        let default_name = format!("Pagina_{}_RedBeam.pdf", pg + 1);
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("PDF", &["pdf"])
                            .set_file_name(&default_name)
                            .save_file()
                        {
                            self.extract_document_page(pg, path, ctx);
                        }
                    }
                }
                UiAction::CloseTab(idx) => {
                    if idx == self.active_tab {
                        self.commit_active_edit(ctx);
                    }
                    if let Some(tab) = self.tabs.get(idx) {
                        if tab.dirty {
                            self.modal = Some(ActiveModal::from_request(
                                crate::ui::actions::DialogRequest::ConfirmClose {
                                    tab_idx: Some(idx),
                                },
                                Some(tab),
                            ));
                        } else {
                            self.close_tab_immediate(idx);
                        }
                    }
                }
                UiAction::ForceCloseTab(idx) => {
                    self.close_tab_immediate(idx);
                }
                UiAction::SelectTab(idx) => {
                    if idx < self.tabs.len() && idx != self.active_tab {
                        self.commit_active_edit(ctx);
                        self.reset_canvas_interaction();
                        self.active_tab = idx;
                    }
                }
                UiAction::Undo => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        tab.undo();
                    }
                }
                UiAction::Redo => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        tab.redo();
                    }
                }
                UiAction::CopySelected | UiAction::CutSelected => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        let cut = matches!(action, UiAction::CutSelected);
                        let copied: Vec<_> = tab
                            .selected_markups()
                            .into_iter()
                            .filter(|m| !cut || !tab.is_markup_locked(m))
                            .cloned()
                            .collect();
                        if !copied.is_empty() {
                            self.clipboard = copied;
                            self.paste_count = 0;
                            if cut {
                                tab.delete_selected();
                            }
                        }
                    }
                }
                UiAction::MoveSelection(delta) => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        tab.move_selection(delta);
                    }
                }
                UiAction::PasteClipboard | UiAction::PasteInPlace | UiAction::DuplicateSelected => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        let (copies, page, offset) = match action {
                            UiAction::DuplicateSelected => (
                                tab.selected_markups().into_iter().cloned().collect(),
                                None,
                                18.,
                            ),
                            UiAction::PasteInPlace => {
                                (self.clipboard.clone(), Some(tab.active_page_index()), 0.)
                            }
                            _ => (
                                self.clipboard.clone(),
                                Some(tab.active_page_index()),
                                16. * (self.paste_count + 1) as f64,
                            ),
                        };
                        let total = copies.len();
                        let inserted = tab.insert_copies(copies, page, offset);
                        if inserted > 0 && matches!(action, UiAction::PasteClipboard) {
                            self.paste_count += 1;
                        }
                        if inserted < total {
                            self.show_toast(format!(
                                "Se omitieron {} marcas en capas bloqueadas",
                                total - inserted
                            ));
                        } else if inserted > 0 && matches!(action, UiAction::PasteInPlace) {
                            self.show_toast("Pegado en el mismo lugar (Ctrl+Shift+V)");
                        }
                    }
                }
                UiAction::DeleteSelected => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        tab.delete_selected();
                    }
                }
                UiAction::SelectAllOnPage => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        let pg = tab.active_page_index();
                        tab.selected_ids = tab
                            .markups
                            .iter()
                            .filter(|m| m.page_index == pg && tab.is_layer_visible(&m.layer))
                            .map(|m| m.id)
                            .collect();
                    }
                }
                UiAction::GroupSelected => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        tab.group_selected();
                    }
                }
                UiAction::UngroupSelected => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        tab.ungroup_selected();
                    }
                }
                UiAction::AlignSelected(kind) => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab)
                        && tab.align_selected(kind)
                    {
                        self.show_toast("Marcas alineadas");
                    }
                }
                UiAction::BringToFront => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        tab.bring_selected_to_front();
                    }
                }
                UiAction::SendToBack => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        tab.send_selected_to_back();
                    }
                }
                UiAction::SnapSelectedToContent => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        let page_idx = tab.active_page_index();
                        let radius_pt = (20.0 / tab.active_camera().zoom.max(0.1)).clamp(8.0, 40.0);
                        if let Some(snap_idx) = self.snap_indices.get(&(tab.id, page_idx)) {
                            let sel = tab.selected_ids.clone();
                            let locked_layers: HashSet<String> = tab
                                .layers
                                .iter()
                                .filter(|l| l.locked)
                                .map(|l| l.name.clone())
                                .collect();
                            let mut total_snapped = 0usize;
                            let mut any_snap = false;
                            for m in &tab.markups {
                                if sel.contains(&m.id)
                                    && m.page_index == page_idx
                                    && !m.locked
                                    && !locked_layers.contains(&m.layer)
                                {
                                    let mut clone = m.clone();
                                    let count = snap_markup_points_to_index(
                                        &mut clone, snap_idx, radius_pt,
                                    );
                                    if count > 0 {
                                        any_snap = true;
                                        total_snapped += count;
                                    }
                                }
                            }
                            if any_snap {
                                tab.push_undo();
                                for m in &mut tab.markups {
                                    if sel.contains(&m.id)
                                        && m.page_index == page_idx
                                        && !m.locked
                                        && !locked_layers.contains(&m.layer)
                                    {
                                        snap_markup_points_to_index(m, snap_idx, radius_pt);
                                    }
                                }
                                self.show_toast(format!(
                                    "{total_snapped} punto(s) ajustado(s) a esquinas del plano"
                                ));
                            } else {
                                self.show_toast("No hay esquinas cercanas dentro del rango");
                            }
                        } else {
                            self.show_toast("Sin índice vectorial en esta página");
                        }
                    }
                }
                UiAction::ToggleLockSelected => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        let message = match tab.toggle_selection_lock() {
                            Some(true) => "Selección bloqueada",
                            Some(false) => "Selección desbloqueada",
                            None => "La capa está bloqueada",
                        };
                        self.show_toast(message);
                    }
                }
                UiAction::ShowMarkupProperties => {
                    self.panels.right_open = true;
                    self.right_tab = RightPanelTab::Properties;
                }
                UiAction::SetTool(tool) => {
                    self.active_tool = tool;
                    self.active_chest_item = None;
                    self.canvas.active_chest_template = None;
                    self.canvas.creation = None;
                    if tool.is_measurement() || tool == ActiveTool::Calibrate {
                        self.panels.right_open = true;
                        self.right_tab = RightPanelTab::Measurements;
                    }
                }
                UiAction::ActivateToolChestItem(item) => {
                    if item.properties_mode {
                        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                            apply_tool_item_to_selection(tab, &item.style);
                        }
                    } else {
                        self.active_tool = item.tool;
                        self.active_chest_item = Some(item.id);
                        self.default_style = item.style.clone();
                        if let Some(opts) = &item.measurement_opts {
                            self.default_meas_opts = opts.clone();
                        }
                        self.canvas.active_chest_template = Some(item.clone());
                        self.canvas.creation = None;
                        self.tool_chest.push_recent(item);
                    }
                }
                UiAction::AddSelectedToToolChest => {
                    if let Some(tab) = self.tabs.get(self.active_tab)
                        && let Some(first) = tab.selected_markups().first()
                    {
                        let item = crate::model::tool_chest::ToolChestItem::from_markup(first);
                        self.tool_chest.add_to_my_tools(item);
                        self.show_toast("Agregado a Mis herramientas");
                    }
                }
                UiAction::SetCurrentStyleAsDefault => {
                    if let Some(tab) = self.tabs.get(self.active_tab)
                        && let Some(first) = tab.selected_markups().first()
                    {
                        self.default_style = first.style.clone();
                        if let Some(o) = first.measurement_opts() {
                            self.default_meas_opts = o.clone();
                        }
                        self.show_toast("Estilo guardado como predeterminado");
                    }
                }
                UiAction::MarkupsStyleChanged => {}
                UiAction::FitPage => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        tab.active_camera_mut().fit_page = true;
                    }
                }
                UiAction::FitWidth => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        let vw = self.canvas.last_viewport_size.0.max(100.0);
                        if let Some(p) = tab.active_page() {
                            let z = ((vw - 40.0) / p.width_pt.max(1.0)).clamp(0.05, 8.0);
                            let is_sec = tab.active_pane_secondary;
                            tab.active_camera_mut().fit_page = false;
                            self.canvas
                                .glide_to(is_sec, z, Point2::new(-20.0 / z, -12.0 / z));
                        }
                    }
                }
                UiAction::Zoom100 => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        let (vw, vh) = self.canvas.last_viewport_size;
                        let is_sec = tab.active_pane_secondary;
                        let cam = tab.active_camera_mut();
                        let center = Point2::new(
                            cam.pan.x + (vw * 0.5) / cam.zoom.max(0.05),
                            cam.pan.y + (vh * 0.5) / cam.zoom.max(0.05),
                        );
                        cam.fit_page = false;
                        let pan = Point2::new(center.x - vw * 0.5, center.y - vh * 0.5);
                        self.canvas.glide_to(is_sec, 1.0, pan);
                    }
                }
                UiAction::ZoomStep(factor) => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        let (vw, vh) = self.canvas.last_viewport_size;
                        let is_sec = tab.active_pane_secondary;
                        let cam = tab.active_camera_mut();
                        let center = Point2::new(
                            cam.pan.x + (vw * 0.5) / cam.zoom.max(0.05),
                            cam.pan.y + (vh * 0.5) / cam.zoom.max(0.05),
                        );
                        let nz = (cam.zoom * factor).clamp(0.05, 16.0);
                        cam.fit_page = false;
                        let pan =
                            Point2::new(center.x - (vw * 0.5) / nz, center.y - (vh * 0.5) / nz);
                        self.canvas.glide_to(is_sec, nz, pan);
                    }
                }
                UiAction::VisibleThumbnails(doc, range) => self.request_thumbnails(doc, range),
                UiAction::ToggleFocusMode => self.focus_mode = !self.focus_mode,
                UiAction::GoToPage(idx) => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab)
                        && idx < tab.pages.len()
                    {
                        let cam = tab.active_camera_mut();
                        cam.page_index = idx;
                        cam.fit_page = true;
                        let doc_id = tab.id;
                        self.ensure_page_requested(doc_id, idx);
                    }
                }
                UiAction::JumpToMarkup(id) | UiAction::JumpToSearchMarkup(id) => {
                    let from_search = matches!(action, UiAction::JumpToSearchMarkup(_));
                    if let Some(tab) = self.tabs.get_mut(self.active_tab)
                        && let Some(m) = tab.markups.iter().find(|x| x.id == id).cloned()
                    {
                        let b = crate::geometry::hit_test::markup_bounds(&m);
                        tab.select_only(id);
                        tab.jump_to_rect(m.page_index, b, self.canvas.last_viewport_size);
                        let doc_id = tab.id;
                        self.ensure_page_requested(doc_id, m.page_index);
                        self.panels.right_open = true;
                        if !from_search {
                            self.right_tab = RightPanelTab::Properties;
                        }
                    }
                }
                UiAction::LocateTextMarkup(id) => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        self.canvas.commit_inline_edit(tab, ctx);
                        if let Some(page) =
                            locate_text_markup(tab, id, self.canvas.last_viewport_size)
                        {
                            let doc = tab.id;
                            self.canvas.creation = None;
                            self.canvas.drag = None;
                            self.canvas.smooth_zoom = None;
                            self.ensure_page_requested(doc, page);
                            ctx.request_repaint();
                        }
                    }
                }
                UiAction::JumpToPageText(page_idx) => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab)
                        && page_idx < tab.pages.len()
                    {
                        let cam = tab.active_camera_mut();
                        cam.page_index = page_idx;
                        cam.fit_page = true;
                        let doc_id = tab.id;
                        self.ensure_page_requested(doc_id, page_idx);
                    }
                }
                UiAction::ToggleSplitVertical => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        tab.split_mode = if tab.split_mode == SplitViewMode::Vertical {
                            SplitViewMode::None
                        } else {
                            tab.secondary_camera = tab.camera.clone();
                            SplitViewMode::Vertical
                        };
                    }
                }
                UiAction::ToggleSplitHorizontal => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        tab.split_mode = if tab.split_mode == SplitViewMode::Horizontal {
                            SplitViewMode::None
                        } else {
                            tab.secondary_camera = tab.camera.clone();
                            SplitViewMode::Horizontal
                        };
                    }
                }
                UiAction::ToggleSyncSplitViews => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        tab.sync_split_views = !tab.sync_split_views;
                        if tab.sync_split_views {
                            tab.secondary_camera.zoom = tab.camera.zoom;
                            tab.secondary_camera.pan = tab.camera.pan;
                            tab.secondary_camera.fit_page = tab.camera.fit_page
                                && tab.secondary_camera.page_index == tab.camera.page_index;
                            self.show_toast("Vistas divididas sincronizadas");
                        } else {
                            self.show_toast("Sincronización de vistas desactivada");
                        }
                    }
                }
                UiAction::SetSplitNone => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        tab.split_mode = SplitViewMode::None;
                    }
                }
                UiAction::RotatePage(pg, delta) => self.rotate_document_page(pg, delta, ctx),
                UiAction::InsertBlankPage(at) => {
                    let inserted = if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        let doc_id = tab.id;
                        let (w, h) = tab
                            .active_page()
                            .map(|p| (p.width_pt, p.height_pt))
                            .unwrap_or((841.0 * PT_PER_MM, 594.0 * PT_PER_MM));
                        match insert_blank_page_in_doc(tab, at, w, h) {
                            Ok(()) => {
                                let idx = at.min(tab.pages.len().saturating_sub(1));
                                tab.active_camera_mut().page_index = idx;
                                tab.active_camera_mut().fit_page = true;
                                Ok((doc_id, idx))
                            }
                            Err(e) => Err(e),
                        }
                    } else {
                        continue;
                    };
                    match inserted {
                        Ok((doc_id, idx)) => {
                            self.reload_doc_render_cache(doc_id);
                            self.ensure_page_requested(doc_id, idx);
                        }
                        Err(e) => self.show_toast(e),
                    }
                }
                UiAction::DeletePage(pg) => self.delete_document_page(pg, ctx),
                UiAction::RenamePageLabel { page_index, label } => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab)
                        && let Some(p) = tab.pages.get_mut(page_index)
                    {
                        let trimmed = label.trim().to_string();
                        p.label = if trimmed.is_empty() {
                            None
                        } else {
                            Some(trimmed.clone())
                        };
                        tab.mark_edited();
                        let msg = if trimmed.is_empty() {
                            format!("Etiqueta de página {} restaurada", page_index + 1)
                        } else {
                            format!("Lámina {} etiquetada: {trimmed}", page_index + 1)
                        };
                        self.show_toast(msg);
                    }
                }
                UiAction::FollowHyperlink(target) => match target {
                    crate::model::markup::HyperlinkTarget::Page { page_index } => {
                        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                            let max_idx = tab.pages.len().saturating_sub(1);
                            let dest = page_index.min(max_idx);
                            let lbl = tab.page_display_label(dest);
                            let doc_id = tab.id;
                            tab.active_camera_mut().page_index = dest;
                            tab.active_camera_mut().fit_page = true;
                            self.ensure_page_requested(doc_id, dest);
                            self.show_toast(format!("Hipervínculo → {lbl}"));
                        }
                    }
                    crate::model::markup::HyperlinkTarget::Url(url) => {
                        let trimmed = url.trim();
                        let valid_scheme =
                            trimmed.starts_with("https://") || trimmed.starts_with("http://");
                        let has_bad_chars = trimmed.chars().any(|c| {
                            matches!(c, '"' | '&' | '|' | ';' | '<' | '>' | '^' | '\n' | '\r')
                        });
                        if valid_scheme && !has_bad_chars {
                            #[cfg(target_os = "windows")]
                            let res = std::process::Command::new("cmd")
                                .args(["/C", "start", "", trimmed])
                                .spawn();
                            #[cfg(not(target_os = "windows"))]
                            let res = std::process::Command::new("xdg-open").arg(trimmed).spawn();
                            match res {
                                Ok(_) => self.show_toast(format!("Abriendo URL: {trimmed}")),
                                Err(e) => self.show_toast(format!("No se pudo abrir URL: {e}")),
                            }
                        } else {
                            self.show_toast("URL inválida: debe comenzar con http:// o https://");
                        }
                    }
                },
                UiAction::DeleteSpace(space_id) => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        tab.push_undo();
                        tab.spaces.retain(|s| s.id != space_id);
                        for sp in &mut tab.spaces {
                            if sp.parent_id == Some(space_id) {
                                sp.parent_id = None;
                            }
                        }
                    }
                }
                UiAction::ToggleHighlightSpaces => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        tab.highlight_spaces = !tab.highlight_spaces;
                    }
                }
                UiAction::ApplyPageScale { scale, apply_all } => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        tab.push_undo();
                        if apply_all {
                            for p in &mut tab.pages {
                                p.scale = scale.clone();
                            }
                        } else {
                            let idx = tab.active_page_index();
                            if let Some(p) = tab.pages.get_mut(idx) {
                                p.scale = scale.clone();
                            }
                        }
                        self.show_toast(format!("Escala aplicada: {}", scale.label()));
                    }
                }
                UiAction::ApplyScaleToRange { scale, pages } => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        tab.push_undo();
                        let mut applied = 0usize;
                        for idx in pages {
                            if let Some(p) = tab.pages.get_mut(idx) {
                                p.scale = scale.clone();
                                applied += 1;
                            }
                        }
                        self.show_toast(format!(
                            "Escala {} aplicada a {applied} página(s)",
                            scale.label()
                        ));
                    }
                }
                UiAction::SaveViewportEdit { id, name, scale } => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        tab.push_undo();
                        for p in &mut tab.pages {
                            if let Some(vp) = p.viewports.iter_mut().find(|v| v.id == id) {
                                vp.name = name.clone();
                                vp.scale = scale.clone();
                                break;
                            }
                        }
                        self.show_toast("Viewport actualizado");
                    }
                }
                UiAction::CaptureSnapshot(rect_pt) => {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        let pg = tab.active_page_index();
                        let render_bytes = flatten_pdf_to_bytes(tab)
                            .unwrap_or_else(|_| strip_annots_for_render(&tab.raw_pdf_bytes));
                        let max_dim = rect_pt.width().max(rect_pt.height()).max(1.0);
                        let scale = 2.5_f64.min(1800.0 / max_dim);
                        let out_w =
                            ((rect_pt.width() * scale).round() as u32).clamp(32, 1800) as u16;
                        let out_h =
                            ((rect_pt.height() * scale).round() as u32).clamp(32, 1800) as u16;
                        match render_tile_rgba(
                            &render_bytes,
                            pg,
                            rect_pt,
                            out_w,
                            out_h,
                            &default_interpreter_settings(),
                            &hayro::RenderSettings::default(),
                        ) {
                            Ok(img) => {
                                let mut straight = Vec::with_capacity(img.premul_rgba.len());
                                for px in img.premul_rgba.as_chunks::<4>().0 {
                                    let a = px[3];
                                    if a == 0 {
                                        straight.extend_from_slice(&[0, 0, 0, 0]);
                                    } else if a == 255 {
                                        straight.extend_from_slice(px);
                                    } else {
                                        let af = a as u32;
                                        straight.push(((px[0] as u32 * 255) / af).min(255) as u8);
                                        straight.push(((px[1] as u32 * 255) / af).min(255) as u8);
                                        straight.push(((px[2] as u32 * 255) / af).min(255) as u8);
                                        straight.push(a);
                                    }
                                }
                                ctx.copy_image(ColorImage::from_rgba_unmultiplied(
                                    [img.width, img.height],
                                    &straight,
                                ));
                                if let Some(rgba_img) = image::RgbaImage::from_raw(
                                    img.width as u32,
                                    img.height as u32,
                                    straight,
                                ) {
                                    let mut png_bytes = Vec::new();
                                    let mut cursor = std::io::Cursor::new(&mut png_bytes);
                                    if image::DynamicImage::ImageRgba8(rgba_img)
                                        .write_to(&mut cursor, image::ImageFormat::Png)
                                        .is_ok()
                                    {
                                        let snap_m = Markup::new(
                                            pg,
                                            "Instantánea",
                                            &self.settings.author_name,
                                            self.default_style.clone(),
                                            MarkupKind::Image {
                                                rect: rect_pt,
                                                png_b64: crate::pdf::base64_encode(&png_bytes)
                                                    .into(),
                                                caption: "Instantánea".to_string(),
                                            },
                                        );
                                        self.clipboard = vec![snap_m];
                                    }
                                }
                                self.show_toast(
                                    "Instantánea copiada al portapapeles (Ctrl+V para pegar)",
                                );
                            }
                            Err(e) => self.show_toast(e),
                        }
                    }
                }
                UiAction::StartTwoPointCalibration => {
                    self.active_tool = ActiveTool::Calibrate;
                    self.canvas.creation = None;
                    self.show_toast("Haga clic en 2 puntos de una cota conocida del plano");
                }
                UiAction::OpenDialog(req) => {
                    let tab_ref = self.tabs.get(self.active_tab);
                    self.modal = Some(ActiveModal::from_request(req, tab_ref));
                }
                UiAction::SetTheme(mode) => {
                    self.settings.theme = mode;
                    self.settings.save();
                    self.theme = RedBimTheme::from_mode(mode);
                    self.theme.apply(ctx);
                }
                UiAction::InsertLegendOnCurrentPage(pos) => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        let pg = tab.active_page_index();
                        tab.push_undo();
                        let m = Markup::new(
                            pg,
                            "Leyenda de cubicación",
                            &self.settings.author_name,
                            MarkupStyle {
                                stroke_color: [37, 99, 235, 255],
                                ..Default::default()
                            },
                            MarkupKind::Legend {
                                pos,
                                title: "Resumen de Mediciones (Chile)".to_string(),
                                width_pt: 280.0,
                            },
                        );
                        let id = m.id;
                        tab.markups.push(m);
                        tab.select_only(id);
                    }
                }
                UiAction::CreateCutoutForMarkup(id) => {
                    self.canvas.active_cutout_target = Some(id);
                    self.active_tool = ActiveTool::CutoutPoly;
                    self.canvas.creation = None;
                    self.show_toast("Dibuje el polígono de descuento (doble clic para cerrar)");
                }
                UiAction::DeleteViewport(vp_id) => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        tab.push_undo();
                        let idx = tab.active_page_index();
                        if let Some(p) = tab.pages.get_mut(idx) {
                            p.viewports.retain(|v| v.id != vp_id);
                        }
                    }
                }
                UiAction::ChangeSelectedStatus(st) => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        let ids = tab.editable_selection();
                        if tab
                            .markups
                            .iter()
                            .any(|m| ids.contains(&m.id) && m.status != st)
                        {
                            tab.push_undo();
                            for m in &mut tab.markups {
                                if ids.contains(&m.id) && m.status != st {
                                    m.status = st;
                                    m.modified_at = chrono::Utc::now();
                                }
                            }
                        }
                    }
                }
                UiAction::StartInlineEdit(id) => {
                    if let Some(tab) = self.tabs.get(self.active_tab)
                        && let Some(m) = tab.markups.iter().find(|x| x.id == id)
                        && !tab.is_markup_locked(m)
                    {
                        let txt = m
                            .text_content()
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| m.comment.clone());
                        self.canvas.inline_edit = Some(InlineTextEdit::new(id, txt));
                    }
                }
                UiAction::RequestRedrawTextures => {}
                UiAction::ShowToast(msg) => self.show_toast(msg),
                UiAction::CheckForUpdates => self.updates.open(ctx),
                UiAction::ExitApp => {
                    self.commit_active_edit(ctx);
                    if self.tabs.iter().any(|t| t.dirty) {
                        self.modal = Some(ActiveModal::from_request(
                            crate::ui::actions::DialogRequest::ConfirmClose { tab_idx: None },
                            self.tabs.get(self.active_tab),
                        ));
                    } else {
                        self.force_close_allowed = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                UiAction::ForceExitApp => {
                    if let Some(recovery) = &mut self.recovery {
                        recovery.discard_all();
                    }
                    self.force_close_allowed = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }
}
