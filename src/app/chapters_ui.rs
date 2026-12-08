//! Design ▸ Chapters: the Chapter Theme gallery and the Insert Chapter dialog (see `chapters.rs`).

use super::theme::pal;
use super::{tr, App, Cmd};
use egui::{vec2, Color32, Sense, Ui};
use rusty_document_writer::chapters::{self, ChapterOptions, ThemeOptions};

/// The Insert Chapter dialog.
pub struct ChapterDlg {
    title: String,
    label: String,
    pack: &'static str,
    odd_page: bool,
    emblem: bool,
    drop_cap: bool,
    full_page: bool,
    /// The chapter's own emblem (a pack id), or the theme's.
    emblem_pack: Option<&'static str>,
    focus: bool,
}

/// The pack names, for translation.
fn pack_name(p: &chapters::Pack) -> &'static str {
    match p.id {
        "explorer" => tr("Explorer's Journal"),
        "clockwork" => tr("Clockwork"),
        "seafarer" => tr("Seafarer"),
        "keys" => tr("Keys & Doors"),
        _ => p.name,
    }
}

/// Emblem thumbnails, made on first use.
fn tiles(app: &mut App, ctx: &egui::Context) -> Vec<egui::TextureHandle> {
    if app.chapter_tiles.is_none() {
        let mut v = Vec::new();
        for p in chapters::PACKS {
            if let Ok(img) = image::load_from_memory(p.emblem) {
                let rgba = image::imageops::thumbnail(&img.to_rgba8(), 96, 96);
                let ci = egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], &rgba);
                v.push(ctx.load_texture(format!("chapter-{}", p.id), ci, egui::TextureOptions::LINEAR));
            }
        }
        app.chapter_tiles = Some(v);
    }
    app.chapter_tiles.clone().unwrap_or_default()
}

/// One gallery row: the emblem on its paper colour and the pack's name.
fn pack_row(ui: &mut Ui, p: &chapters::Pack, tex: Option<&egui::TextureHandle>, current: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(300.0, 56.0), Sense::click());
    let painter = ui.painter();
    if r.hovered() || current {
        painter.rect_filled(rect, 3.0, if current { pal().checked } else { pal().hover });
    }
    let hex = |h: &str| u32::from_str_radix(h, 16).unwrap_or(0xFFFFFF);
    let (paper, ink) = (hex(p.paper), hex(p.ink));
    let tile = egui::Rect::from_min_size(rect.min + vec2(6.0, 4.0), vec2(48.0, 48.0));
    painter.rect_filled(tile, 3.0, Color32::from_rgb((paper >> 16) as u8, (paper >> 8) as u8, paper as u8));
    if let Some(t) = tex {
        painter.image(t.id(), tile.shrink(4.0), egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
    }
    painter.text(
        egui::pos2(tile.right() + 12.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        pack_name(p),
        super::theme::ui_font(14.0),
        if current { pal().text } else { Color32::from_rgb((ink >> 16) as u8, (ink >> 8) as u8, ink as u8).lerp_to_gamma(pal().text, if pal().dark { 0.8 } else { 0.0 }) },
    );
    r.clicked()
}

/// Design ▸ Chapter Theme.
pub fn theme_menu(app: &mut App, r: &egui::Response, cmds: &mut Vec<Cmd>) {
    let open = egui::Popup::is_id_open(&r.ctx, egui::Popup::default_response_id(r)) || r.clicked();
    let tex = if open { tiles(app, &r.ctx) } else { Vec::new() };
    let current = app.doc.chapter_theme().map(|p| p.id);
    egui::Popup::from_toggle_button_response(r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.label(egui::RichText::new(tr("Chapter Themes")).small().strong().color(pal().text_dim));
        for (i, p) in chapters::PACKS.iter().enumerate() {
            if pack_row(ui, p, tex.get(i), current == Some(p.id)) {
                cmds.push(Cmd::ApplyChapterTheme(p.id));
                ui.close();
            }
        }
        ui.separator();
        let o = &mut app.chapter_opts;
        ui.checkbox(&mut o.running_heads, tr("Running heads (chapter title and emblem)"));
        ui.checkbox(&mut o.page_numbers, tr("Decorated page numbers"));
        ui.checkbox(&mut o.typography, tr("Book typography (justified, first-line indents)"));
        ui.checkbox(&mut o.paper, tr("Tinted paper"));
        ui.checkbox(&mut o.texture, tr("Paper texture on every page"));
    });
}

/// The word before the chapter number: Greek for Greek documents (or a Greek interface).
fn default_label(app: &App) -> String {
    let lang = app.doc.styles.default_rpr.as_ref().and_then(|r| r.child("w:lang")).and_then(|l| l.attr("w:val")).unwrap_or("");
    if lang.starts_with("el") || super::i18n::current() == super::i18n::Lang::El { "Κεφάλαιο".into() } else { "Chapter".into() }
}

impl App {
    pub(super) fn open_insert_chapter(&mut self) {
        let pack = self.doc.chapter_theme().map(|p| p.id).unwrap_or("explorer");
        self.chapter_dlg = Some(ChapterDlg { title: String::new(), label: default_label(self), pack, odd_page: false, emblem: true, drop_cap: true, full_page: false, emblem_pack: None, focus: true });
    }

    pub(super) fn apply_chapter_theme(&mut self, id: &str) {
        let Some(pk) = chapters::pack(id) else { return };
        let opts: ThemeOptions = self.chapter_opts.clone();
        self.checkpoint("design");
        self.doc.apply_chapter_theme(pk, &opts);
        self.invalidate();
        self.update_toolbar();
    }

    pub(super) fn insert_chapter(&mut self, id: &str, opts: &ChapterOptions) {
        let Some(pk) = chapters::pack(id) else { return };
        self.checkpoint("design");
        // A new theme follows the gallery's options; the chapter itself is placed at the caret.
        if self.doc.chapter_theme().is_none() {
            self.doc.apply_chapter_theme(pk, &self.chapter_opts.clone());
        }
        let fonts = self.fonts.clone();
        let at = self.caret.clone();
        let p = self.doc.insert_chapter(&at, pk, opts, &fonts);
        // The contents list follows the chapters.
        if self.doc.has_chapter_contents() {
            self.doc.update_chapter_contents(&fonts);
        }
        self.invalidate();
        self.caret = rusty_document_writer::edit::clamp(&self.doc, &p);
        self.anchor = self.caret.clone();
        self.scroll_to_caret = true;
        self.update_toolbar();
    }
}

impl App {
    /// Design ▸ Contents: the themed contents at the caret (or brought up to date).
    pub(super) fn chapter_contents(&mut self) {
        let pk = self.doc.chapter_theme().unwrap_or(&chapters::PACKS[0]);
        self.checkpoint("design");
        let lang = self.doc.styles.default_rpr.as_ref().and_then(|r| r.child("w:lang")).and_then(|l| l.attr("w:val")).unwrap_or("").to_string();
        let greek = lang.starts_with("el") || super::i18n::current() == super::i18n::Lang::El || self.doc.chapter_titles().iter().any(|t| t.chars().any(|c| ('\u{370}'..='\u{3FF}').contains(&c)));
        let heading = if greek { "Περιεχόμενα" } else { "Contents" };
        let fonts = self.fonts.clone();
        let at = self.caret.clone();
        let p = self.doc.insert_chapter_contents(&at, pk, heading, &fonts);
        self.invalidate();
        self.caret = rusty_document_writer::edit::clamp(&self.doc, &p);
        self.anchor = self.caret.clone();
        self.scroll_to_caret = true;
    }

    /// Design ▸ Tape Picture: the selected picture becomes a taped-in snapshot.
    pub(super) fn tape_picture(&mut self) {
        let Some((path, off)) = self.sel_obj.clone() else {
            self.dialog = super::Dialog::Message(tr("Tape Picture").into(), tr("Select a picture first: click it once, then choose Tape Picture.").into());
            return;
        };
        self.checkpoint("design");
        match self.doc.tape_picture(&path, off) {
            Ok(()) => self.invalidate(),
            Err(e) => {
                let msg = match e {
                    chapters::TapeError::AlreadyTaped => tr("This picture is already taped onto the page."),
                    chapters::TapeError::NotAPicture => tr("Only pictures can be taped onto the page."),
                };
                self.dialog = super::Dialog::Message(tr("Tape Picture").into(), msg.into());
            }
        }
    }
}

/// The Insert Chapter dialog.
pub fn dialog(app: &mut App, ctx: &egui::Context, cmds: &mut Vec<Cmd>) {
    if app.chapter_dlg.is_none() {
        return;
    }
    let tex = tiles(app, ctx);
    // Preview number: as if the chapter went at the end (the real one follows from where it goes).
    let n = app.doc.chapter_titles().len() + 1;
    let Some(d) = app.chapter_dlg.as_mut() else { return };
    let (mut ok, mut cancel) = (false, false);
    egui::Modal::new(egui::Id::NULL.with("insert-chapter")).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.heading(tr("Insert Chapter"));
        ui.add_space(8.0);
        egui::Grid::new("chapter-grid").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
            ui.label(tr("Title:"));
            let r = ui.add(egui::TextEdit::singleline(&mut d.title).desired_width(280.0));
            if d.focus {
                r.request_focus();
                d.focus = false;
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                ok = true;
            }
            ui.end_row();
            ui.label(tr("Label:"));
            ui.add(egui::TextEdit::singleline(&mut d.label).desired_width(140.0));
            ui.end_row();
            ui.label(tr("Theme:"));
            let i = chapters::PACKS.iter().position(|p| p.id == d.pack).unwrap_or(0);
            egui::ComboBox::from_id_salt("chapter-pack").selected_text(pack_name(&chapters::PACKS[i])).width(200.0).show_ui(ui, |ui| {
                for p in chapters::PACKS {
                    ui.selectable_value(&mut d.pack, p.id, pack_name(p));
                }
            });
            ui.end_row();
            ui.label(tr("Opener:"));
            ui.vertical(|ui| {
                ui.radio_value(&mut d.full_page, false, tr("At the top of the first page"));
                ui.radio_value(&mut d.full_page, true, tr("A full page: a found document"));
            });
            ui.end_row();
            ui.label(tr("Start on:"));
            ui.horizontal(|ui| {
                ui.radio_value(&mut d.odd_page, false, tr("Next page"));
                ui.radio_value(&mut d.odd_page, true, tr("Odd page"));
            });
            ui.end_row();
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.checkbox(&mut d.emblem, tr("Emblem above the title"));
            ui.add_enabled_ui(d.emblem, |ui| {
                let shown = match d.emblem_pack.and_then(chapters::pack) {
                    Some(p) => pack_name(p),
                    None => tr("The theme's"),
                };
                egui::ComboBox::from_id_salt("chapter-emblem").selected_text(shown).width(170.0).show_ui(ui, |ui| {
                    ui.selectable_value(&mut d.emblem_pack, None, tr("The theme's"));
                    for p in chapters::PACKS {
                        ui.selectable_value(&mut d.emblem_pack, Some(p.id), pack_name(p));
                    }
                });
            });
        });
        ui.checkbox(&mut d.drop_cap, tr("Drop cap on the first paragraph"));
        // A small preview: the emblem, label and title as they will be set.
        ui.add_space(8.0);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 150.0), Sense::hover());
        let pk = chapters::pack(d.pack).unwrap_or(&chapters::PACKS[0]);
        let hex = |h: &str| {
            let v = u32::from_str_radix(h, 16).unwrap_or(0);
            Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
        };
        let emblem_id = d.emblem_pack.unwrap_or(pk.id);
        let p = ui.painter();
        p.rect_filled(rect, 3.0, hex(pk.paper));
        if d.full_page {
            // The taped label of a found document.
            let label = egui::Rect::from_center_size(egui::pos2(rect.center().x, rect.top() + 40.0), vec2(230.0, 46.0));
            p.rect_filled(label, 0.0, Color32::from_rgb(0xFF, 0xFD, 0xF6));
            p.rect_stroke(label, 0.0, egui::Stroke::new(1.0, Color32::from_rgb(0xB9, 0xA9, 0x8A)), egui::StrokeKind::Inside);
            for (x, a) in [(label.left(), -0.22f32), (label.right(), 0.19)] {
                let t = egui::Rect::from_center_size(egui::pos2(x, label.top()), vec2(40.0, 11.0));
                let pts: Vec<egui::Pos2> = [t.left_top(), t.right_top(), t.right_bottom(), t.left_bottom()]
                    .iter()
                    .map(|q| {
                        let v = *q - t.center();
                        t.center() + vec2(v.x * a.cos() - v.y * a.sin(), v.x * a.sin() + v.y * a.cos())
                    })
                    .collect();
                p.add(egui::Shape::convex_polygon(pts, Color32::from_rgba_unmultiplied(0xDC, 0xD0, 0xAE, 0xC0), egui::Stroke::NONE));
            }
            p.text(egui::pos2(label.center().x, label.top() + 13.0), egui::Align2::CENTER_CENTER, format!("{} ({n})", d.label.trim()), egui::FontId::monospace(11.0), hex(pk.ink));
            let title = if d.title.trim().is_empty() { tr("Chapter title").to_string() } else { d.title.trim().to_string() };
            p.text(egui::pos2(label.center().x, label.top() + 32.0), egui::Align2::CENTER_CENTER, title.to_uppercase(), egui::FontId::monospace(12.0), hex(pk.ink));
            if d.emblem && let Some(t) = tex.get(chapters::PACKS.iter().position(|x| x.id == emblem_id).unwrap_or(0)) {
                let r = egui::Rect::from_center_size(egui::pos2(rect.center().x, rect.top() + 110.0), vec2(64.0, 64.0));
                p.image(t.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
            }
        }
        if !d.full_page {
            // The in-page opener: emblem, label and title.
            let mut y = rect.top() + 12.0;
            if d.emblem && let Some(t) = tex.get(chapters::PACKS.iter().position(|x| x.id == emblem_id).unwrap_or(0)) {
                let r = egui::Rect::from_center_size(egui::pos2(rect.center().x, y + 28.0), vec2(56.0, 56.0));
                p.image(t.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                y += 64.0;
            } else {
                y += 30.0;
            }
            p.text(egui::pos2(rect.center().x, y + 8.0), egui::Align2::CENTER_CENTER, format!("{} {n}", d.label.trim()), egui::FontId::monospace(11.0), hex(pk.ink));
            let title = if d.title.trim().is_empty() { tr("Chapter title").to_string() } else { d.title.trim().to_string() };
            p.text(egui::pos2(rect.center().x, y + 32.0), egui::Align2::CENTER_CENTER, title.to_uppercase(), egui::FontId::proportional(17.0), hex(pk.ink));
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui.button(format!("  {}  ", tr("Insert"))).clicked() {
                ok = true;
            }
            if ui.button(format!("  {}  ", tr("Cancel"))).clicked() {
                cancel = true;
            }
        });
    });
    if ui_escape(ctx) {
        cancel = true;
    }
    if ok {
        let opts = ChapterOptions { title: d.title.clone(), label: d.label.clone(), odd_page: d.odd_page, emblem: d.emblem, drop_cap: d.drop_cap, full_page: d.full_page, emblem_pack: d.emblem_pack };
        cmds.push(Cmd::InsertChapter(d.pack, opts));
    }
    if ok || cancel {
        app.chapter_dlg = None;
    }
}

fn ui_escape(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.key_pressed(egui::Key::Escape))
}
