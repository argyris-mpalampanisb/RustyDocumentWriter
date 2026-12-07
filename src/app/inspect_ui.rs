//! File ▸ Info ▸ Inspect Document: choose what to look for, see what the document
//! carries, and remove it category by category (`rusty_document_writer::inspect`).

use super::theme::pal;
use super::{tf, tr, App};
use egui::{Color32, RichText};
use rusty_document_writer::edit;
use rusty_document_writer::inspect::{self, Category, Detail, Finding, CATEGORIES};

pub struct InspectState {
    /// Categories ticked for inspection.
    chosen: Vec<Category>,
    /// The last inspection, once it has run.
    results: Option<Vec<Finding>>,
    /// Categories cleaned since the last inspection.
    removed: Vec<Category>,
}

impl InspectState {
    pub fn new() -> InspectState {
        InspectState { chosen: CATEGORIES.to_vec(), results: None, removed: Vec::new() }
    }
}

fn line(d: &Detail) -> String {
    let values = d.values(line);
    let refs: Vec<&dyn std::fmt::Display> = values.iter().map(|v| v as &dyn std::fmt::Display).collect();
    tf(d.text, &refs)
}

pub fn dialog(app: &mut App, ctx: &egui::Context) {
    let autosaving = app.settings.autosave && app.can_autosave();
    let Some(st) = app.inspect.as_mut() else { return };
    let (mut close, mut run, mut remove) = (false, false, None);
    egui::Modal::new(egui::Id::NULL.with("inspect")).show(ctx, |ui| {
        ui.set_width(560.0);
        ui.heading(tr("Document Inspector"));
        ui.add_space(4.0);
        match &st.results {
            None => {
                ui.label(tr("To check the document for the selected content, click Inspect."));
                ui.add_space(8.0);
                egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                    for c in CATEGORIES {
                        let mut on = st.chosen.contains(&c);
                        if ui.checkbox(&mut on, RichText::new(tr(c.title())).strong()).changed() {
                            if on {
                                st.chosen.push(c);
                            } else {
                                st.chosen.retain(|x| *x != c);
                            }
                        }
                        ui.indent(c.title(), |ui| ui.label(RichText::new(tr(c.description())).small().color(pal().text_dim)));
                        ui.add_space(4.0);
                    }
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add_enabled(!st.chosen.is_empty(), egui::Button::new(format!("  {}  ", tr("Inspect")))).clicked() {
                        run = true;
                    }
                    if ui.button(tr("Close")).clicked() {
                        close = true;
                    }
                });
            }
            Some(results) => {
                ui.label(tr("Review the inspection results."));
                ui.add_space(8.0);
                egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                    for f in results.iter().filter(|f| st.chosen.contains(&f.category)) {
                        let cleaned = st.removed.contains(&f.category);
                        ui.horizontal(|ui| {
                            let (mark, color) = if f.details.is_empty() || cleaned { ("✔", Color32::from_rgb(0x2E, 0xA0, 0x43)) } else { ("!", Color32::from_rgb(0xE0, 0x8A, 0x1E)) };
                            ui.label(RichText::new(mark).strong().size(16.0).color(color));
                            ui.vertical(|ui| {
                                ui.set_width(390.0);
                                ui.label(RichText::new(tr(f.category.title())).strong());
                                if cleaned {
                                    ui.label(RichText::new(tr("All items were removed.")).small().color(pal().text_dim));
                                } else if f.details.is_empty() {
                                    ui.label(RichText::new(tr("No items were found.")).small().color(pal().text_dim));
                                } else {
                                    for d in &f.details {
                                        ui.label(RichText::new(format!("• {}", line(d))).small());
                                    }
                                }
                            });
                            if !f.details.is_empty() && !cleaned && ui.button(tr("Remove All")).clicked() {
                                remove = Some(f.category);
                            }
                        });
                        ui.add_space(6.0);
                    }
                });
                ui.add_space(6.0);
                let note = if autosaving {
                    tr("AutoSave is on: removed items are saved to the file when you close the Document Inspector, and Undo can't bring them back. To keep the original, use File ▸ Save As first.")
                } else {
                    tr("Removed items can't be brought back with Undo. If you change your mind, close the document without saving it.")
                };
                ui.label(RichText::new(note).small().color(if autosaving { Color32::from_rgb(0xE0, 0x8A, 0x1E) } else { pal().text_dim }));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(tr("Reinspect")).clicked() {
                        st.results = None;
                        st.removed.clear();
                    }
                    if ui.button(tr("Close")).clicked() {
                        close = true;
                    }
                });
            }
        }
    });
    if run {
        st.results = Some(inspect::inspect(&app.doc));
        st.removed.clear();
    }
    if let Some(c) = remove {
        match inspect::remove(&app.doc, &[c]) {
            Ok(d) => {
                app.doc = d;
                // The undo history holds the old content: it can't be replayed onto this document.
                app.undo.clear();
                app.redo.clear();
                app.layout = None;
                app.textures.clear();
                app.invalidate();
                app.caret = edit::clamp(&app.doc, &app.caret);
                app.anchor = app.caret.clone();
                if let Some(st) = app.inspect.as_mut() {
                    st.removed.push(c);
                }
            }
            Err(e) => app.dialog = super::Dialog::Message(tr("Couldn't remove the items").into(), e),
        }
    }
    if close {
        app.inspect = None;
    }
}
