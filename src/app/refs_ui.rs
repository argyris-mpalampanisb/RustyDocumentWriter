//! References tab (and Insert ▸ Links): menus and dialogs for the table of contents,
//! notes, citations, captions, cross-references, the index, the table of authorities,
//! links and bookmarks.

use super::theme::*;
use super::{tf, tr, App, Cmd};
use egui::{vec2, Ui};
use rusty_document_writer::citations::{self, Source};
use rusty_document_writer::layout::Story;
use rusty_document_writer::references::{self, LinkTarget, TocOptions, XrefKind, XrefShow};

/// An open References dialog.
pub enum Dlg {
    Toc(TocOptions),
    Caption { label: String, text: String, above: bool, exclude: bool, new_label: String },
    TableOfFigures { label: String },
    CrossRef { kind: XrefKind, label: String, show: XrefShow, link: bool, pick: usize },
    MarkEntry { main: String, sub: String },
    Index { columns: usize },
    MarkCitation { long: String, short: String, category: usize },
    Toa { category: Option<usize> },
    Link { text: String, url: String, anchor: Option<String>, place: bool, editing: bool },
    Bookmark { name: String },
    Source { src: Source, editing: bool, then_cite: bool },
    ManageSources { pick: Option<String> },
}

fn menu_item(ui: &mut Ui, text: &str) -> bool {
    super::ribbon::menu_item(ui, text)
}

fn heading(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(tr(text)).small().strong().color(pal().text_dim));
}

/// Caption labels: the built-in ones plus any used in the document.
fn labels(app: &App) -> Vec<String> {
    // Labels go into the document in the interface language (as in Word).
    let mut v: Vec<String> = references::CAPTION_LABELS.iter().map(|s| tr(s).to_string()).collect();
    for (_, l, _) in references::captions(&app.doc) {
        if !v.contains(&l) {
            v.push(l);
        }
    }
    v
}

// ---------------------------------------------------------------------------
// Ribbon menus

pub fn toc_menu(app: &App, r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(260.0);
        heading(ui, "Built-In");
        for (name, title) in [("Automatic Table 1", "Contents"), ("Automatic Table 2", "Table of Contents")] {
            let (rect, resp) = ui.allocate_exact_size(vec2(260.0, 74.0), egui::Sense::click());
            let p = ui.painter();
            if resp.hovered() {
                p.rect_filled(rect, 3.0, pal().hover);
            }
            p.text(rect.left_top() + vec2(8.0, 4.0), egui::Align2::LEFT_TOP, tr(name), ui_font(11.5), pal().text_dim);
            let page = egui::Rect::from_min_size(rect.left_top() + vec2(8.0, 22.0), vec2(244.0, 48.0));
            p.rect_filled(page, 0.0, egui::Color32::WHITE);
            p.text(page.left_top() + vec2(6.0, 3.0), egui::Align2::LEFT_TOP, tr(title), ui_font(11.0), egui::Color32::from_rgb(0x0F, 0x47, 0x61));
            for (k, ind) in [(0, 0.0), (1, 10.0), (2, 20.0)] {
                let y = page.top() + 22.0 + k as f32 * 8.0;
                p.hline((page.left() + 6.0 + ind)..=(page.left() + 120.0), y, egui::Stroke::new(1.0, egui::Color32::from_gray(0x70)));
                let mut x = page.left() + 124.0;
                while x < page.right() - 18.0 {
                    p.circle_filled(egui::pos2(x, y), 0.6, egui::Color32::from_gray(0x90));
                    x += 3.0;
                }
                p.text(egui::pos2(page.right() - 8.0, y), egui::Align2::RIGHT_CENTER, format!("{}", k + 1), ui_font(8.0), egui::Color32::from_gray(0x50));
            }
            if resp.clicked() {
                cmds.push(Cmd::InsertToc(Some(TocOptions { title: tr(title).to_string(), ..Default::default() })));
                ui.close();
            }
        }
        ui.separator();
        if menu_item(ui, "Custom Table of Contents…") {
            cmds.push(Cmd::InsertToc(None));
        }
        let has = app.doc.toc_options().is_some();
        if ui.add_enabled(has, egui::Button::new(tr("Remove Table of Contents")).frame(false).min_size(vec2(ui.min_rect().width().max(150.0), 24.0))).clicked() {
            cmds.push(Cmd::RemoveToc);
        }
    });
}

pub fn add_text_menu(r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(200.0);
        if menu_item(ui, "Do Not Show in Table of Contents") {
            cmds.push(Cmd::AddText(0));
        }
        for l in 1..=3 {
            if ui.add(egui::Button::new(tf("Level {}", &[&l])).frame(false).min_size(vec2(ui.min_rect().width().max(150.0), 24.0))).clicked() {
                cmds.push(Cmd::AddText(l));
            }
        }
    });
}

pub fn next_note_menu(r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(190.0);
        for (label, fwd, end) in [("Next Footnote", true, false), ("Previous Footnote", false, false), ("Next Endnote", true, true), ("Previous Endnote", false, true)] {
            if menu_item(ui, label) {
                cmds.push(Cmd::NextNote(fwd, end));
            }
        }
    });
}

pub fn citation_menu(app: &App, r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(300.0);
        let (list, _) = citations::sources(&app.doc);
        if !list.is_empty() {
            for s in &list {
                if ui.add(egui::Button::new(s.label()).frame(false).min_size(vec2(ui.min_rect().width().max(150.0), 24.0))).clicked() {
                    cmds.push(Cmd::InsertCitation(s.tag.clone()));
                }
            }
            ui.separator();
        }
        if menu_item(ui, "Add New Source…") {
            cmds.push(Cmd::NewSource(true));
        }
    });
}

pub fn style_menu(app: &App, r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(140.0);
        let (_, cur) = citations::sources(&app.doc);
        for (i, (name, ..)) in citations::STYLES.iter().enumerate() {
            let label = if i == cur { format!("✓  {name}") } else { format!("     {name}") };
            if ui.add(egui::Button::new(label).frame(false).min_size(vec2(ui.min_rect().width().max(150.0), 24.0))).clicked() {
                cmds.push(Cmd::CitationStyle(i));
            }
        }
    });
}

pub fn bibliography_menu(r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(220.0);
        heading(ui, "Built-In");
        for (label, heading) in [("Bibliography", "Bibliography"), ("References", "References"), ("Works Cited", "Works Cited")] {
            if ui.add(egui::Button::new(tr(label)).frame(false).min_size(vec2(ui.min_rect().width().max(150.0), 24.0))).clicked() {
                cmds.push(Cmd::InsertBibliography(Some(heading)));
            }
        }
        ui.separator();
        if menu_item(ui, "Insert Bibliography") {
            cmds.push(Cmd::InsertBibliography(None));
        }
    });
}

// ---------------------------------------------------------------------------
// Opening dialogs

impl App {
    pub fn open_caption(&mut self) {
        // Tables get captions above; pictures below (Word's defaults).
        let in_table = self.caret.story == Story::Body && self.caret.path.len() >= 4;
        let label = tr(if in_table { "Table" } else { "Figure" });
        self.refs_dlg = Some(Dlg::Caption { label: label.into(), text: String::new(), above: in_table, exclude: false, new_label: String::new() });
    }

    pub fn open_link(&mut self) {
        let sel = if self.has_sel() {
            let (a, b) = self.sel();
            rusty_document_writer::edit::selected_text(&self.doc, &a, &b)
        } else {
            String::new()
        };
        let (text, url, anchor, editing) = match references::hyperlink_at(&self.doc, &self.caret) {
            Some((LinkTarget::Url(u), t, _, _)) => (t, u, None, true),
            Some((LinkTarget::Anchor(a), t, _, _)) => (t, String::new(), Some(a), true),
            None => (sel, String::new(), None, false),
        };
        self.refs_dlg = Some(Dlg::Link { place: anchor.is_some(), text, url, anchor, editing });
    }

    pub fn open_mark_entry(&mut self) {
        let sel = if self.has_sel() {
            let (a, b) = self.sel();
            rusty_document_writer::edit::selected_text(&self.doc, &a, &b)
        } else {
            String::new()
        };
        self.refs_dlg = Some(Dlg::MarkEntry { main: sel.trim().to_string(), sub: String::new() });
    }

    pub fn open_mark_citation(&mut self) {
        let sel = if self.has_sel() {
            let (a, b) = self.sel();
            rusty_document_writer::edit::selected_text(&self.doc, &a, &b)
        } else {
            String::new()
        };
        self.refs_dlg = Some(Dlg::MarkCitation { long: sel.trim().to_string(), short: sel.trim().to_string(), category: 1 });
    }

    pub fn open_new_source(&mut self, then_cite: bool) {
        self.refs_dlg = Some(Dlg::Source { src: Source { kind: "Book".into(), authors: vec![(String::new(), String::new())], ..Default::default() }, editing: false, then_cite });
    }
}

// ---------------------------------------------------------------------------
// Dialogs

fn ok_cancel(ui: &mut Ui, ok_label: &str) -> (bool, bool) {
    let (mut ok, mut cancel) = (false, false);
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if ui.button(format!("  {}  ", tr(ok_label))).clicked() {
            ok = true;
        }
        if ui.button(format!("  {}  ", tr("Cancel"))).clicked() {
            cancel = true;
        }
    });
    (ok, cancel)
}

pub fn dialog(app: &mut App, ctx: &egui::Context, cmds: &mut Vec<Cmd>) {
    let Some(mut dlg) = app.refs_dlg.take() else { return };
    let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let mut close = esc;
    let modal = |id: &str, w: f32, title: &str, body: &mut dyn FnMut(&mut Ui)| {
        egui::Modal::new(egui::Id::NULL.with(id)).show(ctx, |ui| {
            ui.set_width(w);
            ui.heading(tr(title));
            ui.add_space(6.0);
            body(ui);
        });
    };
    match &mut dlg {
        Dlg::Toc(o) => modal("toc", 380.0, "Table of Contents", &mut |ui| {
            egui::Grid::new("toc-g").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                ui.label(tr("Title:"));
                ui.add(egui::TextEdit::singleline(&mut o.title).desired_width(200.0));
                ui.end_row();
                ui.label(tr("Show levels:"));
                ui.add(egui::DragValue::new(&mut o.levels).range(1..=9));
                ui.end_row();
                ui.label(tr("Tab leader:"));
                let names = [("dot", "....."), ("hyphen", "-----"), ("underscore", "_____"), ("none", "(none)")];
                let cur = names.iter().find(|n| n.0 == o.leader).map(|n| n.1).unwrap_or(".....");
                egui::ComboBox::from_id_salt("toc-leader").selected_text(tr(cur)).show_ui(ui, |ui| {
                    for (v, n) in names {
                        if ui.selectable_label(o.leader == v, tr(n)).clicked() {
                            o.leader = v.into();
                        }
                    }
                });
                ui.end_row();
            });
            ui.checkbox(&mut o.page_numbers, tr("Show page numbers"));
            ui.add_enabled(o.page_numbers, egui::Checkbox::new(&mut o.right_align, tr("Right align page numbers")));
            let (ok, cancel) = ok_cancel(ui, "OK");
            if ok {
                cmds.push(Cmd::ApplyToc(o.clone()));
                close = true;
            }
            close |= cancel;
        }),
        Dlg::Caption { label, text, above, exclude, new_label } => {
            let all = labels(app);
            modal("caption", 400.0, "Caption", &mut |ui| {
                let shown = if *exclude { String::new() } else { format!("{label} 1") };
                ui.label(tr("Caption:"));
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(&shown).strong());
                    ui.add(egui::TextEdit::singleline(text).desired_width(260.0).hint_text(tr("caption text")));
                });
                egui::Grid::new("cap-g").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    ui.label(tr("Label:"));
                    egui::ComboBox::from_id_salt("cap-label").selected_text(tr(label.as_str())).show_ui(ui, |ui| {
                        for l in &all {
                            if ui.selectable_label(label == l, tr(l)).clicked() {
                                *label = l.clone();
                            }
                        }
                    });
                    ui.end_row();
                    ui.label(tr("Position:"));
                    egui::ComboBox::from_id_salt("cap-pos").selected_text(tr(if *above { "Above selected item" } else { "Below selected item" })).show_ui(ui, |ui| {
                        ui.selectable_value(above, true, tr("Above selected item"));
                        ui.selectable_value(above, false, tr("Below selected item"));
                    });
                    ui.end_row();
                });
                ui.checkbox(exclude, tr("Exclude label from caption"));
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(new_label).desired_width(140.0).hint_text(tr("New label")));
                    if ui.button(tr("New Label…")).clicked() && !new_label.trim().is_empty() {
                        *label = new_label.trim().replace(' ', "_");
                        new_label.clear();
                    }
                });
                let (ok, cancel) = ok_cancel(ui, "OK");
                if ok {
                    cmds.push(Cmd::ApplyCaption(label.clone(), text.trim().to_string(), *above, *exclude));
                    close = true;
                }
                close |= cancel;
            });
        }
        Dlg::TableOfFigures { label } => {
            let all = labels(app);
            modal("tof", 340.0, "Table of Figures", &mut |ui| {
                ui.horizontal(|ui| {
                    ui.label(tr("Caption label:"));
                    egui::ComboBox::from_id_salt("tof-label").selected_text(tr(label.as_str())).show_ui(ui, |ui| {
                        for l in &all {
                            if ui.selectable_label(label == l, tr(l)).clicked() {
                                *label = l.clone();
                            }
                        }
                    });
                });
                let (ok, cancel) = ok_cancel(ui, "OK");
                if ok {
                    cmds.push(Cmd::ApplyTableOfFigures(label.clone()));
                    close = true;
                }
                close |= cancel;
            });
        }
        Dlg::CrossRef { kind, label, show, link, pick } => {
            let all = labels(app);
            let targets = references::xref_targets(&app.doc, *kind, label);
            modal("xref", 480.0, "Cross-reference", &mut |ui| {
                egui::Grid::new("xref-g").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    ui.label(tr("Reference type:"));
                    let kinds: Vec<(XrefKind, String)> = [(XrefKind::Heading, "Heading".to_string()), (XrefKind::Bookmark, "Bookmark".into()), (XrefKind::Footnote, "Footnote".into()), (XrefKind::Endnote, "Endnote".into())]
                        .into_iter()
                        .chain(all.iter().map(|l| (XrefKind::Caption, l.clone())))
                        .collect();
                    let cur = if *kind == XrefKind::Caption { label.clone() } else { kinds.iter().find(|k| k.0 == *kind).map(|k| k.1.clone()).unwrap_or_default() };
                    egui::ComboBox::from_id_salt("xref-kind").width(200.0).selected_text(tr(&cur)).show_ui(ui, |ui| {
                        for (k, name) in &kinds {
                            if ui.selectable_label(*kind == *k && (*k != XrefKind::Caption || label == name), tr(name)).clicked() {
                                *kind = *k;
                                if *k == XrefKind::Caption {
                                    *label = name.clone();
                                }
                                *pick = 0;
                                *show = match k {
                                    XrefKind::Footnote | XrefKind::Endnote => XrefShow::Number,
                                    XrefKind::Caption => XrefShow::Number,
                                    _ => XrefShow::Text,
                                };
                            }
                        }
                    });
                    ui.end_row();
                    ui.label(tr("Insert reference to:"));
                    let opts: Vec<(XrefShow, &str)> = match kind {
                        XrefKind::Heading => vec![(XrefShow::Text, "Heading text"), (XrefShow::PageNumber, "Page number"), (XrefShow::AboveBelow, "Above/below")],
                        XrefKind::Bookmark => vec![(XrefShow::Text, "Bookmark text"), (XrefShow::PageNumber, "Page number"), (XrefShow::AboveBelow, "Above/below")],
                        XrefKind::Footnote => vec![(XrefShow::Number, "Footnote number"), (XrefShow::PageNumber, "Page number"), (XrefShow::AboveBelow, "Above/below")],
                        XrefKind::Endnote => vec![(XrefShow::Number, "Endnote number"), (XrefShow::PageNumber, "Page number"), (XrefShow::AboveBelow, "Above/below")],
                        XrefKind::Caption => vec![(XrefShow::Text, "Entire caption"), (XrefShow::Number, "Only label and number"), (XrefShow::CaptionText, "Only caption text"), (XrefShow::PageNumber, "Page number"), (XrefShow::AboveBelow, "Above/below")],
                    };
                    let cur = opts.iter().find(|o| o.0 == *show).map(|o| o.1).unwrap_or(opts[0].1);
                    egui::ComboBox::from_id_salt("xref-show").width(200.0).selected_text(tr(cur)).show_ui(ui, |ui| {
                        for (v, n) in &opts {
                            ui.selectable_value(show, *v, tr(n));
                        }
                    });
                    ui.end_row();
                });
                ui.checkbox(link, tr("Insert as hyperlink"));
                ui.label(tr("For which item:"));
                egui::Frame::new().stroke(egui::Stroke::new(1.0, pal().sep)).show(ui, |ui| {
                    egui::ScrollArea::vertical().max_height(220.0).min_scrolled_height(220.0).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if targets.is_empty() {
                            ui.label(egui::RichText::new(tr("Nothing of this kind in the document.")).color(pal().text_dim));
                        }
                        for (i, (t, _)) in targets.iter().enumerate() {
                            let short: String = t.chars().take(70).collect();
                            if ui.selectable_label(*pick == i, short).clicked() {
                                *pick = i;
                            }
                        }
                    });
                });
                let (ok, cancel) = ok_cancel(ui, "Insert");
                if ok {
                    if let Some((_, key)) = targets.get(*pick) {
                        cmds.push(Cmd::ApplyCrossRef(*kind, key.clone(), *show, *link));
                    }
                    close = true;
                }
                close |= cancel;
            });
        }
        Dlg::MarkEntry { main, sub } => modal("mark-entry", 380.0, "Mark Index Entry", &mut |ui| {
            egui::Grid::new("me-g").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                ui.label(tr("Main entry:"));
                ui.add(egui::TextEdit::singleline(main).desired_width(220.0));
                ui.end_row();
                ui.label(tr("Subentry:"));
                ui.add(egui::TextEdit::singleline(sub).desired_width(220.0));
                ui.end_row();
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.add_enabled(!main.trim().is_empty(), egui::Button::new(tr("Mark"))).clicked() {
                    cmds.push(Cmd::ApplyMarkEntry(main.trim().to_string(), sub.trim().to_string(), false));
                    close = true;
                }
                if ui.add_enabled(!main.trim().is_empty(), egui::Button::new(tr("Mark All"))).clicked() {
                    cmds.push(Cmd::ApplyMarkEntry(main.trim().to_string(), sub.trim().to_string(), true));
                    close = true;
                }
                if ui.button(tr("Close")).clicked() {
                    close = true;
                }
            });
        }),
        Dlg::Index { columns } => modal("index", 300.0, "Index", &mut |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("Columns:"));
                ui.add(egui::DragValue::new(columns).range(1..=4));
            });
            let (ok, cancel) = ok_cancel(ui, "OK");
            if ok {
                cmds.push(Cmd::ApplyIndex(*columns));
                close = true;
            }
            close |= cancel;
        }),
        Dlg::MarkCitation { long, short, category } => modal("mark-cite", 420.0, "Mark Citation", &mut |ui| {
            egui::Grid::new("mc-g").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                ui.label(tr("Long citation:"));
                ui.add(egui::TextEdit::singleline(long).desired_width(260.0));
                ui.end_row();
                ui.label(tr("Short citation:"));
                ui.add(egui::TextEdit::singleline(short).desired_width(260.0));
                ui.end_row();
                ui.label(tr("Category:"));
                egui::ComboBox::from_id_salt("mc-cat").selected_text(tr(references::TOA_CATEGORIES[*category - 1])).show_ui(ui, |ui| {
                    for (i, c) in references::TOA_CATEGORIES.iter().enumerate() {
                        ui.selectable_value(category, i + 1, tr(c));
                    }
                });
                ui.end_row();
            });
            let (ok, cancel) = ok_cancel(ui, "Mark");
            if ok && !long.trim().is_empty() {
                cmds.push(Cmd::ApplyMarkCitation(long.trim().to_string(), if short.trim().is_empty() { long.trim().to_string() } else { short.trim().to_string() }, *category));
                close = true;
            }
            close |= cancel;
        }),
        Dlg::Toa { category } => modal("toa", 320.0, "Table of Authorities", &mut |ui| {
            ui.label(tr("Category:"));
            egui::ComboBox::from_id_salt("toa-cat").selected_text(category.map(|c| tr(references::TOA_CATEGORIES[c - 1])).unwrap_or(tr("All"))).show_ui(ui, |ui| {
                ui.selectable_value(category, None, tr("All"));
                for (i, c) in references::TOA_CATEGORIES.iter().enumerate() {
                    ui.selectable_value(category, Some(i + 1), tr(c));
                }
            });
            let (ok, cancel) = ok_cancel(ui, "OK");
            if ok {
                cmds.push(Cmd::ApplyToa(*category));
                close = true;
            }
            close |= cancel;
        }),
        Dlg::Link { text, url, anchor, place, editing } => {
            let marks: Vec<String> = references::bookmarks(&app.doc, false).into_iter().map(|b| b.0).collect();
            let heads = references::xref_targets(&app.doc, XrefKind::Heading, "");
            modal("link", 460.0, "Insert Hyperlink", &mut |ui| {
                egui::Grid::new("link-g").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    ui.label(tr("Text to display:"));
                    ui.add(egui::TextEdit::singleline(text).desired_width(300.0));
                    ui.end_row();
                    ui.label(tr("Link to:"));
                    ui.horizontal(|ui| {
                        ui.radio_value(place, false, tr("Web page or file"));
                        ui.radio_value(place, true, tr("Place in this document"));
                    });
                    ui.end_row();
                });
                if !*place {
                    ui.horizontal(|ui| {
                        ui.label(tr("Address:"));
                        ui.add(egui::TextEdit::singleline(url).desired_width(330.0).hint_text("https://"));
                    });
                } else {
                    egui::Frame::new().stroke(egui::Stroke::new(1.0, pal().sep)).show(ui, |ui| {
                        egui::ScrollArea::vertical().max_height(200.0).min_scrolled_height(200.0).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(egui::RichText::new(tr("Headings")).strong());
                            for (t, key) in &heads {
                                let name = format!("#heading:{key}");
                                if ui.selectable_label(anchor.as_deref() == Some(name.as_str()), t).clicked() {
                                    *anchor = Some(name);
                                }
                            }
                            ui.label(egui::RichText::new(tr("Bookmarks")).strong());
                            for m in &marks {
                                if ui.selectable_label(anchor.as_deref() == Some(m.as_str()), m).clicked() {
                                    *anchor = Some(m.clone());
                                }
                            }
                        });
                    });
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(format!("  {}  ", tr("OK"))).clicked() {
                        let target = if *place { anchor.clone().map(LinkTarget::Anchor) } else { (!url.trim().is_empty()).then(|| LinkTarget::Url(normalize_url(url.trim()))) };
                        if let Some(t) = target {
                            cmds.push(Cmd::ApplyLink(text.clone(), t, *editing));
                        }
                        close = true;
                    }
                    if *editing && ui.button(tr("Remove Link")).clicked() {
                        cmds.push(Cmd::RemoveLink);
                        close = true;
                    }
                    if ui.button(format!("  {}  ", tr("Cancel"))).clicked() {
                        close = true;
                    }
                });
            });
        }
        Dlg::Bookmark { name } => {
            let marks = references::bookmarks(&app.doc, false);
            modal("bookmark", 360.0, "Bookmark", &mut |ui| {
                ui.label(tr("Bookmark name:"));
                ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY));
                egui::Frame::new().stroke(egui::Stroke::new(1.0, pal().sep)).show(ui, |ui| {
                    egui::ScrollArea::vertical().max_height(180.0).min_scrolled_height(180.0).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for (m, _) in &marks {
                            if ui.selectable_label(name == m, m).clicked() {
                                *name = m.clone();
                            }
                        }
                    });
                });
                let valid = !name.is_empty() && name.chars().next().is_some_and(|c| c.is_alphabetic()) && name.chars().all(|c| c.is_alphanumeric() || c == '_') && name.chars().count() <= 40;
                let exists = marks.iter().any(|(m, _)| m == name);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add_enabled(valid, egui::Button::new(tr("Add"))).clicked() {
                        cmds.push(Cmd::ApplyBookmark(name.clone()));
                        close = true;
                    }
                    if ui.add_enabled(exists, egui::Button::new(tr("Delete"))).clicked() {
                        cmds.push(Cmd::DeleteBookmark(name.clone()));
                    }
                    if ui.add_enabled(exists, egui::Button::new(tr("Go To"))).clicked() {
                        cmds.push(Cmd::GoToBookmark(name.clone()));
                        close = true;
                    }
                    if ui.button(tr("Close")).clicked() {
                        close = true;
                    }
                });
                if !name.is_empty() && !valid {
                    ui.label(egui::RichText::new(tr("Bookmark names start with a letter and use only letters, numbers and _.")).small().color(pal().text_dim));
                }
            });
        }
        Dlg::Source { src, editing, then_cite } => modal("source", 520.0, if *editing { "Edit Source" } else { "Create Source" }, &mut |ui| {
            egui::Grid::new("src-g").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                ui.label(tr("Type of Source"));
                let cur = citations::SOURCE_TYPES.iter().find(|t| t.0 == src.kind).map(|t| t.1).unwrap_or("Book");
                egui::ComboBox::from_id_salt("src-type").width(240.0).selected_text(tr(cur)).show_ui(ui, |ui| {
                    for (k, n) in citations::SOURCE_TYPES {
                        if ui.selectable_label(src.kind == *k, tr(n)).clicked() {
                            src.kind = k.to_string();
                        }
                    }
                });
                ui.end_row();
                ui.label(tr("Author"));
                ui.vertical(|ui| {
                    let mut remove = None;
                    for (i, (last, first)) in src.authors.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(last).desired_width(150.0).hint_text(tr("Last")));
                            ui.add(egui::TextEdit::singleline(first).desired_width(150.0).hint_text(tr("First")));
                            if ui.small_button("✕").clicked() {
                                remove = Some(i);
                            }
                        });
                    }
                    if let Some(i) = remove {
                        src.authors.remove(i);
                    }
                    if ui.small_button(tr("Add author")).clicked() {
                        src.authors.push((String::new(), String::new()));
                    }
                });
                ui.end_row();
                let wanted: &[&str] = match src.kind.as_str() {
                    "JournalArticle" => &["Title", "JournalName", "Year", "Volume", "Issue", "Pages", "URL"],
                    "ArticleInAPeriodical" => &["Title", "PeriodicalTitle", "Year", "Pages", "URL"],
                    "InternetSite" | "DocumentFromInternetSite" => &["Title", "InternetSiteTitle", "Year", "URL"],
                    "Report" => &["Title", "Year", "Publisher", "City", "Institution"],
                    _ => &["Title", "Year", "City", "Publisher", "URL"],
                };
                for (k, label) in citations::FIELDS.iter().filter(|f| wanted.contains(&f.0)) {
                    ui.label(tr(label));
                    let mut v = src.get(k).to_string();
                    if ui.add(egui::TextEdit::singleline(&mut v).desired_width(320.0)).changed() {
                        src.set(k, &v);
                    }
                    ui.end_row();
                }
                ui.label(tr("Tag name"));
                ui.label(if src.tag.is_empty() { tr("(automatic)").to_string() } else { src.tag.clone() });
                ui.end_row();
            });
            let (ok, cancel) = ok_cancel(ui, "OK");
            if ok {
                let mut s = src.clone();
                s.authors.retain(|a| !a.0.trim().is_empty() || !a.1.trim().is_empty());
                for a in s.authors.iter_mut() {
                    a.0 = a.0.trim().to_string();
                    a.1 = a.1.trim().to_string();
                }
                if !s.get("Title").is_empty() || !s.authors.is_empty() {
                    if s.tag.is_empty() {
                        let taken: Vec<String> = citations::sources(&app.doc).0.into_iter().map(|x| x.tag).collect();
                        s.tag = s.make_tag(&taken);
                    }
                    cmds.push(Cmd::SaveSource(s, *then_cite));
                }
                close = true;
            }
            close |= cancel;
        }),
        Dlg::ManageSources { pick } => {
            let (list, _) = citations::sources(&app.doc);
            let mut next: Option<Dlg> = None;
            modal("manage", 520.0, "Source Manager", &mut |ui| {
                ui.label(tr("Current list"));
                egui::Frame::new().stroke(egui::Stroke::new(1.0, pal().sep)).show(ui, |ui| {
                    egui::ScrollArea::vertical().max_height(240.0).min_scrolled_height(240.0).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if list.is_empty() {
                            ui.label(egui::RichText::new(tr("No sources yet.")).color(pal().text_dim));
                        }
                        for s in &list {
                            if ui.selectable_label(pick.as_deref() == Some(s.tag.as_str()), s.label()).clicked() {
                                *pick = Some(s.tag.clone());
                            }
                        }
                    });
                });
                let sel = pick.as_ref().and_then(|t| list.iter().find(|s| s.tag == *t)).cloned();
                if let Some(s) = &sel {
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(tr("Preview (APA):")).small().color(pal().text_dim));
                    ui.label(s.label());
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(tr("New…")).clicked() {
                        next = Some(Dlg::Source { src: Source { kind: "Book".into(), authors: vec![(String::new(), String::new())], ..Default::default() }, editing: false, then_cite: false });
                    }
                    if ui.add_enabled(sel.is_some(), egui::Button::new(tr("Edit…"))).clicked() {
                        next = sel.clone().map(|s| Dlg::Source { src: s, editing: true, then_cite: false });
                    }
                    if ui.add_enabled(sel.is_some(), egui::Button::new(tr("Delete"))).clicked() {
                        if let Some(s) = &sel {
                            cmds.push(Cmd::DeleteSource(s.tag.clone()));
                        }
                        *pick = None;
                    }
                    if ui.add_enabled(sel.is_some(), egui::Button::new(tr("Insert Citation"))).clicked() {
                        if let Some(s) = &sel {
                            cmds.push(Cmd::InsertCitation(s.tag.clone()));
                        }
                        close = true;
                    }
                    if ui.button(tr("Close")).clicked() {
                        close = true;
                    }
                });
            });
            if let Some(n) = next {
                dlg = n;
            }
        }
    }
    if !close {
        app.refs_dlg = Some(dlg);
    }
}

/// `example.com` → `https://example.com`; mail addresses get `mailto:`.
pub fn normalize_url(u: &str) -> String {
    if u.contains("://") || u.starts_with("mailto:") || u.starts_with('/') || u.starts_with("file:") {
        u.to_string()
    } else if u.contains('@') && !u.contains('/') {
        format!("mailto:{u}")
    } else {
        format!("https://{u}")
    }
}

/// Open a web address or file with the system's handler.
pub fn open_url(url: &str) {
    // A link to a network share (`\\host\x`, `file://host/x`) would make Windows connect to that host and
    // offer the user's credentials: not opened (Word warns about these too).
    let t = url.trim();
    if t.starts_with("\\\\") || t.starts_with("//") || (t.to_ascii_lowercase().starts_with("file://") && !t.to_ascii_lowercase().starts_with("file:///")) {
        return;
    }
    // Not `cmd /C start`: cmd.exe treats `&`, `|`, `^` in the URL as commands, so a crafted link
    // in a received document could run a program. rundll32 hands the URL to the shell as is.
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", t]).spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(t).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(t).spawn();
    let _ = r;
}
