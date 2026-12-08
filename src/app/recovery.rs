//! AutoRecover: while a document has unsaved changes, a copy is kept in
//! `RustyDocumentWriter/recovery/` (next to settings.txt, on this computer only).
//! A normal close removes it; after a crash or power cut the next start finds it
//! and offers it back.
//!
//! Every running window owns one id: `<id>.lock` (held locked while it runs),
//! `<id>.docx` (the copy) and `<id>.meta` (where the document came from). A copy
//! whose lock can be taken belongs to a window that is gone, so it is an orphan.

use rusty_document_writer::opc::Package;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub fn dir() -> Option<PathBuf> {
    std::env::var("LOCALAPPDATA").or_else(|_| std::env::var("HOME")).ok().map(|b| PathBuf::from(b).join("RustyDocumentWriter").join("recovery"))
}

/// A recovered document left behind by a window that closed unexpectedly.
#[derive(Clone, Debug)]
pub struct Orphan {
    pub id: String,
    /// The recovered copy.
    pub file: PathBuf,
    /// The file the document was opened from, if it had one.
    pub original: Option<PathBuf>,
    pub title: String,
    /// When the copy was written (seconds since 1970).
    pub saved: u64,
}

/// What the meta file records about the document.
pub struct Meta {
    pub original: Option<PathBuf>,
    pub title: String,
}

pub struct Recovery {
    dir: Option<PathBuf>,
    id: String,
    /// Held (locked) for as long as this window runs.
    lock: Option<File>,
    /// Our current copy, once one has been written.
    file: Option<PathBuf>,
    /// `App::doc_gen` of the copy on disk.
    pub written_gen: u64,
    /// When the next copy is due (set at the first change after a write).
    pub due: Option<Instant>,
    pending: Option<mpsc::Receiver<Result<PathBuf, String>>>,
    /// The last write error, shown once in File ▸ Options.
    pub error: Option<String>,
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn read_meta(path: &Path) -> Option<(String, Option<PathBuf>, String, u64)> {
    let text = fs::read_to_string(path).ok()?;
    let (mut file, mut original, mut title, mut saved) = (String::new(), None, String::new(), 0);
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let v = v.trim();
        match k.trim() {
            "file" => file = v.to_string(),
            "original" if !v.is_empty() => original = Some(PathBuf::from(v)),
            "title" => title = v.to_string(),
            "saved" => saved = v.parse().unwrap_or(0),
            _ => {}
        }
    }
    (!file.is_empty()).then_some((file, original, title, saved))
}

fn write_meta(path: &Path, file: &Path, meta: &Meta) -> std::io::Result<()> {
    let name = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let original = meta.original.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
    let text = format!("# RustyDocumentWriter AutoRecover\nfile = {name}\noriginal = {original}\ntitle = {}\nsaved = {}\n", meta.title.replace('\n', " "), now_secs());
    let tmp = path.with_extension("meta-tmp");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, path)
}

/// Is `<id>.lock` free (its window is gone)? A missing lock counts as free.
fn lock_is_free(dir: &Path, id: &str) -> bool {
    let p = dir.join(format!("{id}.lock"));
    match File::options().read(true).write(true).open(&p) {
        Ok(f) => f.try_lock().is_ok(),
        Err(_) => true,
    }
}

impl Recovery {
    pub fn new() -> Recovery {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
        let id = format!("{}-{}-{:08x}", std::process::id(), now_secs(), nanos);
        let dir = dir();
        let lock = dir.as_ref().and_then(|d| {
            fs::create_dir_all(d).ok()?;
            let f = File::options().create(true).truncate(false).read(true).write(true).open(d.join(format!("{id}.lock"))).ok()?;
            f.try_lock().ok()?;
            Some(f)
        });
        Recovery { dir, id, lock, file: None, written_gen: 0, due: None, pending: None, error: None }
    }

    pub fn available(&self) -> bool {
        self.dir.is_some() && self.lock.is_some()
    }

    pub fn has_copy(&self) -> bool {
        self.file.is_some()
    }

    /// A copy is still being written.
    pub fn busy(&mut self) -> bool {
        let Some(rx) = &self.pending else { return false };
        match rx.try_recv() {
            Ok(Ok(p)) => {
                if let Some(old) = self.file.replace(p.clone())
                    && old != p
                {
                    let _ = fs::remove_file(old);
                }
                self.error = None;
                self.pending = None;
                false
            }
            Ok(Err(e)) => {
                self.error = Some(e);
                self.pending = None;
                false
            }
            Err(mpsc::TryRecvError::Empty) => true,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.pending = None;
                false
            }
        }
    }

    fn paths(&self, ext: &str) -> Option<(PathBuf, PathBuf)> {
        let d = self.dir.as_ref()?;
        Some((d.join(format!("{}.{ext}", self.id)), d.join(format!("{}.meta", self.id))))
    }

    /// Write a copy in the background (`ext` keeps macro-enabled documents what they are).
    pub fn write(&mut self, pkg: Package, ext: &str, meta: Meta, generation: u64) {
        if !self.available() || self.busy() {
            return;
        }
        let Some((file, meta_path)) = self.paths(ext) else { return };
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let r = pkg.save(&file).and_then(|_| write_meta(&meta_path, &file, &meta).map_err(|e| e.to_string())).map(|_| file);
            let _ = tx.send(r);
        });
        self.pending = Some(rx);
        self.written_gen = generation;
        self.due = None;
    }

    /// Write a copy now and wait for it (used when the app is closing with unsaved changes).
    pub fn write_blocking(&mut self, pkg: Package, ext: &str, meta: Meta) {
        while self.busy() {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let Some((file, meta_path)) = self.paths(ext) else { return };
        if self.available()
            && pkg.save(&file).is_ok()
            && write_meta(&meta_path, &file, &meta).is_ok()
            && let Some(old) = self.file.replace(file.clone())
            && old != file
        {
            let _ = fs::remove_file(old);
        }
    }

    /// The document was saved or its changes thrown away: the copy isn't needed.
    pub fn discard(&mut self) {
        while self.busy() {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        if let Some(f) = self.file.take() {
            let _ = fs::remove_file(f);
        }
        if let Some((_, meta)) = self.paths("docx") {
            let _ = fs::remove_file(meta);
        }
        self.due = None;
    }

    /// Normal exit: remove the copy and the lock.
    pub fn close(&mut self) {
        self.discard();
        if let (Some(d), Some(_)) = (&self.dir, self.lock.take()) {
            let _ = fs::remove_file(d.join(format!("{}.lock", self.id)));
        }
    }

    /// Copies left by windows that are no longer running, newest first.
    pub fn orphans(&self) -> Vec<Orphan> {
        let Some(d) = &self.dir else { return Vec::new() };
        let Ok(entries) = fs::read_dir(d) else { return Vec::new() };
        let mut out = Vec::new();
        for e in entries.flatten() {
            let p = e.path();
            let Some(stem) = p.file_stem().map(|s| s.to_string_lossy().to_string()) else { continue };
            if stem == self.id {
                continue;
            }
            match p.extension().and_then(|x| x.to_str()) {
                Some("meta") => {
                    let Some((file, original, title, saved)) = read_meta(&p) else { continue };
                    let file = d.join(file);
                    if file.exists() && lock_is_free(d, &stem) {
                        out.push(Orphan { id: stem, file, original, title, saved });
                    }
                }
                // A lock nobody holds and no copy: a window that closed normally but left its lock.
                Some("lock") if !d.join(format!("{stem}.meta")).exists() && lock_is_free(d, &stem) => {
                    let _ = fs::remove_file(&p);
                }
                _ => {}
            }
        }
        out.sort_by_key(|o| std::cmp::Reverse(o.saved));
        out
    }

    /// Find the orphan whose copy is `file` (a window started with `--recovered`).
    pub fn orphan_at(&self, file: &Path) -> Option<Orphan> {
        self.orphans().into_iter().find(|o| o.file == file)
    }

    /// Make an orphan's copy our own, so it stays protected while it is open here.
    pub fn adopt(&mut self, o: &Orphan, meta: Meta, generation: u64) {
        let ext = o.file.extension().and_then(|e| e.to_str()).unwrap_or("docx").to_string();
        if let Some((file, meta_path)) = self.paths(&ext)
            && self.available()
            && fs::rename(&o.file, &file).is_ok()
        {
            let _ = write_meta(&meta_path, &file, &meta);
            self.file = Some(file);
            self.written_gen = generation;
        }
        delete_orphan(o);
    }
}

/// Throw an orphan away.
pub fn delete_orphan(o: &Orphan) {
    let _ = fs::remove_file(&o.file);
    if let Some(d) = o.file.parent() {
        let _ = fs::remove_file(d.join(format!("{}.meta", o.id)));
        let _ = fs::remove_file(d.join(format!("{}.lock", o.id)));
    }
}

/// How long ago a copy was written: "just now", "5 min ago", "3 h ago", "2 day(s) ago".
pub fn when(secs: u64) -> String {
    let ago = now_secs().saturating_sub(secs);
    match ago {
        0..60 => super::tr("just now").to_string(),
        60..3600 => super::tf("{} min ago", &[&(ago / 60)]),
        3600..86400 => super::tf("{} h ago", &[&(ago / 3600)]),
        _ => super::tf("{} day(s) ago", &[&(ago / 86400)]),
    }
}

// ----------------------------------------------------------------- the app side

use super::{files, tf, tr, App, Dialog};
use rusty_document_writer::document::Document;
use std::time::Duration;

/// AutoSave waits this long after the last change before saving the file.
const AUTOSAVE_PAUSE: Duration = Duration::from_secs(3);

impl App {
    /// The package to keep, its file type and what to record about it.
    pub(super) fn recovery_snapshot(&self) -> (Package, String, Meta) {
        let ext = self
            .doc
            .path
            .as_ref()
            .and_then(|p| p.extension())
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .filter(|e| files::WORD_EXTS.contains(&e.as_str()))
            .unwrap_or_else(|| if self.doc.has_macros() { "docm".into() } else { "docx".into() });
        let meta = Meta { original: self.doc.path.clone().or_else(|| self.recovered_from.clone()), title: self.doc_title() };
        (self.doc.to_package(), ext, meta)
    }

    /// Can AutoSave write this document to its own file?
    pub(super) fn can_autosave(&self) -> bool {
        self.doc.path.as_ref().is_some_and(|p| {
            let ext = p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            files::WORD_EXTS.contains(&ext.as_str()) && !files::drops_macros(&self.doc, p)
        })
    }

    /// The title bar's AutoSave switch.
    pub(super) fn toggle_autosave(&mut self) {
        if self.settings.autosave {
            self.change_settings(|s| s.autosave = false);
            return;
        }
        // AutoSave needs a file to save to: ask for one first.
        if !self.can_autosave() && (!self.save(true) || !self.can_autosave()) {
            return;
        }
        self.change_settings(|s| s.autosave = true);
        if self.modified {
            self.save(false);
        }
    }

    /// Run every frame: keep the AutoRecover copy current and do AutoSave's saving.
    pub(super) fn autosave_tick(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        if !self.modified {
            if self.recovery.has_copy() || self.recovery.due.is_some() {
                self.recovery.discard();
            }
        } else if self.settings.autorecover_minutes > 0 && self.recovery.available() && !self.recovery.busy() {
            let changed = self.doc_gen != self.recovery.written_gen || !self.recovery.has_copy();
            if changed {
                let every = Duration::from_secs(60 * u64::from(self.settings.autorecover_minutes));
                let due = *self.recovery.due.get_or_insert(now + every);
                if now >= due {
                    let (pkg, ext, meta) = self.recovery_snapshot();
                    self.recovery.write(pkg, &ext, meta, self.doc_gen);
                } else {
                    ctx.request_repaint_after(due - now);
                }
            }
        }
        // Not while the Document Inspector is open: its removals stay unsaved until it closes.
        if self.settings.autosave && self.modified && self.can_autosave() && matches!(self.dialog, Dialog::None) && self.inspect.is_none() && !self.busy() {
            let idle = self.last_change.elapsed();
            if idle >= AUTOSAVE_PAUSE {
                if !self.save(false) {
                    // Don't retry every few seconds: the error is on screen, AutoSave goes off.
                    self.change_settings(|s| s.autosave = false);
                }
            } else {
                ctx.request_repaint_after(AUTOSAVE_PAUSE - idle);
            }
        }
    }

    /// Open a recovered document. With unsaved changes here, it opens in a new window instead.
    pub(super) fn open_recovered(&mut self, o: &Orphan) {
        if self.modified {
            let started = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg("--recovered").arg(&o.file).spawn());
            if let Err(e) = started {
                self.dialog = Dialog::Message(tr("Couldn't open the document").into(), e.to_string());
            }
            return;
        }
        match Document::open(&o.file) {
            Ok(mut d) => {
                let suffix = tr("(Recovered)");
                d.path = None;
                d.name_hint = Some(if o.title.ends_with(suffix) { o.title.clone() } else { format!("{} {suffix}", o.title) });
                self.remember_place();
                self.doc = d;
                self.after_load();
                self.modified = true;
                self.recovered_from = o.original.clone();
                let meta = Meta { original: o.original.clone(), title: self.doc_title() };
                self.recovery.adopt(o, meta, self.doc_gen);
            }
            Err(e) => self.dialog = Dialog::Message(tr("Couldn't open the document").into(), e),
        }
    }
}

/// The Document Recovery dialog shown at start-up.
pub(super) fn dialog(app: &mut App, ctx: &egui::Context) {
    let Dialog::Recovered(list) = &app.dialog else { return };
    let mut list = list.clone();
    let confirm_id = egui::Id::NULL.with("recovery-confirm-delete");
    let mut confirm: Option<String> = ctx.data(|d| d.get_temp(confirm_id));
    let (mut open, mut delete, mut later) = (None, None, false);
    egui::Modal::new(egui::Id::NULL.with("recovery")).show(ctx, |ui| {
        ui.set_width(520.0);
        ui.heading(tr("Document Recovery"));
        ui.add_space(6.0);
        ui.label(tr("RustyDocumentWriter closed before these documents were saved. Their latest changes were kept:"));
        ui.add_space(8.0);
        egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
            for (i, o) in list.iter().enumerate() {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(egui::RichText::new(&o.title).strong().size(15.0));
                    let from = o.original.as_ref().map(|p| tf("From: {}", &[&p.display()])).unwrap_or_else(|| tr("Never saved").into());
                    ui.label(egui::RichText::new(from).small().color(super::theme::pal().text_dim));
                    ui.label(egui::RichText::new(tf("Recovered copy saved {}", &[&when(o.saved)])).small().color(super::theme::pal().text_dim));
                    ui.add_space(4.0);
                    if confirm.as_deref() == Some(o.id.as_str()) {
                        ui.horizontal(|ui| {
                            ui.label(tr("Delete this recovered document? Its changes will be lost."));
                            if ui.button(tr("Delete")).clicked() {
                                delete = Some(i);
                            }
                            if ui.button(tr("Cancel")).clicked() {
                                confirm = None;
                            }
                        });
                    } else {
                        ui.horizontal(|ui| {
                            if ui.button(format!("  {}  ", tr("Open"))).clicked() {
                                open = Some(i);
                            }
                            if ui.button(tr("Delete")).clicked() {
                                confirm = Some(o.id.clone());
                            }
                        });
                    }
                });
                ui.add_space(4.0);
            }
        });
        ui.add_space(8.0);
        ui.label(egui::RichText::new(tr("Documents you don't open or delete now are offered again the next time RustyDocumentWriter starts.")).small().color(super::theme::pal().text_dim));
        ui.add_space(6.0);
        if ui.button(format!("  {}  ", tr("Decide later"))).clicked() {
            later = true;
        }
    });
    if let Some(i) = delete {
        delete_orphan(&list.remove(i));
        confirm = None;
    }
    ctx.data_mut(|d| match &confirm {
        Some(c) => {
            d.insert_temp(confirm_id, c.clone());
        }
        None => d.remove::<String>(confirm_id),
    });
    app.dialog = if later || list.is_empty() { Dialog::None } else { Dialog::Recovered(list.clone()) };
    if let Some(i) = open {
        let o = list.remove(i);
        app.dialog = if list.is_empty() { Dialog::None } else { Dialog::Recovered(list) };
        app.open_recovered(&o);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A recovery store in `dir` for window `id`.
    fn in_dir(dir: &Path, id: &str) -> Recovery {
        fs::create_dir_all(dir).unwrap();
        let f = File::options().create(true).truncate(false).read(true).write(true).open(dir.join(format!("{id}.lock"))).unwrap();
        f.try_lock().unwrap();
        Recovery { dir: Some(dir.to_path_buf()), id: id.into(), lock: Some(f), file: None, written_gen: 0, due: None, pending: None, error: None }
    }

    fn wait(r: &mut Recovery) {
        while r.busy() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn copies_are_offered_back_only_after_their_window_is_gone() {
        let dir = std::env::temp_dir().join(format!("rdw-recovery-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let pkg = Document::new_blank().to_package();
        let meta = || Meta { original: Some(PathBuf::from("/tmp/Report.docx")), title: "Report".into() };

        let mut a = in_dir(&dir, "a");
        a.write(pkg.clone(), "docx", meta(), 1);
        wait(&mut a);
        assert!(a.has_copy());
        let b = in_dir(&dir, "b");
        // Window a still runs (holds its lock): nothing to recover.
        assert!(b.orphans().is_empty());
        // Window a dies without cleaning up.
        drop(a);
        let found = b.orphans();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "Report");
        assert_eq!(found[0].original.as_deref(), Some(Path::new("/tmp/Report.docx")));
        assert!(Document::open(&found[0].file).is_ok());

        // Opening it in window b makes the copy b's own.
        let mut b = b;
        b.adopt(&found[0], meta(), 5);
        assert!(b.has_copy() && b.written_gen == 5);
        assert!(b.orphans().is_empty());
        assert!(!dir.join("a.meta").exists() && !dir.join("a.lock").exists());

        // Saving (discard) and a normal exit leave nothing behind.
        b.discard();
        assert!(!b.has_copy());
        b.close();
        let left: Vec<_> = fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect();
        assert!(left.is_empty(), "{left:?}");
        let _ = fs::remove_dir_all(&dir);
    }
}
