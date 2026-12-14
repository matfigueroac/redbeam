//! Each tab owns an independent, atomically replaced recovery PDF.
//! A second RedBeam instance must never claim a live session's file.
use super::*;
use std::fs::{self, File};
use std::sync::atomic::{AtomicBool, Ordering};

const INTERVAL: Duration = Duration::from_secs(30);

struct Slot {
    path: PathBuf,
    lock: File,
    discard: AtomicBool,
}

impl Slot {
    fn claim(path: PathBuf) -> std::io::Result<Self> {
        let lock = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path.with_extension("lock"))?;
        lock.try_lock()?;
        Ok(Self {
            path,
            lock,
            discard: AtomicBool::new(false),
        })
    }

    fn title(&self) -> String {
        self.path
            .file_name()
            .and_then(|s| s.to_str())
            .and_then(|s| s.get(37..))
            .unwrap_or("Plano.pdf")
            .to_owned()
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        if self.discard.load(Ordering::Acquire) {
            let _ = fs::remove_file(&self.path);
        }
        // The lock is private to this UUID. Keep it until any writer has finished.
        let _ = fs::remove_file(self.path.with_extension("lock"));
        let _ = self.lock.unlock();
    }
}

type Version = (u64, u64);
struct Write {
    id: Uuid,
    version: Version,
    worker: std::thread::JoinHandle<Result<(), String>>,
}

pub(super) struct Recovery {
    root: PathBuf,
    pending: Vec<Arc<Slot>>,
    active: HashMap<Uuid, Arc<Slot>>,
    saved: HashMap<Uuid, Version>,
    writing: Option<Write>,
    next: HashMap<Uuid, Instant>,
    confirm: bool,
}

impl Recovery {
    pub(super) fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }
    pub(super) fn new() -> Result<Self, String> {
        let root = directories::ProjectDirs::from("cl", "RedBIM", "RedBIM")
            .ok_or("No se encontró el perfil local")?
            .data_local_dir()
            .join("Recovery");
        Self::load(root).map_err(|e| format!("Autoguardado no disponible: {e}"))
    }

    fn load(root: PathBuf) -> std::io::Result<Self> {
        fs::create_dir_all(&root)?;
        let mut pending = Vec::new();
        for entry in fs::read_dir(&root)? {
            let entry = entry?;
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if !entry.file_type()?.is_file()
                || !name.ends_with(".pdf")
                || name.get(36..37) != Some("_")
                || !name.get(..36).is_some_and(|s| Uuid::parse_str(s).is_ok())
            {
                continue;
            }
            if let Ok(slot) = Slot::claim(path) {
                pending.push(Arc::new(slot));
            }
        }
        pending.sort_by_key(|s| fs::metadata(&s.path).and_then(|m| m.modified()).ok());
        Ok(Self {
            root,
            pending,
            active: Default::default(),
            saved: Default::default(),
            writing: None,
            next: Default::default(),
            confirm: false,
        })
    }

    pub(super) fn forget(&mut self, id: Uuid) {
        self.saved.remove(&id);
        self.next.remove(&id);
        if let Some(slot) = self.active.remove(&id) {
            slot.discard.store(true, Ordering::Release);
        }
    }

    pub(super) fn discard_all(&mut self) {
        for slot in self.active.values() {
            slot.discard.store(true, Ordering::Release);
        }
        if let Some(write) = self.writing.take() {
            let _ = write.worker.join();
        }
        self.active.clear();
    }

    fn tick(&mut self, tabs: &[DocumentTab], ctx: &egui::Context) -> Result<(), String> {
        if let Some(write) = &self.writing {
            if !write.worker.is_finished() {
                ctx.request_repaint_after(Duration::from_millis(250));
                return Ok(());
            }
            let write = self.writing.take().unwrap();
            if self.active.contains_key(&write.id) {
                ctx.request_repaint();
                write
                    .worker
                    .join()
                    .map_err(|_| "Se interrumpió el autoguardado")??;
                self.saved.insert(write.id, write.version);
            }
        }
        let now = Instant::now();
        let Some(tab) = tabs
            .iter()
            .filter(|t| {
                t.dirty && self.saved.get(&t.id) != Some(&(t.edit_revision, t.render_revision))
            })
            .min_by_key(|t| *self.next.entry(t.id).or_insert(now + INTERVAL))
        else {
            return Ok(());
        };
        let next = *self.next.entry(tab.id).or_insert(now + INTERVAL);
        if next > now {
            ctx.request_repaint_after(next - now);
            return Ok(());
        }
        self.next.insert(tab.id, now + INTERVAL);
        ctx.request_repaint_after(INTERVAL);
        let id = tab.id;
        let version = (tab.edit_revision, tab.render_revision);
        if let std::collections::hash_map::Entry::Vacant(entry) = self.active.entry(id) {
            let title: String = tab
                .title
                .chars()
                .take(72)
                .map(|c| {
                    if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                        '_'
                    } else {
                        c
                    }
                })
                .collect();
            let name = format!("{}_{}", Uuid::new_v4(), title);
            let name = if name.ends_with(".pdf") {
                name
            } else {
                format!("{name}.pdf")
            };
            let slot = Slot::claim(self.root.join(name)).map_err(|e| e.to_string())?;
            entry.insert(Arc::new(slot));
        }
        let slot = self.active[&id].clone();
        let snapshot = tab.pdf_operation_snapshot(None);
        let worker = std::thread::Builder::new()
            .name("redbeam-recovery".into())
            .spawn(move || save_pdf_file(&snapshot, &slot.path).map(|_| ()))
            .map_err(|e| e.to_string())?;
        self.writing = Some(Write {
            id,
            version,
            worker,
        });
        ctx.request_repaint_after(Duration::from_millis(250));
        Ok(())
    }

    pub(super) fn restored(&mut self, id: Uuid) {
        if let Some(slot) = self.pending.pop() {
            self.active.insert(id, slot);
        }
    }
}

impl RedBimApp {
    pub(super) fn recovery_ui(&mut self, ctx: &egui::Context) {
        let Some(recovery) = &mut self.recovery else {
            return;
        };
        if let Err(error) = recovery.tick(&self.tabs, ctx) {
            self.show_toast(format!("No se pudo autoguardar: {error}"));
            return;
        }
        if self.pdf_job.is_some() || self.modal.is_some() || self.force_close_allowed {
            return;
        }
        let Some(slot) = recovery.pending.last().cloned() else {
            return;
        };
        let mut restore = false;
        egui::Modal::new(egui::Id::unique("redbeam-recover")).show(ctx, |ui| {
            ui.set_width(365.);
            ui.heading("Recuperar cambios");
            ui.label(slot.title());
            if let Ok(time) = fs::metadata(&slot.path).and_then(|m| m.modified()) {
                ui.small(format!(
                    "Copia local del {}",
                    chrono::DateTime::<chrono::Local>::from(time).format("%d/%m/%Y a las %H:%M")
                ));
            }
            ui.add_space(8.);
            if recovery.confirm {
                ui.label("¿Eliminar esta copia de recuperación?");
                ui.horizontal(|ui| {
                    if ui.button("Volver").clicked() {
                        recovery.confirm = false;
                    }
                    if ui.button("Eliminar copia").clicked() {
                        slot.discard.store(true, Ordering::Release);
                        recovery.pending.pop();
                        recovery.confirm = false;
                    }
                });
            } else {
                ui.label("Se abrirá una copia editable. El archivo original queda intacto.");
                ui.horizontal(|ui| {
                    restore = ui.button("Recuperar").clicked();
                    if ui.button("Más tarde").clicked() {
                        recovery.pending.pop();
                    }
                    if ui.button("Descartar…").clicked() {
                        recovery.confirm = true;
                    }
                });
            }
        });
        if restore {
            self.restore_pdf(slot.path.clone(), slot.title(), ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn discard_while_writing_never_resurrects_the_pdf() {
        let tmp = tempfile::tempdir().unwrap();
        let mut tab = open_demo_chile_document().unwrap();
        tab.mark_edited();
        let mut r = Recovery::load(tmp.path().to_owned()).unwrap();
        let ctx = egui::Context::default();
        r.tick(std::slice::from_ref(&tab), &ctx).unwrap();
        assert!(r.writing.is_none());
        r.next.insert(tab.id, Instant::now());
        r.tick(std::slice::from_ref(&tab), &ctx).unwrap();
        assert!(r.writing.is_some());
        r.forget(tab.id);
        r.discard_all();
        assert!(fs::read_dir(tmp.path()).unwrap().next().is_none());
    }

    #[test]
    fn crash_copy_is_isolated_recoverable_and_removed_only_on_commit() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_owned();
        let mut tab = open_demo_chile_document().unwrap();
        let original = root.join("Original.pdf");
        fs::write(&original, &*tab.raw_pdf_bytes).unwrap();
        tab.file_path = Some(original.clone());
        tab.markups[0].comment = "Cambio de obra".into();
        tab.mark_edited();
        let mut r = Recovery::load(root.clone()).unwrap();
        let ctx = egui::Context::default();
        r.next.insert(tab.id, Instant::now());
        r.tick(std::slice::from_ref(&tab), &ctx).unwrap();
        r.writing.take().unwrap().worker.join().unwrap().unwrap();
        assert!(Recovery::load(root.clone()).unwrap().pending.is_empty());
        drop(r);
        let r = Recovery::load(root.clone()).unwrap();
        assert_eq!(r.pending.len(), 1);
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = RedBimApp::for_benchmark(
            &cc,
            LaunchConfig {
                files: vec![],
                demo: false,
                light_theme: false,
                open_measurements_tab: false,
                screenshot_out: None,
            },
        );
        let copy = r.pending[0].path.clone();
        app.recovery = Some(r);
        app.restore_pdf(copy.clone(), tab.title.clone(), &ctx);
        let finish = |app: &mut RedBimApp| {
            let deadline = Instant::now() + Duration::from_secs(5);
            while app.pdf_job.is_some() {
                assert!(Instant::now() < deadline);
                app.poll_pdf_job(&ctx);
                std::thread::sleep(Duration::from_millis(3));
            }
        };
        finish(&mut app);
        assert!(app.tabs[0].file_path.is_none() && app.tabs[0].dirty);
        assert_eq!(app.tabs[0].markups[0].comment, "Cambio de obra");
        app.save_document_to(root.clone(), false, &ctx);
        finish(&mut app);
        assert!(copy.exists() && app.tabs[0].dirty);
        app.save_document_to(root.join("Recovered.pdf"), false, &ctx);
        finish(&mut app);
        assert!(!copy.exists() && !app.tabs[0].dirty);
        assert_eq!(fs::read(original).unwrap(), *tab.raw_pdf_bytes);
        assert!(Recovery::load(root).unwrap().pending.is_empty());
    }
}
