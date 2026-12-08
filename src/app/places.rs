//! "Welcome back": where each document was left (caret paragraph + offset, zoom), so that
//! reopening it offers to continue there. Like Word, this is kept outside the document, in
//! `$HOME/RustyDocumentWriter/places.txt` (one line per file: `path indices<TAB>offset<TAB>zoom<TAB>file`),
//! and follows File ▸ Options ▸ Privacy: with the recent-documents list off nothing is recorded.

use super::theme::pal;
use super::{tf, tr, App};
use rusty_document_writer::edit::{self, Pos};
use rusty_document_writer::layout::Story;
use std::path::{Path, PathBuf};

/// The most documents remembered (oldest dropped first).
const MAX_PLACES: usize = 50;

#[derive(Clone, Debug, PartialEq)]
struct Place {
    path: Vec<usize>,
    off: usize,
    zoom: f32,
}

/// The banner offered after opening a document with a remembered place.
pub struct Welcome {
    pos: Pos,
    zoom: f32,
    /// The document and caret as they were when it was offered: an edit or a caret move dismisses it.
    doc_gen: u64,
    caret: Pos,
}

fn places_file() -> Option<PathBuf> {
    std::env::var("LOCALAPPDATA").or_else(|_| std::env::var("HOME")).ok().map(|b| PathBuf::from(b).join("RustyDocumentWriter").join("places.txt"))
}

fn key(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

fn parse(text: &str) -> Vec<(PathBuf, Place)> {
    text.lines()
        .filter_map(|l| {
            let mut f = l.splitn(4, '\t');
            let path = f.next()?.split(',').map(|n| n.parse().ok()).collect::<Option<Vec<usize>>>()?;
            let off = f.next()?.parse().ok()?;
            let zoom: f32 = f.next()?.parse().ok()?;
            let file = f.next().filter(|s| !s.is_empty())?;
            (!path.is_empty() && zoom.is_finite()).then(|| (PathBuf::from(file), Place { path, off, zoom }))
        })
        .collect()
}

fn format(list: &[(PathBuf, Place)]) -> String {
    list.iter()
        .map(|(file, p)| format!("{}\t{}\t{}\t{}", p.path.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(","), p.off, p.zoom, file.display()))
        .collect::<Vec<_>>()
        .join("\n")
}

fn load() -> Vec<(PathBuf, Place)> {
    places_file().and_then(|f| std::fs::read_to_string(f).ok()).map(|t| parse(&t)).unwrap_or_default()
}

fn store(list: &[(PathBuf, Place)]) {
    let Some(f) = places_file() else { return };
    // An empty list leaves no file behind.
    if list.is_empty() {
        let _ = std::fs::remove_file(f);
        return;
    }
    let _ = std::fs::create_dir_all(f.parent().unwrap());
    let _ = std::fs::write(f, format(list));
}

/// Forget every remembered place (the recent list was cleared or turned off).
pub fn forget_all() {
    store(&[]);
}

/// Forget one document's place (removed from the recent list).
pub fn forget(p: &Path) {
    let k = key(p);
    let mut list = load();
    let n = list.len();
    list.retain(|(f, _)| f != &k);
    if list.len() != n {
        store(&list);
    }
}

impl App {
    /// Remember where the caret is in the current file, before it is closed or replaced.
    pub(super) fn remember_place(&mut self) {
        let Some(file) = self.doc.path.clone() else { return };
        // Still offering the old place (nothing done since opening): keep it.
        if !self.settings.remember_recent || self.welcome.is_some() || self.caret.story != Story::Body {
            return;
        }
        let k = key(&file);
        let mut list = load();
        list.retain(|(f, _)| f != &k);
        // At the very start there is nothing to continue from.
        if self.caret != edit::start_of_doc(&self.doc) {
            list.insert(0, (k, Place { path: self.caret.path.clone(), off: self.caret.off, zoom: self.zoom }));
            list.truncate(MAX_PLACES);
        }
        store(&list);
    }

    /// After opening `p`: offer its remembered place, if there is one still in the document.
    pub(super) fn offer_place(&mut self, p: &Path) {
        self.welcome = None;
        if !self.settings.remember_recent {
            return;
        }
        let k = key(p);
        let Some((_, place)) = load().into_iter().find(|(f, _)| f == &k) else { return };
        // The file may have changed elsewhere since: use the nearest position that exists now.
        let pos = edit::clamp(&self.doc, &Pos::body(place.path, place.off));
        if pos == edit::start_of_doc(&self.doc) {
            return;
        }
        self.welcome = Some(Welcome { pos, zoom: place.zoom.clamp(0.1, 5.0), doc_gen: self.doc_gen, caret: self.caret.clone() });
    }
}

/// The "Welcome back!" banner at the top right of the document area.
pub(super) fn banner(app: &mut App, ui: &mut egui::Ui, area: egui::Rect) {
    let Some(w) = &app.welcome else { return };
    // Typing or moving the caret dismisses it, as in Word (Esc: see `canvas::document_area`).
    if app.doc_gen != w.doc_gen || app.caret != w.caret {
        app.welcome = None;
        return;
    }
    let page = app.locate(&w.pos).map(|(pi, _)| pi + 1);
    let mut go = false;
    let mut close = false;
    egui::Area::new(egui::Id::NULL.with("welcome-back"))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::pos2(area.right() - 28.0, area.top() + 14.0))
        .pivot(egui::Align2::RIGHT_TOP)
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(pal().window)
                .stroke(egui::Stroke::new(1.0, pal().sep))
                .corner_radius(6.0)
                .shadow(egui::Shadow { offset: [0, 3], blur: 12, spread: 0, color: egui::Color32::from_black_alpha(60) })
                .inner_margin(egui::Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.set_max_width(300.0);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(tr("Welcome back!")).strong().size(14.0).color(pal().text));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(egui::Button::new(egui::RichText::new("✕").color(pal().text_dim)).frame(false)).on_hover_text(tr("Close")).clicked() {
                                close = true;
                            }
                        });
                    });
                    let text = match page {
                        Some(n) => tf("Pick up where you left off, on page {}.", &[&n]),
                        None => tr("Pick up where you left off.").to_string(),
                    };
                    ui.label(egui::RichText::new(text).size(12.5).color(pal().text_dim));
                    ui.add_space(4.0);
                    let b = egui::Button::new(egui::RichText::new(tr("Continue")).color(egui::Color32::WHITE)).fill(pal().accent);
                    if ui.add(b).clicked() {
                        go = true;
                    }
                });
        });
    if go && let Some(w) = app.welcome.take() {
        app.zoom = w.zoom;
        app.set_caret(w.pos, false);
    } else if close {
        app.welcome = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_round_trip() {
        let list = vec![
            (PathBuf::from("/home/a/My doc, v2.docx"), Place { path: vec![3], off: 17, zoom: 1.25 }),
            (PathBuf::from("/tmp/t.docx"), Place { path: vec![4, 0, 1, 2], off: 0, zoom: 0.8 }),
        ];
        assert_eq!(parse(&format(&list)), list);
        // Damaged lines are skipped, not fatal.
        assert_eq!(parse("x\t1\t1\t/a.docx\n\n1\t2\tnan\t/b.docx\n2\t5\t1\t").len(), 0);
    }
}
