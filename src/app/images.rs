//! Decode one visible image at a time, away from the UI thread.
use super::*;

type ImageResult = (Uuid, Arc<str>, Option<ColorImage>);

#[derive(Default)]
pub(super) struct ImageDecoder {
    pub(super) pending: Option<std::sync::mpsc::Receiver<ImageResult>>,
}

impl RedBimApp {
    pub(super) fn ensure_image_textures(&mut self, ctx: &egui::Context) {
        let preview = match &self.modal {
            Some(ActiveModal::PhotoPreview { attachment_id, .. }) => Some(*attachment_id),
            _ => None,
        };
        let mut next = None;
        if let Some(tab) = self.tabs.get(self.active_tab) {
            let selected = tab.selected_ids.first().copied();
            for m in &tab.markups {
                let on_canvas = m.page_index == tab.camera.page_index
                    || (tab.split_mode != SplitViewMode::None
                        && m.page_index == tab.secondary_camera.page_index);
                let image = match &m.kind {
                    MarkupKind::Image { png_b64, .. } if on_canvas => Some((m.id, png_b64)),
                    _ => None,
                };
                let photos = m
                    .attachments
                    .iter()
                    .filter(|a| selected == Some(m.id) || preview == Some(a.id))
                    .map(|a| (a.id, &a.image_b64));
                for (id, source) in image
                    .into_iter()
                    .chain(photos)
                    .filter(|(_, s)| !s.is_empty())
                {
                    if let Some(cached) = self.image_sources.get_mut(&id)
                        && Arc::ptr_eq(&cached.source, source)
                    {
                        cached.visible = true;
                    } else {
                        self.image_sources.insert(
                            id,
                            CachedImageSource {
                                source: Arc::clone(source),
                                visible: true,
                            },
                        );
                        self.image_textures.remove(&id);
                        self.failed_image_textures.remove(&id);
                    }
                    if !self.failed_image_textures.contains(&id)
                        && !self.image_textures.contains_key(&id)
                        && (next.is_none() || preview == Some(id))
                    {
                        next = Some((id, Arc::clone(source)));
                    }
                }
            }
        }
        self.image_sources.retain(|id, cached| {
            if std::mem::take(&mut cached.visible) {
                return true;
            }
            self.image_textures.remove(id);
            self.failed_image_textures.remove(id);
            false
        });

        if let Some(receiver) = &self.image_decoder.pending {
            match receiver.try_recv() {
                Ok((id, source, image)) => {
                    self.image_decoder.pending = None;
                    if self
                        .image_sources
                        .get(&id)
                        .is_some_and(|cached| Arc::ptr_eq(&cached.source, &source))
                    {
                        if let Some(image) = image {
                            self.image_textures.insert(
                                id,
                                ctx.load_texture(
                                    format!("img_{id}"),
                                    image,
                                    TextureOptions::LINEAR,
                                ),
                            );
                        } else {
                            self.failed_image_textures.insert(id);
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.image_decoder.pending = None;
                }
            }
            // Re-evaluate priorities after applying the result.
            ctx.request_repaint();
            return;
        }

        if let Some((id, source)) = next {
            let (send, receive) = std::sync::mpsc::channel();
            let repaint = ctx.clone();
            let max_side = ctx.input(|input| input.max_texture_side).min(4096) as u32;
            let spawned = std::thread::Builder::new()
                .name("redbim-image".into())
                .spawn(move || {
                    let image = std::panic::catch_unwind(|| decode_texture(&source, max_side))
                        .ok()
                        .flatten();
                    let _ = send.send((id, source, image));
                    repaint.request_repaint();
                });
            if spawned.is_ok() {
                self.image_decoder.pending = Some(receive);
            } else {
                self.failed_image_textures.insert(id);
            }
        }
    }
}

fn decode_texture(source: &str, max_side: u32) -> Option<ColorImage> {
    let raw = crate::pdf::base64_decode(source)?;
    let image = image::load_from_memory(&raw).ok()?;
    let rgba = if image.width().max(image.height()) > max_side {
        image.thumbnail(max_side, max_side).into_rgba8()
    } else {
        image.into_rgba8()
    };
    Some(ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    ))
}
