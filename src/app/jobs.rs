//! Serialized document operations. Workers own their inputs, UI mutations happen on completion.
use super::*;
use crate::pdf::batch::run_batch_job;
use crate::pdf::compare::compare_pdf_pages;
use crate::pdf::overlay::{OverlayConfig, overlay_pdf_pages};
use crate::pdf::visual_search::run_visual_search_on_page;
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) struct PdfJob {
    label: &'static str,
    receive: std::sync::mpsc::Receiver<Result<PdfJobResult, String>>,
    cancel: Option<Arc<AtomicBool>>,
}

enum PdfJobResult {
    Recovered(Box<DocumentTab>),
    Recognized(Uuid, u64, Vec<(usize, String)>),
    Saved {
        doc_id: Uuid,
        path: PathBuf,
        bytes: Vec<u8>,
        remember_destination: bool,
    },
    Exported,
    CsvExported(usize),
    Flattened {
        doc_id: Uuid,
        bytes: Arc<Vec<u8>>,
        remaining: Vec<Markup>,
        count: usize,
        recoverable: bool,
    },
    PageRotated {
        doc_id: Uuid,
        page_index: usize,
        rotated: RotatedPdfPage,
    },
    PageDeleted {
        doc_id: Uuid,
        page_index: usize,
        bytes: Arc<Vec<u8>>,
    },
    PageExtracted {
        page_index: usize,
    },
    Combined(Box<DocumentTab>),
    Opened(Box<DocumentTab>),
    Derived(Box<DocumentTab>, String),
    VisualMatches(Uuid, crate::pdf::visual_search::VisualSearchResult),
    Batch(crate::pdf::batch::BatchJobReport),
    Transformed {
        doc_id: Uuid,
        snapshot: Box<DocumentTab>,
        clear_history: bool,
        message: String,
    },
    PhotoReady {
        doc_id: Uuid,
        markup_id: Uuid,
        photo: MarkupAttachment,
    },
    ImageReady {
        doc_id: Uuid,
        markup: Box<Markup>,
    },
}

pub(super) type OverlayOptions = (
    [u8; 3],
    [u8; 3],
    crate::pdf::overlay::OverlayAlignmentMode,
    bool,
);

impl RedBimApp {
    pub(super) fn restore_pdf(&mut self, path: PathBuf, title: String, ctx: &egui::Context) {
        self.start_pdf_job("Recuperando copia…", ctx, move || {
            let mut tab = open_pdf_file(&path)?;
            tab.file_path = None;
            tab.title = format!("Recuperado - {title}");
            tab.mark_edited();
            Ok(PdfJobResult::Recovered(Box::new(tab)))
        });
    }

    pub(super) fn run_ocr(&mut self, all_pages: bool, ctx: &egui::Context) {
        if self.pdf_job.is_some() {
            return;
        }
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let (id, revision, raw) = (tab.id, tab.render_revision, tab.raw_pdf_bytes.clone());
        let page = tab.active_page_index();
        let pages = if all_pages {
            0..tab.pages.len()
        } else {
            page..page + 1
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let token = cancel.clone();
        self.start_pdf_job("Reconociendo texto localmente…", ctx, move || {
            ocr::recognize(raw, pages, &token)
                .map(|text| PdfJobResult::Recognized(id, revision, text))
        });
        if let Some(job) = &mut self.pdf_job {
            job.cancel = Some(cancel);
        }
    }

    pub(super) fn draw_pdf_job(&self, ctx: &egui::Context) {
        let Some(job) = &self.pdf_job else { return };
        let cancelled = job
            .cancel
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Relaxed));
        egui::Modal::new(egui::Id::unique("pdf-operation")).show(ctx, |ui| {
            ui.set_min_width(240.0);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.strong(if cancelled {
                    "Cancelando…"
                } else {
                    job.label
                });
            });
            if let Some(token) = &job.cancel {
                ui.add_space(8.0);
                if cancelled {
                    ui.label("Deteniendo el procesamiento del PDF…");
                } else if ui.button("Cancelar").on_hover_text("Esc").clicked()
                    || ctx.input_mut(|input| {
                        input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
                    })
                {
                    token.store(true, Ordering::Relaxed);
                    ctx.request_repaint();
                }
            }
        });
    }

    pub(super) fn transform_pdf(
        &mut self,
        label: &'static str,
        clear_history: bool,
        ctx: &egui::Context,
        work: impl FnOnce(&mut DocumentTab, &AtomicBool) -> Result<String, String> + Send + 'static,
    ) {
        if self.pdf_job.is_some() {
            return;
        }
        self.commit_active_edit(ctx);
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let doc_id = tab.id;
        let mut snapshot = tab.pdf_operation_snapshot(None);
        let cancel = Arc::new(AtomicBool::new(false));
        let token = Arc::clone(&cancel);
        self.start_pdf_job(label, ctx, move || {
            let message = work(&mut snapshot, &token)?;
            Ok(PdfJobResult::Transformed {
                doc_id,
                snapshot: Box::new(snapshot),
                clear_history,
                message,
            })
        });
        if let Some(job) = &mut self.pdf_job {
            job.cancel = Some(cancel);
        }
    }

    pub(super) fn import_image(
        &mut self,
        doc_id: Uuid,
        page: usize,
        point: Point2,
        path: PathBuf,
        ctx: &egui::Context,
    ) {
        let style = self.default_style.clone();
        let author = self.settings.author_name.clone();
        self.start_pdf_job("Importando imagen…", ctx, move || {
            let bytes =
                std::fs::read(&path).map_err(|e| format!("No se pudo leer la imagen: {e}"))?;
            let reader = image::ImageReader::new(std::io::Cursor::new(&bytes))
                .with_guessed_format()
                .map_err(|e| format!("Imagen no válida: {e}"))?;
            let (w, h) = reader
                .into_dimensions()
                .map_err(|e| format!("Imagen no válida: {e}"))?;
            let height = (220.0 * f64::from(h) / f64::from(w.max(1))).clamp(32.0, 360.0);
            let markup = Markup::new(
                page,
                "Imagen",
                author,
                style,
                MarkupKind::Image {
                    rect: crate::geometry::math::Rect2::from_xywh(point.x, point.y, 220., height),
                    png_b64: crate::pdf::base64_encode(&bytes).into(),
                    caption: path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or("Imagen")
                        .into(),
                },
            );
            Ok(PdfJobResult::ImageReady {
                doc_id,
                markup: Box::new(markup),
            })
        });
    }

    pub(super) fn import_photo(
        &mut self,
        doc_id: Uuid,
        markup_id: Uuid,
        path: PathBuf,
        ctx: &egui::Context,
    ) {
        self.start_pdf_job("Preparando foto…", ctx, move || {
            let bytes =
                std::fs::read(&path).map_err(|e| format!("No se pudo leer la foto: {e}"))?;
            let caption = path
                .file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or("Foto terreno");
            let photo = MarkupAttachment::from_image_bytes(caption, &bytes)?;
            Ok(PdfJobResult::PhotoReady {
                doc_id,
                markup_id,
                photo,
            })
        });
    }

    pub(super) fn process_batch(
        &mut self,
        cfg: crate::pdf::batch::BatchJobConfig,
        ctx: &egui::Context,
    ) {
        self.start_pdf_job("Procesando lote…", ctx, move || {
            run_batch_job(&cfg).map(PdfJobResult::Batch)
        });
    }

    pub(super) fn search_region(
        &mut self,
        rect: crate::geometry::math::Rect2,
        ctx: &egui::Context,
    ) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let index = tab.active_page_index();
        let Some(page) = tab.pages.get(index) else {
            return;
        };
        let (id, raw, w, h) = (
            tab.id,
            tab.raw_pdf_bytes.clone(),
            page.width_pt,
            page.height_pt,
        );
        self.start_pdf_job("Buscando símbolos…", ctx, move || {
            run_visual_search_on_page(&raw, index, w, h, rect, 0.58, true)
                .map(|matches| PdfJobResult::VisualMatches(id, matches))
        });
    }

    pub(super) fn analyze_revision(
        &mut self,
        path: PathBuf,
        overlay: Option<OverlayOptions>,
        ctx: &egui::Context,
    ) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let (a, page) = (tab.raw_pdf_bytes.clone(), tab.active_page_index());
        let label = if overlay.is_some() {
            "Superponiendo planos…"
        } else {
            "Comparando planos…"
        };
        self.start_pdf_job(label, ctx, move || {
            let b = std::fs::read(path).map_err(|e| format!("No se pudo leer PDF B: {e}"))?;
            let matching_page = || {
                lopdf::Document::load_mem(&b)
                    .map(|doc| page.min(doc.get_pages().len().saturating_sub(1)))
                    .unwrap_or(0)
            };
            let (tab, message) = if let Some((color_a, color_b, alignment, all)) = overlay {
                let cfg = OverlayConfig {
                    color_a,
                    color_b,
                    alignment,
                    max_side_px: 1800,
                    page_pairs: if all {
                        vec![]
                    } else {
                        vec![(page, matching_page())]
                    },
                };
                let (tab, report) = overlay_pdf_pages(&a, &b, &cfg)?;
                (
                    tab,
                    format!(
                        "Superposición de {} pág. · Coincidencia {:.0}%",
                        report.pages_overlaid,
                        report.overlap_ratio * 100.0
                    ),
                )
            } else {
                let (tab, report) = compare_pdf_pages(&a, page, &b, matching_page(), 1800)?;
                (
                    tab,
                    format!(
                        "Comparación completada · {} regiones con cambios",
                        report.diff_regions_count
                    ),
                )
            };
            Ok(PdfJobResult::Derived(Box::new(tab), message))
        });
    }

    pub fn open_files(&mut self, paths: impl IntoIterator<Item = PathBuf>, ctx: &egui::Context) {
        self.pending_files.extend(paths);
        self.start_next_open(ctx);
    }

    fn start_next_open(&mut self, ctx: &egui::Context) {
        while self.pdf_job.is_none() {
            let Some(path) = self.pending_files.pop_front() else {
                break;
            };
            self.start_pdf_job("Abriendo plano…", ctx, move || {
                open_pdf_file(&path).map(Box::new).map(PdfJobResult::Opened)
            });
        }
    }

    fn start_pdf_job(
        &mut self,
        label: &'static str,
        ctx: &egui::Context,
        work: impl FnOnce() -> Result<PdfJobResult, String> + Send + 'static,
    ) {
        if self.pdf_job.is_some() {
            return;
        }
        let (send, receive) = std::sync::mpsc::channel();
        let repaint = ctx.clone();
        match std::thread::Builder::new()
            .name("redbim-pdf-operation".into())
            .spawn(move || {
                // Always wake the UI, even if a PDF decoder panics.
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
                    .unwrap_or_else(|_| Err("La operación PDF se interrumpió.".into()));
                let _ = send.send(result);
                repaint.request_repaint();
            }) {
            Ok(_) => {
                self.pdf_job = Some(PdfJob {
                    label,
                    receive,
                    cancel: None,
                });
                ctx.request_repaint();
            }
            Err(error) => self.show_toast(format!("No se pudo iniciar la operación PDF: {error}")),
        }
    }

    pub fn save_document_to(
        &mut self,
        path: PathBuf,
        remember_destination: bool,
        ctx: &egui::Context,
    ) {
        if self.pdf_job.is_some() {
            return;
        }
        self.commit_active_edit(ctx);
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let doc_id = tab.id;
        let snapshot = tab.pdf_operation_snapshot(None);
        self.start_pdf_job("Guardando PDF…", ctx, move || {
            let bytes = save_pdf_file(&snapshot, &path)?;
            Ok(PdfJobResult::Saved {
                doc_id,
                path,
                bytes,
                remember_destination,
            })
        });
    }

    pub(super) fn export_csv_to(
        &mut self,
        path: PathBuf,
        delimiter: crate::model::settings::CsvDelimiter,
        view: Option<(Uuid, Vec<Uuid>)>,
        ctx: &egui::Context,
    ) {
        if self.pdf_job.is_some() {
            return;
        }
        self.commit_active_edit(ctx);
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        if view
            .as_ref()
            .is_some_and(|(id, rows)| *id != tab.id || rows.is_empty())
        {
            self.show_toast("Vuelve a seleccionar la vista que quieres exportar");
            return;
        }
        let Some(snapshot) = tab.csv_snapshot(view.as_ref().map(|(_, ids)| ids.as_slice())) else {
            self.show_toast("Cambió la lista de marcas. Vuelve a exportar.");
            return;
        };
        self.start_pdf_job("Exportando marcas…", ctx, move || {
            export_markups_csv_file(&snapshot, &path, delimiter)?;
            Ok(PdfJobResult::CsvExported(snapshot.markups.len()))
        });
    }

    pub fn export_flattened_to(&mut self, path: PathBuf, ctx: &egui::Context) {
        if self.pdf_job.is_some() {
            return;
        }
        self.commit_active_edit(ctx);
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let snapshot = tab.pdf_operation_snapshot(None);
        self.start_pdf_job("Exportando PDF aplanado…", ctx, move || {
            flatten_pdf_file(&snapshot, &path)?;
            Ok(PdfJobResult::Exported)
        });
    }

    pub fn flatten_document(&mut self, recoverable: bool, ctx: &egui::Context) {
        if self.pdf_job.is_some() {
            return;
        }
        self.commit_active_edit(ctx);
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let doc_id = tab.id;
        let mut snapshot = tab.pdf_operation_snapshot(None);
        self.start_pdf_job("Aplanando marcas…", ctx, move || {
            let count = flatten_in_place_in_tab(&mut snapshot, recoverable)?;
            Ok(PdfJobResult::Flattened {
                doc_id,
                bytes: snapshot.raw_pdf_bytes,
                remaining: snapshot.markups,
                count,
                recoverable,
            })
        });
    }

    pub fn combine_documents(&mut self, paths: Vec<PathBuf>, ctx: &egui::Context) {
        if self.pdf_job.is_some() {
            return;
        }
        if paths.len() < 2 {
            self.show_toast("Seleccione al menos 2 archivos PDF para combinar");
            return;
        }
        self.commit_active_edit(ctx);
        self.start_pdf_job("Combinando planos…", ctx, move || {
            let bytes = combine_pdf_files(&paths)?;
            let tab = open_pdf_from_bytes("Combinado_RedBeam.pdf", None, bytes)?;
            Ok(PdfJobResult::Combined(Box::new(tab)))
        });
    }

    pub fn rotate_document_page(&mut self, page_index: usize, delta: i32, ctx: &egui::Context) {
        if self.pdf_job.is_some() {
            return;
        }
        self.commit_active_edit(ctx);
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let Some(page) = tab.pages.get(page_index).cloned() else {
            self.show_toast("Página no encontrada");
            return;
        };
        let doc_id = tab.id;
        let raw = Arc::clone(&tab.raw_pdf_bytes);
        self.start_pdf_job("Rotando página…", ctx, move || {
            let rotated = rotate_pdf_page(&raw, &page, page_index, delta)?;
            Ok(PdfJobResult::PageRotated {
                doc_id,
                page_index,
                rotated,
            })
        });
    }

    pub fn delete_document_page(&mut self, page_index: usize, ctx: &egui::Context) {
        if self.pdf_job.is_some() {
            return;
        }
        self.commit_active_edit(ctx);
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let doc_id = tab.id;
        let raw = Arc::clone(&tab.raw_pdf_bytes);
        let page_count = tab.pages.len();
        self.start_pdf_job("Eliminando página…", ctx, move || {
            let bytes = delete_pdf_page(&raw, page_count, page_index)?;
            Ok(PdfJobResult::PageDeleted {
                doc_id,
                page_index,
                bytes,
            })
        });
    }

    pub fn extract_document_page(&mut self, page_index: usize, path: PathBuf, ctx: &egui::Context) {
        if self.pdf_job.is_some() {
            return;
        }
        self.commit_active_edit(ctx);
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let snapshot = tab.pdf_operation_snapshot(Some(page_index));
        self.start_pdf_job("Extrayendo página…", ctx, move || {
            let bytes = extract_pages_to_pdf(&snapshot, &[page_index])?;
            crate::storage::atomic_write_file(&path, &bytes)?;
            Ok(PdfJobResult::PageExtracted { page_index })
        });
    }

    pub(super) fn poll_pdf_job(&mut self, ctx: &egui::Context) {
        use std::sync::mpsc::TryRecvError;

        let Some(job) = &self.pdf_job else { return };
        let result = match job.receive.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("La operación PDF se interrumpió.".into()),
        };
        let cancelled = job
            .cancel
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Relaxed));
        self.pdf_job = None;
        let close_after_save = self.close_after_save.take();
        if cancelled {
            self.show_toast("Operación cancelada");
            self.start_next_open(ctx);
            return;
        }
        match result {
            Ok(PdfJobResult::Recovered(tab)) => {
                if let Some(recovery) = &mut self.recovery {
                    recovery.restored(tab.id);
                }
                self.add_and_activate_tab(*tab, ctx);
                self.show_toast("Copia recuperada · Guardar como para conservarla");
            }
            Ok(PdfJobResult::Recognized(id, revision, pages)) => {
                if let Some(tab) = self
                    .tabs
                    .iter_mut()
                    .find(|t| t.id == id && t.render_revision == revision)
                {
                    let total = pages.len();
                    let count = pages
                        .iter()
                        .filter(|(_, text)| !text.trim().is_empty())
                        .count();
                    tab.ocr_pages.extend(pages);
                    tab.ocr_revision = tab.ocr_revision.wrapping_add(1);
                    self.search.focus = true;
                    self.show_toast(format!(
                        "OCR · texto detectado en {count} de {total} láminas"
                    ));
                }
            }
            Ok(PdfJobResult::Transformed {
                doc_id,
                snapshot,
                clear_history,
                message,
            }) => {
                if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == doc_id)
                    && snapshot.dirty
                {
                    tab.raw_pdf_bytes = snapshot.raw_pdf_bytes;
                    tab.pages = snapshot.pages;
                    tab.markups = snapshot.markups;
                    tab.selected_ids
                        .retain(|id| tab.markups.iter().any(|m| m.id == *id));
                    tab.mark_edited();
                    if clear_history {
                        tab.undo_stack.clear();
                        tab.redo_stack.clear();
                    }
                    let page = tab.active_page_index();
                    self.reload_doc_render_cache(doc_id);
                    self.ensure_page_requested(doc_id, page);
                }
                self.show_toast(message);
            }
            Ok(PdfJobResult::PhotoReady {
                doc_id,
                markup_id,
                photo,
            }) => {
                if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == doc_id)
                    && let Some(index) = tab
                        .markups
                        .iter()
                        .position(|m| m.id == markup_id && !tab.is_markup_locked(m))
                {
                    tab.push_undo();
                    tab.markups[index].attachments.push(photo);
                    tab.markups[index].modified_at = chrono::Utc::now();
                    self.show_toast("Foto adjuntada a la marca");
                }
            }
            Ok(PdfJobResult::ImageReady { doc_id, markup }) => {
                if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == doc_id)
                    && markup.page_index < tab.pages.len()
                {
                    tab.push_undo();
                    let id = markup.id;
                    tab.markups.push(*markup);
                    tab.select_only(id);
                }
            }
            Ok(PdfJobResult::Saved {
                doc_id,
                path,
                bytes,
                remember_destination,
            }) => {
                if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == doc_id) {
                    tab.raw_pdf_bytes = Arc::new(bytes);
                    tab.title = path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Documento.pdf")
                        .to_string();
                    tab.file_path = Some(path.clone());
                    tab.dirty = false;
                    if let Some(recovery) = &mut self.recovery {
                        recovery.forget(doc_id);
                    }
                    if remember_destination && self.interactive {
                        self.settings.push_recent(path);
                    }
                }
                self.show_toast("PDF guardado correctamente");
                if let Some(exit) = close_after_save {
                    if exit {
                        self.execute_actions(ctx, vec![UiAction::SaveAndClose(None)]);
                    } else if let Some(index) = self.tabs.iter().position(|t| t.id == doc_id) {
                        self.close_tab_immediate(index);
                    }
                }
            }
            Ok(PdfJobResult::Exported) => self.show_toast("PDF aplanado exportado correctamente"),
            Ok(PdfJobResult::CsvExported(count)) => {
                self.show_toast(format!("CSV exportado · {count} marcas"))
            }
            Ok(PdfJobResult::Flattened {
                doc_id,
                bytes,
                remaining,
                count,
                recoverable,
            }) => {
                if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == doc_id) {
                    tab.raw_pdf_bytes = bytes;
                    tab.markups = remaining;
                    tab.selected_ids.clear();
                    tab.undo_stack.clear();
                    tab.redo_stack.clear();
                    tab.mark_edited();
                    let page = tab.active_page_index();
                    self.reload_doc_render_cache(doc_id);
                    self.ensure_page_requested(doc_id, page);
                }
                let recovery = if recoverable {
                    " (recuperables con Desaplanar)"
                } else {
                    ""
                };
                self.show_toast(format!(
                    "{count} marca(s) aplanada(s) en el plano{recovery}"
                ));
            }
            Ok(PdfJobResult::PageRotated {
                doc_id,
                page_index,
                rotated,
            }) => {
                if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == doc_id) {
                    apply_rotated_page(tab, page_index, rotated);
                    self.reload_doc_render_cache(doc_id);
                    self.ensure_page_requested(doc_id, page_index);
                    self.show_toast(format!("Página {} rotada", page_index + 1));
                }
            }
            Ok(PdfJobResult::PageDeleted {
                doc_id,
                page_index,
                bytes,
            }) => {
                if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == doc_id) {
                    apply_deleted_page(tab, page_index, bytes);
                    let current = tab.active_page_index();
                    self.reload_doc_render_cache(doc_id);
                    self.ensure_page_requested(doc_id, current);
                    self.show_toast(format!("Página {} eliminada", page_index + 1));
                }
            }
            Ok(PdfJobResult::PageExtracted { page_index }) => {
                self.show_toast(format!("Página {} extraída correctamente", page_index + 1));
            }
            Ok(PdfJobResult::Derived(tab, message)) => {
                self.add_and_activate_tab(*tab, ctx);
                self.show_toast(message);
            }
            Ok(PdfJobResult::VisualMatches(id, result)) => {
                if let Some(tab) = self.tabs.get(self.active_tab).filter(|tab| tab.id == id) {
                    self.modal = Some(ActiveModal::from_request(
                        crate::ui::actions::DialogRequest::VisualSearchResults { result },
                        Some(tab),
                    ));
                }
            }
            Ok(PdfJobResult::Batch(rep)) => {
                let csv_note = if rep.consolidated_csv_path.is_some() {
                    format!(" · CSV consolidado ({} marcas)", rep.total_markups_exported)
                } else {
                    String::new()
                };
                let err_note = if rep.failed_files.is_empty() {
                    String::new()
                } else {
                    format!(" · {} con error", rep.failed_files.len())
                };
                self.show_toast(format!(
                    "Lote completado: {} PDF(s), {} páginas{csv_note}{err_note}",
                    rep.processed_files, rep.total_pages_processed
                ));
            }
            Ok(PdfJobResult::Opened(tab)) => {
                if self.interactive
                    && let Some(path) = &tab.file_path
                {
                    self.settings.push_recent(path.clone());
                }
                self.add_and_activate_tab(*tab, ctx);
            }
            Ok(PdfJobResult::Combined(tab)) => {
                let pages = tab.pages.len();
                self.add_and_activate_tab(*tab, ctx);
                self.show_toast(format!("PDF combinado creado ({pages} páginas)"));
            }
            Err(error) => self.show_toast(error),
        }
        self.start_next_open(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn csv_view_exports_only_ordered_rows_and_rejects_stale_requests() {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = RedBimApp::new(
            &cc,
            LaunchConfig {
                files: vec![],
                demo: true,
                light_theme: false,
                open_measurements_tab: false,
                screenshot_out: Some("unused.png".into()),
            },
        );
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vista.csv");
        let tab = &mut app.tabs[0];
        tab.markups[0].subject = "Última fila".into();
        tab.markups[1].subject = "Excluida".into();
        tab.markups[2].subject = "Primera fila".into();
        let doc = tab.id;
        let ids = vec![tab.markups[2].id, tab.markups[0].id];
        let delim = crate::model::settings::CsvDelimiter::Semicolon;
        for invalid in [
            (Uuid::new_v4(), ids.clone()),
            (doc, vec![Uuid::new_v4()]),
            (doc, vec![]),
        ] {
            app.export_csv_to(path.clone(), delim, Some(invalid), &ctx);
            assert!(app.pdf_job.is_none() && !path.exists());
        }
        app.export_csv_to(path.clone(), delim, Some((doc, ids)), &ctx);
        assert!(app.pdf_job.is_some());
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.pdf_job.is_some() {
            assert!(Instant::now() < deadline);
            app.poll_pdf_job(&ctx);
            std::thread::sleep(Duration::from_millis(2));
        }
        let csv = std::fs::read_to_string(path).unwrap();
        assert!(!csv.contains("Excluida"));
        assert!(csv.find("Primera fila").unwrap() < csv.find("Última fila").unwrap());
        assert!(csv.contains("TOTALES;2 marcas;"));
        assert_eq!(app.tabs[0].markups[1].subject, "Excluida");
    }

    #[test]
    fn save_and_close_waits_for_the_right_tab_and_stops_on_failure() {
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
        let dir = tempfile::tempdir().unwrap();
        let mut other = open_demo_chile_document().unwrap();
        other.file_path = Some(dir.path().join("other.pdf"));
        other.mark_edited();
        let other_id = other.id;
        app.add_and_activate_tab(other, &ctx);
        app.tabs[0].mark_edited();
        app.tabs[0].file_path = Some(dir.path().to_owned());
        let finish = |app: &mut RedBimApp| {
            let deadline = Instant::now() + Duration::from_secs(5);
            while app.pdf_job.is_some() {
                assert!(Instant::now() < deadline);
                app.poll_pdf_job(&ctx);
                std::thread::sleep(Duration::from_millis(3));
            }
        };
        app.execute_actions(&ctx, vec![UiAction::SaveAndClose(Some(0))]);
        finish(&mut app);
        assert_eq!(app.tabs.len(), 2);
        assert!(app.tabs[0].dirty);
        app.tabs[0].file_path = Some(dir.path().join("first.pdf"));
        app.execute_actions(&ctx, vec![UiAction::SaveAndClose(Some(0))]);
        assert_eq!(app.tabs.len(), 2);
        finish(&mut app);
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.tabs[0].id, other_id);
        assert!(open_pdf_file(&dir.path().join("first.pdf")).is_ok());
        app.execute_actions(&ctx, vec![UiAction::SaveAndClose(None)]);
        finish(&mut app);
        assert!(app.force_close_allowed);
        assert!(open_pdf_file(&dir.path().join("other.pdf")).is_ok());
    }

    #[test]
    fn cancelled_transform_keeps_document_and_history() {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = RedBimApp::new(
            &cc,
            LaunchConfig {
                files: vec![],
                demo: true,
                light_theme: false,
                open_measurements_tab: false,
                screenshot_out: Some("unused.png".into()),
            },
        );
        app.tabs[0].push_undo();
        let bytes = Arc::clone(&app.tabs[0].raw_pdf_bytes);
        let markups = app.tabs[0].markups.clone();
        for cancel in [true, false] {
            app.transform_pdf("Procesando…", true, &ctx, |snapshot, _| {
                snapshot.raw_pdf_bytes = Arc::new(create_blank_pdf_bytes(200., 300., 3));
                snapshot.markups.clear();
                snapshot.dirty = true;
                Ok("Procesado".into())
            });
            assert!(Arc::ptr_eq(&bytes, &app.tabs[0].raw_pdf_bytes));
            if cancel {
                app.pdf_job
                    .as_ref()
                    .unwrap()
                    .cancel
                    .as_ref()
                    .unwrap()
                    .store(true, Ordering::Relaxed);
            }
            let deadline = Instant::now() + Duration::from_secs(5);
            while app.pdf_job.is_some() {
                assert!(Instant::now() < deadline);
                app.poll_pdf_job(&ctx);
                std::thread::sleep(Duration::from_millis(2));
            }
            if cancel {
                assert!(Arc::ptr_eq(&bytes, &app.tabs[0].raw_pdf_bytes));
                assert_eq!(app.tabs[0].markups, markups);
                assert_eq!(app.tabs[0].undo_stack.len(), 1);
            } else {
                assert!(!Arc::ptr_eq(&bytes, &app.tabs[0].raw_pdf_bytes));
                assert!(app.tabs[0].markups.is_empty());
                assert!(app.tabs[0].undo_stack.is_empty());
            }
        }
    }

    #[test]
    fn comparing_and_overlaying_create_independent_tabs() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("revision.pdf");
        std::fs::write(&path, create_blank_pdf_bytes(200., 300., 1)).unwrap();
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = RedBimApp::new(
            &cc,
            LaunchConfig {
                files: vec![],
                demo: false,
                light_theme: false,
                open_measurements_tab: false,
                screenshot_out: Some(dir.path().join("unused.png")),
            },
        );
        app.tabs.push(open_pdf_file(&path).unwrap());
        let source = app.tabs[0].id;
        let options = (
            [255, 0, 0],
            [0, 0, 255],
            crate::pdf::overlay::OverlayAlignmentMode::None,
            false,
        );
        for overlay in [None, Some(options)] {
            app.active_tab = 0;
            let count = app.tabs.len();
            app.analyze_revision(path.clone(), overlay, &ctx);
            let deadline = Instant::now() + Duration::from_secs(20);
            assert!(app.pdf_job.is_some());
            while app.pdf_job.is_some() {
                assert!(Instant::now() < deadline);
                app.poll_pdf_job(&ctx);
                std::thread::sleep(Duration::from_millis(5));
            }
            assert_eq!(app.tabs.len(), count + 1, "{:?}", app.toast);
            assert_eq!(app.active_tab, count);
            assert_ne!(app.tabs[count].id, source);
            assert_eq!(app.tabs[0].id, source);
        }
    }

    #[test]
    fn batch_survives_failure_loads_distant_thumbnails_and_roundtrips() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first.pdf");
        let last = dir.path().join("last.pdf");
        std::fs::write(&first, create_blank_pdf_bytes(120., 180., 1)).unwrap();
        std::fs::write(&last, create_blank_pdf_bytes(120., 180., 40)).unwrap();
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = RedBimApp::new(
            &cc,
            LaunchConfig {
                files: vec![first.clone(), dir.path().join("missing.pdf"), last.clone()],
                demo: false,
                light_theme: false,
                open_measurements_tab: true,
                screenshot_out: Some(dir.path().join("unused.png")),
            },
        );
        let deadline = Instant::now() + Duration::from_secs(20);
        let wait = |app: &mut RedBimApp| {
            while app.pdf_job.is_some() {
                assert!(Instant::now() < deadline);
                app.poll_pdf_job(&ctx);
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        assert!(app.tabs.is_empty() && app.pdf_job.is_some());
        wait(&mut app);
        assert_eq!(app.tabs.len(), 2);
        assert_eq!(app.tabs[0].file_path.as_ref(), Some(&first));
        assert_eq!(app.tabs[1].file_path.as_ref(), Some(&last));
        assert!(app.panels.right_open);
        assert_eq!(app.active_tab, 1);
        let doc = app.tabs[1].id;
        app.update_visible_pages();
        app.request_thumbnails(doc, 8..13);
        app.request_thumbnails(doc, 35..40);
        while !app.thumb_textures.contains_key(&(doc, 39)) {
            assert!(Instant::now() < deadline);
            app.process_worker_results(&ctx);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!app.thumb_textures.contains_key(&(doc, 10)));
        assert!(app.requested_thumbs.len() <= 9);
        app.request_thumbnails(doc, 0..3);
        assert!(!app.thumb_textures.contains_key(&(doc, 39)));
        let saved = dir.path().join("saved.pdf");
        app.save_document_to(saved.clone(), false, &ctx);
        wait(&mut app);
        assert_eq!(open_pdf_file(&saved).unwrap().pages.len(), 40);
    }
}
