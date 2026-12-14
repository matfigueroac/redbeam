//! Render requests and texture lifetime for the active document and both panes.
use super::*;

impl RedBimApp {
    pub(super) fn reload_doc_render_cache(&mut self, doc_id: Uuid) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == doc_id) {
            tab.render_revision += 1;
            tab.search_ready = false;
            tab.ocr_pages.clear();
            tab.search_text_by_page.iter_mut().for_each(String::clear);
            let revision = tab.render_revision;
            let source = Arc::clone(&tab.raw_pdf_bytes);
            self.worker.send(RenderCommand::LoadDocument {
                doc_id,
                revision,
                clean_pdf_bytes: Arc::clone(&source),
            });
            self.worker.send(RenderCommand::ExtractSearchText {
                doc_id,
                revision,
                raw_pdf_bytes: source,
                detect_scales: false,
            });
            self.clear_render_cache(doc_id);
        }
    }

    pub(super) fn clear_render_cache(&mut self, doc_id: Uuid) {
        self.base_textures.retain(|(id, _), _| *id != doc_id);
        self.thumb_textures.retain(|(id, _), _| *id != doc_id);
        self.tile_textures.retain(|(id, _, _), _| *id != doc_id);
        self.in_flight_tiles.retain(|(id, _, _), _| *id != doc_id);
        self.snap_indices.retain(|(id, _), _| *id != doc_id);
        self.requested_base.retain(|(id, _)| *id != doc_id);
        self.requested_thumbs.retain(|(id, _)| *id != doc_id);
        self.requested_snaps.retain(|(id, _)| *id != doc_id);
    }

    fn ensure_thumb_requested(&mut self, doc_id: Uuid, page_index: usize) {
        if self.requested_thumbs.insert((doc_id, page_index)) {
            self.worker.send(RenderCommand::RenderThumbnail {
                doc_id,
                page_index,
                max_side_px: 220,
            });
        }
    }

    pub(super) fn ensure_page_requested(&mut self, doc_id: Uuid, page_index: usize) {
        if self.requested_base.insert((doc_id, page_index)) {
            self.generation_counter += 1;
            self.worker.send(RenderCommand::RenderBasePage {
                doc_id,
                page_index,
                max_side_px: 2200,
                generation: self.generation_counter,
            });
        }
        // Prefetch the neighbor's preview, but defer geometry extraction until visible.
        if self.visible_pages.is_some_and(|v| {
            v.document == doc_id && (v.primary == page_index || v.secondary == Some(page_index))
        }) && self.requested_snaps.insert((doc_id, page_index))
        {
            self.worker
                .send(RenderCommand::ExtractSnap { doc_id, page_index });
        }
        self.ensure_thumb_requested(doc_id, page_index);
    }

    pub(super) fn request_thumbnails(&mut self, doc: Uuid, range: std::ops::Range<usize>) {
        let Some(tab) = self.tabs.get(self.active_tab).filter(|t| t.id == doc) else {
            return;
        };
        let end = range.end.saturating_add(2).min(tab.pages.len());
        let window = range.start.saturating_sub(2)..end;
        self.retain_thumbnails(doc, window.clone());
        for page in window {
            self.ensure_thumb_requested(doc, page);
        }
    }

    fn retain_thumbnails(&mut self, doc: Uuid, window: std::ops::Range<usize>) {
        let keep = |&(id, page): &(Uuid, usize)| {
            (id == doc && window.contains(&page))
                || self.visible_pages.is_some_and(|v| v.keep_base(id, page))
        };
        self.requested_thumbs.retain(keep);
        self.thumb_textures.retain(|key, _| keep(key));
    }

    pub(super) fn update_visible_pages(&mut self) {
        let visible = self.tabs.get(self.active_tab).map(|tab| VisiblePages {
            document: tab.id,
            primary: tab.camera.page_index,
            secondary: (tab.split_mode != SplitViewMode::None)
                .then_some(tab.secondary_camera.page_index),
        });
        if visible == self.visible_pages {
            return;
        }
        let switched = self.visible_pages.map(|v| v.document) != visible.map(|v| v.document);
        self.visible_pages = visible;
        self.worker.send(RenderCommand::SetViewport {
            doc_id: visible.map(|pages| pages.document),
            primary: visible.map_or(0, |pages| pages.primary),
            secondary: visible.and_then(|pages| pages.secondary),
        });
        if switched || !self.panels.left_open || self.left_tab != LeftPanelTab::Thumbnails {
            self.retain_thumbnails(Uuid::nil(), 0..0);
        }
        let keep_page =
            |&(doc, page): &(Uuid, usize)| visible.is_some_and(|v| v.keep_base(doc, page));
        let keep_tile = |&(doc, page, secondary): &(Uuid, usize, bool)| {
            visible.is_some_and(|v| v.keep_tile(doc, page, secondary))
        };
        self.base_textures.retain(|key, _| keep_page(key));
        self.snap_indices.retain(|key, _| keep_page(key));
        self.requested_base.retain(keep_page);
        self.requested_snaps.retain(keep_page);
        self.tile_textures.retain(|key, _| keep_tile(key));
        self.in_flight_tiles.retain(|key, _| keep_tile(key));
    }

    pub(super) fn process_worker_results(&mut self, ctx: &egui::Context) {
        self.apply_render_results(ctx, self.worker.drain_results());
    }

    fn apply_render_results(
        &mut self,
        ctx: &egui::Context,
        results: impl IntoIterator<Item = RenderResult>,
    ) {
        for res in results {
            // The previous page tree may still be rendering after a page edit.
            if !self.tabs.iter().any(|tab| {
                tab.id == res.document_id() && tab.render_revision == res.document_revision()
            }) {
                continue;
            }
            match res {
                RenderResult::ThumbnailReady {
                    doc_id,
                    page_index,
                    image,
                    ..
                } => {
                    if !self.requested_thumbs.contains(&(doc_id, page_index)) {
                        continue;
                    }
                    let ci = ColorImage::from_rgba_premultiplied(
                        [image.width, image.height],
                        &image.premul_rgba,
                    );
                    let tex = ctx.load_texture(
                        format!("thumb_{doc_id}_{page_index}"),
                        ci,
                        TextureOptions::LINEAR,
                    );
                    self.thumb_textures.insert((doc_id, page_index), tex);
                }
                RenderResult::BasePageReady {
                    doc_id,
                    page_index,
                    image,
                    ..
                } => {
                    if !self.requested_base.contains(&(doc_id, page_index)) {
                        continue;
                    }
                    let ci = ColorImage::from_rgba_premultiplied(
                        [image.width, image.height],
                        &image.premul_rgba,
                    );
                    let tex = ctx.load_texture(
                        format!("base_{doc_id}_{page_index}"),
                        ci,
                        TextureOptions::LINEAR,
                    );
                    self.base_textures.insert((doc_id, page_index), tex);
                }
                RenderResult::TileReady {
                    doc_id,
                    page_index,
                    is_secondary,
                    crop_rect_pt,
                    image,
                    generation,
                    ..
                } => {
                    if !self
                        .visible_pages
                        .is_some_and(|v| v.keep_tile(doc_id, page_index, is_secondary))
                    {
                        continue;
                    }
                    let key = (doc_id, page_index, is_secondary);
                    if !self
                        .in_flight_tiles
                        .get(&key)
                        .is_some_and(|pending| pending.generation == generation)
                    {
                        continue;
                    }
                    self.in_flight_tiles.remove(&key);
                    let scale_px_per_pt = (image.width() as f64 / crop_rect_pt.width().max(1.0))
                        .min(image.height() as f64 / crop_rect_pt.height().max(1.0));
                    let tex = ctx.load_texture(
                        format!("tile_{doc_id}_{page_index}_{is_secondary}"),
                        image,
                        TextureOptions::LINEAR,
                    );
                    self.tile_textures.insert(
                        (doc_id, page_index, is_secondary),
                        CachedTile {
                            crop_rect_pt,
                            texture: tex,
                            scale_px_per_pt,
                        },
                    );
                }
                RenderResult::SnapReady {
                    doc_id,
                    page_index,
                    index,
                    ..
                } => {
                    if self.requested_snaps.contains(&(doc_id, page_index)) {
                        self.snap_indices.insert((doc_id, page_index), index);
                    }
                }
                RenderResult::SearchTextReady {
                    doc_id,
                    text_by_page,
                    scale_detection_source,
                    ..
                } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == doc_id) {
                        if let Some(source) = scale_detection_source
                            && (Arc::ptr_eq(&source, &tab.raw_pdf_bytes)
                                || source.as_slice() == tab.raw_pdf_bytes.as_slice())
                        {
                            apply_text_page_scales(&mut tab.pages, &text_by_page);
                            tab.invalidate_edit_views();
                        }
                        tab.search_text_by_page = text_by_page;
                        tab.search_ready = true;
                    }
                }
                RenderResult::Error { message, .. } => {
                    self.show_toast(message);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delayed_zoom_does_not_replace_a_newer_request_or_texture() {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = RedBimApp::new(
            &cc,
            LaunchConfig {
                files: vec![],
                demo: false,
                light_theme: false,
                open_measurements_tab: false,
                screenshot_out: Some("unused.png".into()),
            },
        );
        let tab = open_demo_chile_document().unwrap();
        let doc_id = tab.id;
        let revision = tab.render_revision;
        app.tabs.push(tab);
        app.update_visible_pages();
        let key = (doc_id, 0, false);
        let crop = Rect2::from_xywh(0., 0., 2., 2.);
        app.in_flight_tiles.insert(
            key,
            PendingTile {
                crop,
                size: (2, 2),
                generation: 7,
            },
        );
        let result = |generation| RenderResult::TileReady {
            doc_id,
            revision,
            page_index: 0,
            is_secondary: false,
            crop_rect_pt: crop,
            generation,
            image: ColorImage::filled([2, 2], eframe::egui::Color32::WHITE),
        };
        app.apply_render_results(&ctx, [result(6)]);
        assert_eq!(app.in_flight_tiles[&key].generation, 7);
        assert!(app.tile_textures.is_empty());
        app.apply_render_results(&ctx, [result(7)]);
        assert!(!app.in_flight_tiles.contains_key(&key));
        let current = app.tile_textures[&key].texture.id();
        app.apply_render_results(&ctx, [result(6)]);
        assert_eq!(app.tile_textures[&key].texture.id(), current);
    }
}
