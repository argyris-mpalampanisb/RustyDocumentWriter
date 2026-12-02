//! Review tab: proofing panes (Editor, Thesaurus, Accessibility), read aloud, language,
//! comments (balloons beside the page), tracked changes (markup, accept/reject,
//! Reviewing pane), compare and restrict editing.

use super::theme::*;
use super::{tf, tr, App, Cmd};
use egui::{pos2, vec2, Align2, Color32, Rect, Stroke, Ui};
use rusty_document_writer::edit::{self, Pos};
use rusty_document_writer::layout::Markup;
use rusty_document_writer::proofing::{self, Severity};
use rusty_document_writer::review::{self, RevKind};
use std::path::PathBuf;

/// The pane on the right of the document.
#[derive(Clone, Debug, PartialEq)]
pub enum Side {
    Editor,
    Thesaurus,
    Accessibility,
    Reviewing,
    Selection,
}

pub enum Dlg {
    Language { lang: String, no_proof: bool },
    Protect { mode: String, password: String, confirm: String },
    Unprotect { password: String, wrong: bool },
    Compare { original: Option<PathBuf>, revised: Option<PathBuf>, author: String },
}

/// Languages offered for proofing: (tag, name).
pub const LANGUAGES: &[(&str, &str)] = &[
    ("en-US", "English (United States)"),
    ("en-GB", "English (United Kingdom)"),
    ("el-GR", "Greek"),
    ("de-DE", "German"),
    ("fr-FR", "French"),
    ("es-ES", "Spanish"),
    ("it-IT", "Italian"),
    ("pt-PT", "Portuguese"),
    ("nl-NL", "Dutch"),
    ("ru-RU", "Russian"),
    ("pl-PL", "Polish"),
    ("tr-TR", "Turkish"),
];

pub fn language_name(tag: &str) -> String {
    LANGUAGES.iter().find(|l| l.0.eq_ignore_ascii_case(tag)).map(|l| tr(l.1).to_string()).unwrap_or_else(|| tag.to_string())
}

fn menu_item(ui: &mut Ui, text: &str) -> bool {
    super::ribbon::menu_item(ui, text)
}

fn check_item(ui: &mut Ui, text: &str, on: bool) -> bool {
    let label = if on { format!("✓  {}", tr(text)) } else { format!("     {}", tr(text)) };
    // Rows as wide as the menu (not the whole available width, which grows the popup).
    ui.add(egui::Button::new(label).frame(false).min_size(vec2(ui.min_rect().width().max(150.0), 24.0))).clicked()
}

// ---------------------------------------------------------------------------
// Ribbon menus

pub fn language_menu(r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(220.0);
        if menu_item(ui, "Set Proofing Language…") {
            cmds.push(Cmd::LanguageDialog);
        }
    });
}

pub fn delete_comment_menu(r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(240.0);
        if menu_item(ui, "Delete") {
            cmds.push(Cmd::DeleteComment(None));
        }
        if menu_item(ui, "Delete All Comments in Document") {
            cmds.push(Cmd::DeleteAllComments);
        }
    });
}

pub fn track_menu(app: &App, r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(200.0);
        let on = app.doc.settings.track_revisions;
        if check_item(ui, "For Everyone", on) {
            cmds.push(Cmd::TrackChanges(!on));
        }
    });
}

pub fn markup_menu(app: &App, r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(180.0);
        for (m, label) in [(Markup::Simple, "Simple Markup"), (Markup::All, "All Markup"), (Markup::None, "No Markup"), (Markup::Original, "Original")] {
            if check_item(ui, label, app.markup == m) {
                cmds.push(Cmd::SetMarkup(m));
            }
        }
    });
}

pub fn show_markup_menu(app: &App, r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(200.0);
        if check_item(ui, "Comments", app.show_comments) {
            cmds.push(Cmd::ToggleComments);
        }
        if check_item(ui, "Insertions and Deletions", app.markup == Markup::All) {
            cmds.push(Cmd::SetMarkup(if app.markup == Markup::All { Markup::Simple } else { Markup::All }));
        }
    });
}

pub fn accept_menu(r: &egui::Response, accept: bool, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(260.0);
        let items: [(&str, u8); 4] = if accept {
            [("Accept and Move to Next", 0), ("Accept This Change", 1), ("Accept All Changes", 2), ("Accept All Changes and Stop Tracking", 3)]
        } else {
            [("Reject and Move to Next", 0), ("Reject Change", 1), ("Reject All Changes", 2), ("Reject All Changes and Stop Tracking", 3)]
        };
        for (label, how) in items {
            if menu_item(ui, label) {
                cmds.push(Cmd::Resolve(accept, how));
            }
        }
        ui.separator();
        if menu_item(ui, "Previous Change") {
            cmds.push(Cmd::NextChange(false));
        }
        if menu_item(ui, "Next Change") {
            cmds.push(Cmd::NextChange(true));
        }
    });
}

pub fn compare_menu(r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(220.0);
        if menu_item(ui, "Compare…") {
            cmds.push(Cmd::CompareDialog);
        }
    });
}

pub fn protect_menu(app: &App, r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(220.0);
        if app.doc.settings.protection.is_some() {
            if menu_item(ui, "Stop Protection…") {
                cmds.push(Cmd::ProtectDialog);
            }
        } else if menu_item(ui, "Restrict Editing…") {
            cmds.push(Cmd::ProtectDialog);
        }
    });
}

// ---------------------------------------------------------------------------
// Side panes

fn pane_title(ui: &mut Ui, title: &str, app: &mut App) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(tr(title)).size(16.0).color(pal().text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(egui::Button::new("✕").frame(false)).clicked() {
                app.side = None;
            }
        });
    });
    ui.add_space(6.0);
}

pub fn side_pane(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    let Some(side) = app.side.clone() else { return };
    egui::ScrollArea::vertical().id_salt("side-pane").show(ui, |ui| match side {
        Side::Editor => editor_pane(app, ui, cmds),
        Side::Thesaurus => thesaurus_pane(app, ui, cmds),
        Side::Accessibility => accessibility_pane(app, ui, cmds),
        Side::Reviewing => reviewing_pane(app, ui, cmds),
        Side::Selection => super::objects_ui::selection_pane(app, ui, cmds),
    });
}

fn editor_pane(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    pane_title(ui, "Editor", app);
    // The text changed under the issue shown: look again from there.
    if let Some(i) = app.editor_issue.clone() {
        let now: String = edit::blocks_ref(&app.doc, &i.story).and_then(|b| edit::para_in(b, &i.path)).map(|p| p.plain_text().chars().skip(i.start).take(i.end - i.start).collect()).unwrap_or_default();
        if now != i.word {
            let from = Pos { story: i.story.clone(), path: i.path.clone(), off: i.start };
            let grammar = app.settings.check_grammar;
            app.editor_issue = proofing::next_issue(&mut app.speller, &app.doc, &from, grammar);
        }
    }
    let Some(issue) = app.editor_issue.clone() else {
        ui.label(egui::RichText::new(tr("Spelling and grammar check complete. You're good to go!")).color(pal().text_dim));
        ui.add_space(8.0);
        if ui.button(tr("Check Again")).clicked() {
            cmds.push(Cmd::Spelling);
        }
        return;
    };
    let kind = match &issue.grammar {
        Some(g) => format!("{} · {}", tr("Grammar"), tr(g)),
        None => format!("{} · {}", tr("Spelling"), language_name(&issue.lang)),
    };
    ui.label(egui::RichText::new(kind).small().color(pal().text_dim));
    let sentence = edit::blocks_ref(&app.doc, &issue.story).and_then(|b| edit::para_in(b, &issue.path)).map(|p| p.plain_text()).unwrap_or_default();
    let chars: Vec<char> = sentence.chars().collect();
    let (s, e) = (issue.start.min(chars.len()), issue.end.min(chars.len()));
    let ctx_before: String = chars[s.saturating_sub(40)..s].iter().collect();
    let word: String = chars[s..e].iter().collect();
    let ctx_after: String = chars[e..(e + 40).min(chars.len())].iter().collect();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.label(egui::RichText::new(ctx_before).color(pal().text_dim));
        ui.label(egui::RichText::new(if word.trim().is_empty() { "␣␣".to_string() } else { word.clone() }).strong().color(Color32::from_rgb(0xD0, 0x30, 0x30)));
        ui.label(egui::RichText::new(ctx_after).color(pal().text_dim));
    });
    ui.add_space(8.0);
    if issue.suggestions.is_empty() {
        ui.label(egui::RichText::new(tr("(no suggestions)")).color(pal().text_dim));
    }
    for sug in issue.suggestions.iter().take(8) {
        let shown = if sug.is_empty() { tr("Delete repeated word").to_string() } else { sug.clone() };
        if ui.add(egui::Button::new(egui::RichText::new(shown).strong()).min_size(vec2(ui.available_width(), 26.0))).clicked() {
            cmds.push(Cmd::SpellChange(sug.clone(), false));
        }
    }
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        if issue.grammar.is_none()
            && let Some(first) = issue.suggestions.first()
                && ui.button(tr("Change All")).clicked() {
                    cmds.push(Cmd::SpellChange(first.clone(), true));
                }
        if ui.button(tr("Ignore Once")).clicked() {
            cmds.push(Cmd::SpellIgnore(false));
        }
        if ui.button(tr("Ignore All")).clicked() {
            cmds.push(Cmd::SpellIgnore(true));
        }
        if issue.grammar.is_none() && ui.button(tr("Add to Dictionary")).clicked() {
            cmds.push(Cmd::SpellAdd(issue.word.clone()));
        }
    });
}

fn thesaurus_pane(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    pane_title(ui, "Thesaurus", app);
    let mut q = app.thes_word.clone();
    let mut search = false;
    ui.horizontal(|ui| {
        let r = ui.add(egui::TextEdit::singleline(&mut q).desired_width(ui.available_width() - 40.0));
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            search = true;
        }
        if ui.button("🔍").clicked() {
            search = true;
        }
    });
    if q != app.thes_word || search {
        app.thes_word = q.clone();
    }
    let lang = app.caret_lang();
    if app.thesaurus.as_ref().is_none_or(|(l, _)| *l != lang) {
        app.thesaurus = Some((lang.clone(), proofing::Thesaurus::for_language(&lang)));
    }
    let Some((_, Some(th))) = &app.thesaurus else {
        ui.label(egui::RichText::new(tf("No thesaurus is installed for {}.", &[&language_name(&lang)])).color(pal().text_dim));
        return;
    };
    let meanings = th.lookup(app.thes_word.trim());
    if meanings.is_empty() && !app.thes_word.trim().is_empty() {
        ui.label(egui::RichText::new(tr("No results found.")).color(pal().text_dim));
    }
    for (pos, syns) in meanings {
        ui.add_space(6.0);
        ui.label(egui::RichText::new(format!("{} ({})", syns.first().cloned().unwrap_or_default(), tr(&pos))).strong());
        for s in syns.iter().skip(1).take(12) {
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(s).frame(false)).on_hover_text(tr("Insert")).clicked() {
                    cmds.push(Cmd::ReplaceWord(s.clone()));
                }
                if ui.small_button("↻").on_hover_text(tr("Look Up")).clicked() {
                    app.thes_word = s.clone();
                }
            });
        }
    }
}

fn accessibility_pane(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    pane_title(ui, "Accessibility", app);
    if app.a11y_version != app.layout_version {
        app.a11y = proofing::check_accessibility(&app.doc);
        app.a11y_version = app.layout_version;
    }
    if app.a11y.is_empty() {
        ui.label(egui::RichText::new(tr("No accessibility issues found. People with disabilities should not have difficulty reading this document.")).color(pal().text_dim));
        return;
    }
    let issues = app.a11y.clone();
    for (k, sev) in [(Severity::Error, "Errors"), (Severity::Warning, "Warnings"), (Severity::Tip, "Tips")] {
        let list: Vec<_> = issues.iter().filter(|i| i.severity == k).collect();
        if list.is_empty() {
            continue;
        }
        ui.add_space(6.0);
        ui.label(egui::RichText::new(format!("{} ({})", tr(sev), list.len())).strong());
        for (n, i) in list.into_iter().enumerate() {
            ui.horizontal(|ui| {
                let label = format!("{} — {}", tr(&i.title), i.detail);
                if ui.add(egui::Button::new(label).frame(false).wrap()).clicked()
                    && let Some(p) = &i.pos {
                        cmds.push(Cmd::GoTo(p.clone()));
                    }
            });
            if let Some((path, off)) = &i.drawing {
                let id = egui::Id::NULL.with(("alt", path.clone(), *off, n));
                let mut text = ui.data_mut(|d| d.get_temp::<String>(id).unwrap_or_default());
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut text).hint_text(tr("Describe this picture")).desired_width(ui.available_width() - 60.0));
                    if ui.add_enabled(!text.trim().is_empty(), egui::Button::new(tr("Set"))).clicked() {
                        cmds.push(Cmd::SetAltText(path.clone(), *off, text.trim().to_string()));
                    }
                });
                ui.data_mut(|d| d.insert_temp(id, text));
            }
        }
    }
}

fn reviewing_pane(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    pane_title(ui, "Revisions", app);
    let revs = review::revisions(&app.doc, None);
    let comments = app.doc.comments.items.clone();
    ui.label(egui::RichText::new(tf("{} revisions, {} comments", &[&revs.len(), &comments.len()])).small().color(pal().text_dim));
    for r in &revs {
        ui.add_space(4.0);
        let c = rusty_document_writer::layout::author_color(&r.author);
        let kind = match r.kind {
            RevKind::Insert => "Inserted",
            RevKind::Delete => "Deleted",
            RevKind::Format => "Formatted",
            RevKind::ParagraphInsert => "Inserted paragraph",
            RevKind::ParagraphDelete => "Deleted paragraph",
            RevKind::ParagraphFormat => "Paragraph formatted",
        };
        egui::Frame::new().fill(pal().field).inner_margin(6.0).corner_radius(3.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(&r.author).strong().color(Color32::from_rgb(c.0, c.1, c.2)));
                ui.label(egui::RichText::new(tr(kind)).small().color(pal().text_dim));
            });
            let text: String = r.text.chars().take(120).collect();
            if !text.is_empty() && ui.add(egui::Button::new(text).frame(false).wrap()).clicked() {
                cmds.push(Cmd::GoTo(Pos { story: r.story.clone(), path: r.path.clone(), off: r.off }));
            }
            ui.horizontal(|ui| {
                if ui.small_button(tr("Accept")).clicked() {
                    cmds.push(Cmd::ResolveOne(r.clone(), true));
                }
                if ui.small_button(tr("Reject")).clicked() {
                    cmds.push(Cmd::ResolveOne(r.clone(), false));
                }
            });
        });
    }
    for c in &comments {
        ui.add_space(4.0);
        egui::Frame::new().fill(pal().field).inner_margin(6.0).corner_radius(3.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new(format!("💬 {}", c.author)).strong());
            if ui.add(egui::Button::new(c.text()).frame(false).wrap()).clicked() {
                cmds.push(Cmd::GoToComment(c.id.clone()));
            }
        });
    }
}

// ---------------------------------------------------------------------------
// Comment balloons beside the pages

pub const BALLOON_W: f32 = 250.0;

/// Draw the comments of the visible pages to the right of them. `page_rect(i)` gives a
/// page's screen rectangle; `y_of(pos)` the screen y of a text position.
pub fn balloons(app: &mut App, ui: &mut Ui, pages: &[Rect], y_of: &dyn Fn(&App, &Pos) -> super::ScreenPos, cmds: &mut Vec<Cmd>) {
    if !app.show_comments || app.doc.comments.items.is_empty() {
        return;
    }
    if app.anchor_cache.0 != app.layout_version {
        app.anchor_cache = (app.layout_version, review::comment_anchors(&app.doc));
    }
    let anchors = app.anchor_cache.1.clone();
    let mut bottoms: Vec<f32> = vec![f32::MIN; pages.len()];
    let painter = ui.painter().clone();
    let clip = ui.clip_rect();
    for (id, start, reference) in anchors {
        let Some(c) = app.doc.comments.items.iter().find(|c| c.id == id).cloned() else { continue };
        let Some((pi, y, ax)) = y_of(app, &start).or_else(|| y_of(app, &reference)) else { continue };
        let Some(pr) = pages.get(pi) else { continue };
        let top = y.max(bottoms[pi] + 6.0);
        let editing = app.comment_edit.as_ref().is_some_and(|e| e.0 == id);
        let text = c.text();
        let lines = if editing { 4.0 } else { (text.chars().count() as f32 / 34.0).ceil().max(1.0) + text.matches('\n').count() as f32 };
        let h = 34.0 + lines * 16.0 + if editing { 30.0 } else { 0.0 };
        // Beside the page, but always inside the view (over the page edge when zoomed in).
        let x = (pr.right() + 14.0).min(clip.right() - BALLOON_W - 8.0).max(clip.left() + 8.0);
        let r = Rect::from_min_size(pos2(x, top), vec2(BALLOON_W, h));
        bottoms[pi] = r.bottom();
        if !r.intersects(clip) && !editing {
            continue;
        }
        let col = rusty_document_writer::layout::author_color(&c.author);
        let col = Color32::from_rgb(col.0, col.1, col.2);
        // Connector from the anchor to the balloon.
        let mut lx = ax;
        while lx < r.left() {
            painter.hline(lx..=(lx + 3.0).min(r.left()), y + 2.0, Stroke::new(1.0, col));
            lx += 6.0;
        }
        painter.line_segment([pos2(pr.right(), y + 2.0), pos2(r.left(), r.top() + 10.0)], Stroke::new(1.0, col));
        painter.rect_filled(r, 4.0, if app.dark_page { Color32::from_gray(0x2A) } else { Color32::from_rgb(0xFF, 0xFB, 0xF2) });
        painter.rect_stroke(r, 4.0, Stroke::new(1.0, col), egui::StrokeKind::Inside);
        let ink = if app.dark_page { Color32::from_gray(0xE0) } else { Color32::from_gray(0x20) };
        painter.text(r.left_top() + vec2(8.0, 6.0), Align2::LEFT_TOP, &c.author, ui_font(12.0), col);
        let date = c.date.split('T').next().unwrap_or("").to_string();
        painter.text(r.right_top() + vec2(-26.0, 7.0), Align2::RIGHT_TOP, date, ui_font(10.5), Color32::from_gray(0x90));
        // Delete button.
        let del = Rect::from_min_size(r.right_top() + vec2(-22.0, 4.0), vec2(18.0, 18.0));
        let dr = ui.interact(del, egui::Id::NULL.with(("cmt-del", &id)), egui::Sense::click());
        painter.text(del.center(), Align2::CENTER_CENTER, "✕", ui_font(11.0), if dr.hovered() { col } else { Color32::from_gray(0x90) });
        if dr.clicked() {
            cmds.push(Cmd::DeleteComment(Some(id.clone())));
            continue;
        }
        let body = Rect::from_min_max(r.left_top() + vec2(8.0, 26.0), r.right_bottom() - vec2(8.0, 6.0));
        if editing {
            let mut ui2 = ui.new_child(egui::UiBuilder::new().max_rect(body));
            let mut done = false;
            if let Some((_, t)) = app.comment_edit.as_mut() {
                let te = ui2.add(egui::TextEdit::multiline(t).desired_rows(3).desired_width(body.width()));
                if app.comment_focus {
                    te.request_focus();
                    app.comment_focus = false;
                }
                ui2.horizontal(|ui| {
                    if ui.button(tr("Post")).clicked() {
                        done = true;
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        app.comment_cancel = true;
                    }
                });
            }
            if done
                && let Some((cid, t)) = app.comment_edit.take() {
                    cmds.push(Cmd::SetCommentText(cid, t));
                }
        } else {
            let galley = painter.layout(text, ui_font(12.5), ink, body.width());
            painter.galley(body.left_top(), galley, ink);
            let resp = ui.interact(r, egui::Id::NULL.with(("cmt", &id)), egui::Sense::click());
            if resp.clicked() {
                app.comment_edit = Some((id.clone(), c.text()));
                app.comment_focus = true;
            }
        }
    }
    if app.comment_cancel {
        app.comment_cancel = false;
        app.comment_edit = None;
    }
}

// ---------------------------------------------------------------------------
// Dialogs

pub fn dialog(app: &mut App, ctx: &egui::Context, cmds: &mut Vec<Cmd>) {
    let Some(mut dlg) = app.review_dlg.take() else { return };
    let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let available = proofing::available_languages();
    match &mut dlg {
        Dlg::Language { lang, no_proof } => {
            egui::Modal::new(egui::Id::NULL.with("lang")).show(ctx, |ui| {
                ui.set_width(380.0);
                ui.heading(tr("Language"));
                ui.label(tr("Mark selected text as:"));
                egui::Frame::new().stroke(Stroke::new(1.0, pal().sep)).show(ui, |ui| {
                    egui::ScrollArea::vertical().max_height(240.0).min_scrolled_height(240.0).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for (tag, name) in LANGUAGES {
                            let has = available.iter().any(|a| a.eq_ignore_ascii_case(&tag.replace('-', "_")));
                            let label = format!("{}{}", if has { "✓ " } else { "   " }, tr(name));
                            if ui.selectable_label(lang.eq_ignore_ascii_case(tag), label).clicked() {
                                *lang = tag.to_string();
                            }
                        }
                    });
                });
                ui.label(egui::RichText::new(tr("✓ = spelling dictionary installed")).small().color(pal().text_dim));
                ui.checkbox(no_proof, tr("Do not check spelling or grammar"));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(format!("  {}  ", tr("OK"))).clicked() {
                        cmds.push(Cmd::ApplyLanguage(lang.clone(), *no_proof));
                        close = true;
                    }
                    if ui.button(format!("  {}  ", tr("Cancel"))).clicked() {
                        close = true;
                    }
                });
            });
        }
        Dlg::Protect { mode, password, confirm } => {
            egui::Modal::new(egui::Id::NULL.with("protect")).show(ctx, |ui| {
                ui.set_width(400.0);
                ui.heading(tr("Restrict Editing"));
                ui.label(tr("Allow only this type of editing in the document:"));
                for (m, label) in [("readOnly", "No changes (Read only)"), ("trackedChanges", "Tracked changes"), ("comments", "Comments"), ("forms", "Filling in forms")] {
                    ui.radio_value(mode, m.to_string(), tr(label));
                }
                ui.add_space(6.0);
                egui::Grid::new("pw").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    ui.label(tr("Password (optional):"));
                    ui.add(egui::TextEdit::singleline(password).password(true).desired_width(180.0));
                    ui.end_row();
                    ui.label(tr("Reenter password:"));
                    ui.add(egui::TextEdit::singleline(confirm).password(true).desired_width(180.0));
                    ui.end_row();
                });
                let mismatch = password != confirm;
                if mismatch && !confirm.is_empty() {
                    ui.label(egui::RichText::new(tr("The passwords don't match.")).color(Color32::from_rgb(0xD0, 0x40, 0x40)));
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add_enabled(!mismatch, egui::Button::new(tr("Yes, Start Enforcing Protection"))).clicked() {
                        cmds.push(Cmd::ApplyProtection(Some((mode.clone(), password.clone()))));
                        close = true;
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        close = true;
                    }
                });
            });
        }
        Dlg::Unprotect { password, wrong } => {
            egui::Modal::new(egui::Id::NULL.with("unprotect")).show(ctx, |ui| {
                ui.set_width(340.0);
                ui.heading(tr("Unprotect Document"));
                ui.label(tr("Password:"));
                let r = ui.add(egui::TextEdit::singleline(password).password(true).desired_width(f32::INFINITY));
                r.request_focus();
                if *wrong {
                    ui.label(egui::RichText::new(tr("The password is incorrect.")).color(Color32::from_rgb(0xD0, 0x40, 0x40)));
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(format!("  {}  ", tr("OK"))).clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        if app.doc.protection_password_ok(password) {
                            cmds.push(Cmd::ApplyProtection(None));
                            close = true;
                        } else {
                            *wrong = true;
                        }
                    }
                    if ui.button(format!("  {}  ", tr("Cancel"))).clicked() {
                        close = true;
                    }
                });
            });
        }
        Dlg::Compare { original, revised, author } => {
            egui::Modal::new(egui::Id::NULL.with("compare")).show(ctx, |ui| {
                ui.set_width(460.0);
                ui.heading(tr("Compare Documents"));
                for (label, slot) in [("Original document", &mut *original), ("Revised document", &mut *revised)] {
                    ui.label(tr(label));
                    ui.horizontal(|ui| {
                        let name = slot.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| tr("(none)").to_string());
                        ui.add(egui::Label::new(name).truncate());
                        if ui.button(tr("Browse…")).clicked()
                            && let Some(p) = rfd::FileDialog::new().add_filter("Word", &["docx", "docm", "dotx", "dotm"]).pick_file() {
                                *slot = Some(p);
                            }
                    });
                }
                ui.horizontal(|ui| {
                    ui.label(tr("Label changes with"));
                    ui.add(egui::TextEdit::singleline(author).desired_width(180.0));
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let ready = original.is_some() && revised.is_some();
                    if ui.add_enabled(ready, egui::Button::new(format!("  {}  ", tr("OK")))).clicked() {
                        cmds.push(Cmd::ApplyCompare(original.clone().unwrap(), revised.clone().unwrap(), author.clone()));
                        close = true;
                    }
                    if ui.button(format!("  {}  ", tr("Cancel"))).clicked() {
                        close = true;
                    }
                });
            });
        }
    }
    if !close {
        app.review_dlg = Some(dlg);
    }
}

// ---------------------------------------------------------------------------
// Read aloud

/// Start reading `text` aloud with the system's speech engine (or stop if already reading).
pub fn toggle_read_aloud(app: &mut App, text: String, lang: &str) {
    if let Some(mut child) = app.tts.take() {
        let _ = child.kill();
        let _ = child.wait();
        return;
    }
    if text.trim().is_empty() {
        return;
    }
    use std::io::Write;
    use std::process::{Command, Stdio};
    let voice = lang.to_ascii_lowercase();
    let spawn = || -> std::io::Result<std::process::Child> {
        #[cfg(target_os = "macos")]
        {
            return Command::new("say").stdin(Stdio::piped()).spawn();
        }
        #[cfg(target_os = "windows")]
        {
            return Command::new("powershell")
                .args(["-NoProfile", "-Command", "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.Speak([Console]::In.ReadToEnd())"])
                .stdin(Stdio::piped())
                .spawn();
        }
        #[allow(unreachable_code)]
        Command::new("espeak-ng").args(["-v", &voice, "--stdin"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().or_else(|_| Command::new("espeak").args(["-v", &voice, "--stdin"]).stdin(Stdio::piped()).spawn())
    };
    match spawn() {
        Ok(mut child) => {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            app.tts = Some(child);
        }
        Err(_) => {
            app.dialog = super::Dialog::Message(tr("Read Aloud").into(), tr("No speech engine was found. Install espeak-ng to have documents read aloud.").into());
        }
    }
}

/// Is the speech process still running?
pub fn reading(app: &mut App) -> bool {
    if let Some(c) = app.tts.as_mut()
        && matches!(c.try_wait(), Ok(Some(_))) {
            app.tts = None;
        }
    app.tts.is_some()
}
