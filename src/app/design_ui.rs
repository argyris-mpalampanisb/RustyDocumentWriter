//! Page & Design features in the ribbon: theme, colour, font, effect and spacing
//! galleries, watermarks, page borders, cover pages, drop caps, line numbers and
//! hyphenation, with their dialogs.

use super::theme::*;
use super::{tf, tr, App, Cmd};
use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke, StrokeKind, Ui};
use rusty_document_writer::design::{self, ApplyTo, PageBorder, Watermark};
use rusty_document_writer::document::Document;
use rusty_document_writer::opc;
use std::path::PathBuf;

/// An open Page & Design dialog.
pub enum Dlg {
    PageBorders(BorderDlg),
    Watermark(WatermarkDlg),
    DropCap(DropCapDlg),
    SetDefault,
}

pub struct BorderDlg {
    /// 0 = none, 1 = box, 2 = shadow.
    setting: u8,
    b: PageBorder,
    apply: ApplyTo,
}

pub struct WatermarkDlg {
    /// 0 = none, 1 = picture, 2 = text.
    kind: u8,
    text: String,
    font: String,
    size: Option<f32>,
    color: String,
    semi: bool,
    diagonal: bool,
    picture: Option<(PathBuf, Vec<u8>, String)>,
    scale: Option<f32>,
    washout: bool,
}

pub struct DropCapDlg {
    /// 0 = none, 1 = dropped, 2 = in margin.
    kind: u8,
    lines: u32,
    dist: f32,
}

fn rgb(hex: &str) -> Color32 {
    let v = u32::from_str_radix(hex, 16).unwrap_or(0x808080);
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

fn check_item(ui: &mut Ui, text: &str, checked: bool) -> bool {
    let label = if checked { format!("✓  {}", tr(text)) } else { format!("     {}", tr(text)) };
    // Rows as wide as the menu (not the whole available width, which grows the popup).
    ui.add(egui::Button::new(label).frame(false).min_size(vec2(ui.min_rect().width().max(150.0), 24.0))).clicked()
}

fn heading(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(tr(text)).small().strong().color(pal().text_dim));
}

/// A gallery row: colour swatches followed by a name.
fn swatch_row(ui: &mut Ui, colors: &[Color32], name: &str, current: bool) -> bool {
    let w = ui.available_width().max(260.0);
    let (rect, r) = ui.allocate_exact_size(vec2(w, 26.0), Sense::click());
    let p = ui.painter();
    if r.hovered() || current {
        p.rect_filled(rect, 3.0, if current { pal().checked } else { pal().hover });
    }
    let mut x = rect.left() + 6.0;
    for c in colors {
        let sq = Rect::from_min_size(pos2(x, rect.center().y - 7.0), vec2(14.0, 14.0));
        p.rect_filled(sq, 1.0, *c);
        p.rect_stroke(sq, 1.0, Stroke::new(0.5, Color32::from_gray(0x90)), StrokeKind::Inside);
        x += 16.0;
    }
    p.text(pos2(x + 8.0, rect.center().y), Align2::LEFT_CENTER, tr(name), ui_font(12.5), pal().text);
    r.clicked()
}

// ---------------------------------------------------------------------------
// Design tab galleries

pub fn themes_menu(app: &App, r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(300.0);
        heading(ui, "Built-In");
        let current = app.doc.aux_root(opc::REL_THEME).attr("name").unwrap_or("").to_string();
        for (i, (name, c, _, _)) in design::THEMES.iter().enumerate() {
            let cols: Vec<Color32> = design::COLOR_SCHEMES[*c].colors[4..10].iter().map(|h| rgb(h)).collect();
            if swatch_row(ui, &cols, name, current == *name) {
                cmds.push(Cmd::Theme(i));
                ui.close();
            }
        }
    });
}

pub fn colors_menu(app: &App, r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(330.0);
        heading(ui, "Colors");
        let (current, _, _) = app.doc.theme_names();
        egui::ScrollArea::vertical().max_height(520.0).show(ui, |ui| {
            for (i, cs) in design::COLOR_SCHEMES.iter().enumerate() {
                // Text/background dark 2 and light 2, then the six accents (as in Word).
                let cols: Vec<Color32> = [2usize, 3, 4, 5, 6, 7, 8, 9].iter().map(|&k| rgb(cs.colors[k])).collect();
                if swatch_row(ui, &cols, cs.name, current == cs.name) {
                    cmds.push(Cmd::ThemeColors(i));
                    ui.close();
                }
            }
        });
    });
}

pub fn fonts_menu(app: &App, r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(280.0);
        heading(ui, "Fonts");
        let (_, current, _) = app.doc.theme_names();
        egui::ScrollArea::vertical().max_height(520.0).show(ui, |ui| {
            for (i, (name, major, minor)) in design::FONT_SCHEMES.iter().enumerate() {
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width().max(260.0), 50.0), Sense::click());
                let p = ui.painter();
                if resp.hovered() || current == *name {
                    p.rect_filled(rect, 3.0, if current == *name { pal().checked } else { pal().hover });
                }
                p.text(rect.left_top() + vec2(8.0, 4.0), Align2::LEFT_TOP, tr(name), ui_font(11.5), pal().text_dim);
                p.text(rect.left_top() + vec2(8.0, 20.0), Align2::LEFT_TOP, *major, ui_font(14.0), pal().text);
                p.text(rect.left_top() + vec2(8.0, 36.0), Align2::LEFT_TOP, *minor, ui_font(11.0), pal().text);
                if resp.clicked() {
                    cmds.push(Cmd::ThemeFonts(i));
                    ui.close();
                }
            }
        });
    });
}

pub fn spacing_menu(app: &App, r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(220.0);
        let cur = app.doc.paragraph_spacing();
        heading(ui, "Style Set");
        let d = design::DEFAULT_SPACING;
        if check_item(ui, "Default", cur == d) {
            cmds.push(Cmd::ParagraphSpacing(None));
        }
        heading(ui, "Built-In");
        for (i, (name, b, a, l)) in design::SPACING_PRESETS.iter().enumerate() {
            // "Open" is also the File command: give it its own context.
            let key = if *name == "Open" { "spacing\u{4}Open".to_string() } else { name.to_string() };
            if check_item(ui, &key, cur == (*b, *a, *l)) {
                cmds.push(Cmd::ParagraphSpacing(Some(i)));
            }
        }
    });
}

pub fn effects_menu(app: &App, r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(200.0);
        let (_, _, current) = app.doc.theme_names();
        for (i, (name, _)) in design::EFFECTS.iter().enumerate() {
            if check_item(ui, name, current == *name) {
                cmds.push(Cmd::ThemeEffects(i));
            }
        }
    });
}

// ---------------------------------------------------------------------------
// Watermarks

/// A small page with the watermark text drawn on it.
fn watermark_tile(ui: &mut Ui, text: &str, diagonal: bool, caption: &str) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(96.0, 120.0), Sense::click());
    let p = ui.painter();
    if r.hovered() {
        p.rect_filled(rect.expand(2.0), 3.0, pal().hover);
    }
    let page = Rect::from_min_size(rect.min + vec2(8.0, 4.0), vec2(80.0, 96.0));
    p.rect_filled(page, 0.0, Color32::WHITE);
    p.rect_stroke(page, 0.0, Stroke::new(1.0, Color32::from_gray(0xB0)), StrokeKind::Inside);
    // Shrink long texts to fit across the page (or its diagonal).
    let max_w = if diagonal { 100.0 } else { 70.0 };
    let natural = p.layout_no_wrap(text.to_string(), ui_font(12.0), Color32::from_gray(0xB8)).size().x;
    let size = (12.0 * max_w / natural.max(1.0)).min(13.0);
    let galley = p.layout_no_wrap(text.to_string(), ui_font(size), Color32::from_gray(0xB8));
    let g = galley.size();
    let angle = if diagonal { -std::f32::consts::FRAC_PI_4 } else { 0.0 };
    // Rotate about the galley's centre so it ends up in the middle of the page.
    let (s, c) = angle.sin_cos();
    let half = g / 2.0;
    let offset = vec2(half.x * c - half.y * s, half.x * s + half.y * c);
    p.add(egui::epaint::TextShape::new(page.center() - offset, galley, Color32::from_gray(0xB8)).with_angle(angle));
    p.text(pos2(rect.center().x, rect.bottom() - 8.0), Align2::CENTER_CENTER, caption, ui_font(10.5), pal().text_dim);
    r.clicked()
}

/// Page Style thumbnails (each style's texture, shrunk), made on first use.
fn page_style_tiles(app: &mut App, ctx: &egui::Context) -> Vec<Option<egui::TextureHandle>> {
    use rusty_document_writer::pagestyle::{self, PageBox};
    if app.page_style_tiles.is_none() {
        let page = PageBox { w: 612.0, h: 792.0, margins: (72.0, 72.0, 72.0, 72.0) };
        let v = pagestyle::STYLES
            .iter()
            .map(|ps| {
                let (bytes, _) = pagestyle::texture_image_scaled(ps.texture, &page, ps.paper, 0.4)?;
                let img = image::load_from_memory(&bytes).ok()?;
                let rgba = image::imageops::resize(&img.to_rgba8(), 170, 220, image::imageops::FilterType::Triangle);
                let ci = egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], &rgba);
                Some(ctx.load_texture(format!("pagestyle-{}", ps.id), ci, egui::TextureOptions::LINEAR))
            })
            .collect();
        app.page_style_tiles = Some(v);
    }
    app.page_style_tiles.clone().unwrap_or_default()
}

fn hex_color(h: &str) -> Color32 {
    let c = u32::from_str_radix(h, 16).unwrap_or(0xFFFFFF);
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// Design ▸ Page Style: the gallery of whole page looks.
pub fn page_style_menu(app: &mut App, r: &egui::Response, cmds: &mut Vec<Cmd>) {
    use rusty_document_writer::pagestyle;
    let open = egui::Popup::is_id_open(&r.ctx, egui::Popup::default_response_id(r)) || r.clicked();
    let tex = if open { page_style_tiles(app, &r.ctx) } else { Vec::new() };
    let current = app.doc.page_style().map(|p| p.id);
    egui::Popup::from_toggle_button_response(r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.label(egui::RichText::new(tr("Page Styles")).small().strong().color(pal().text_dim));
        let (tw, th) = (92.0, 119.0);
        egui::ScrollArea::vertical().max_height(560.0).show(ui, |ui| {
            for row in pagestyle::STYLES.iter().enumerate().collect::<Vec<_>>().chunks(3) {
                ui.horizontal(|ui| {
                    for (i, ps) in row {
                        let (rect, resp) = ui.allocate_exact_size(vec2(tw + 16.0, th + 34.0), Sense::click());
                        let p = ui.painter();
                        if resp.hovered() || current == Some(ps.id) {
                            p.rect_filled(rect, 3.0, if current == Some(ps.id) { pal().checked } else { pal().hover });
                        }
                        let page = Rect::from_min_size(rect.min + vec2(8.0, 6.0), vec2(tw, th));
                        p.rect_filled(page, 1.0, hex_color(ps.paper));
                        if let Some(Some(t)) = tex.get(*i) {
                            p.image(t.id(), page, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                        }
                        p.rect_stroke(page, 1.0, Stroke::new(1.0, Color32::from_gray(0x80)), StrokeKind::Outside);
                        let k = tw / 612.0;
                        if let Some((val, sz, color, space)) = ps.border {
                            let r = page.shrink(space as f32 * k);
                            let w = (sz as f32 / 8.0 * k * 1.6).max(0.8);
                            p.rect_stroke(r, 0.0, Stroke::new(w, hex_color(color)), StrokeKind::Middle);
                            if val != "single" {
                                p.rect_stroke(r.shrink(w + 1.2), 0.0, Stroke::new(0.7, hex_color(color)), StrokeKind::Middle);
                            }
                        }
                        // Text hints: a heading and body lines, light on dark pages.
                        let dark = hex_color(ps.paper).r() as u32 + hex_color(ps.paper).g() as u32 + hex_color(ps.paper).b() as u32 <= 3 * 90;
                        let ink = ps.ink.map(hex_color).unwrap_or(Color32::from_gray(0x50));
                        let head = if dark { Color32::from_rgb(0xA8, 0xC4, 0xFF) } else { Color32::from_rgb(0x15, 0x60, 0x82) };
                        let (x0, x1) = (page.left() + 72.0 * k, page.right() - 72.0 * k);
                        let mut y = page.top() + 80.0 * k;
                        p.hline(x0..=(x0 + (x1 - x0) * 0.55), y, Stroke::new(2.2, head));
                        y += 7.0;
                        for j in 0..6 {
                            let w = if j % 3 == 2 { 0.6 } else { 1.0 };
                            p.hline(x0..=(x0 + (x1 - x0) * w), y, Stroke::new(1.0, ink.gamma_multiply(if dark { 0.9 } else { 0.7 })));
                            y += 4.5;
                        }
                        if let Some((_, accent)) = ps.number {
                            let c = hex_color(accent);
                            p.rect_filled(Rect::from_center_size(pos2(x1 - 4.0, page.bottom() - 40.0 * k), vec2(7.0, 4.0)), 1.0, c);
                        }
                        let label = p.layout(tr(ps.name).to_string(), ui_font(11.0), pal().text, tw + 12.0);
                        p.galley(pos2(rect.center().x - label.size().x / 2.0, page.bottom() + 5.0), label, pal().text);
                        if resp.clicked() {
                            cmds.push(Cmd::ApplyPageStyle(ps.id));
                            ui.close();
                        }
                    }
                });
            }
        });
        ui.separator();
        if ui.add_enabled(current.is_some(), egui::Button::new(tr("Remove Page Style")).frame(false)).clicked() {
            cmds.push(Cmd::RemovePageStyle);
            ui.close();
        }
    });
}

pub fn watermark_menu(app: &App, r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        let mut group = "";
        let mut row: Vec<usize> = Vec::new();
        let flush = |ui: &mut Ui, row: &mut Vec<usize>, cmds: &mut Vec<Cmd>| {
            if row.is_empty() {
                return;
            }
            ui.horizontal(|ui| {
                for &i in row.iter() {
                    let (_, text, diag) = design::WATERMARK_PRESETS[i];
                    let caption = tr(if diag { "Diagonal" } else { "Horizontal" });
                    if watermark_tile(ui, tr(text), diag, caption) {
                        cmds.push(Cmd::Watermark(Some(i)));
                        ui.close();
                    }
                }
            });
            row.clear();
        };
        for (i, (g, _, _)) in design::WATERMARK_PRESETS.iter().enumerate() {
            if *g != group {
                flush(ui, &mut row, cmds);
                heading(ui, g);
                group = g;
            }
            row.push(i);
            if row.len() == 4 {
                flush(ui, &mut row, cmds);
            }
        }
        flush(ui, &mut row, cmds);
        ui.separator();
        if super::ribbon::menu_item(ui, "Custom Watermark…") {
            cmds.push(Cmd::CustomWatermark);
        }
        let has = app.doc.watermark_text().is_some();
        if ui.add_enabled(has, egui::Button::new(tr("Remove Watermark")).frame(false).min_size(vec2(ui.min_rect().width().max(150.0), 24.0))).clicked() {
            cmds.push(Cmd::ApplyWatermark(None));
        }
    });
}

/// The Watermark command for gallery entry `i` (text in the interface language).
pub fn preset_watermark(app: &App, i: usize) -> Option<Watermark> {
    let (_, text, diagonal) = *design::WATERMARK_PRESETS.get(i)?;
    Some(Watermark::Text { text: tr(text).to_string(), font: app.doc.theme.minor_latin.clone(), size: None, color: "C0C0C0".into(), semitransparent: true, diagonal })
}

// ---------------------------------------------------------------------------
// Cover pages

fn cover_tile(ui: &mut Ui, id: &str, name: &str) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(104.0, 150.0), Sense::click());
    let p = ui.painter();
    if r.hovered() {
        p.rect_filled(rect.expand(2.0), 3.0, pal().hover);
    }
    let page = Rect::from_min_size(rect.min + vec2(8.0, 4.0), vec2(88.0, 118.0));
    p.rect_filled(page, 0.0, Color32::WHITE);
    p.rect_stroke(page, 0.0, Stroke::new(1.0, Color32::from_gray(0xB0)), StrokeKind::Inside);
    let accent = Color32::from_rgb(0x15, 0x60, 0x82);
    let dark = Color32::from_rgb(0x0E, 0x28, 0x41);
    let line = |y: f32, x0: f32, x1: f32, c: Color32, w: f32| p.hline((page.left() + x0)..=(page.left() + x1), page.top() + y, Stroke::new(w, c));
    match id {
        "band" => {
            p.rect_filled(Rect::from_min_size(page.min + vec2(10.0, 26.0), vec2(68.0, 34.0)), 0.0, accent);
            line(40.0, 14.0, 52.0, Color32::WHITE, 3.0);
            line(48.0, 14.0, 40.0, Color32::WHITE, 1.5);
            line(92.0, 10.0, 30.0, dark, 1.5);
            line(96.0, 10.0, 24.0, dark, 1.0);
        }
        "sidebar" => {
            p.vline(page.left() + 12.0, (page.top() + 30.0)..=(page.top() + 46.0), Stroke::new(3.0, accent));
            line(35.0, 16.0, 62.0, accent, 3.0);
            line(43.0, 16.0, 46.0, dark, 1.5);
            line(88.0, 16.0, 36.0, dark, 1.5);
            line(92.0, 16.0, 30.0, dark, 1.0);
        }
        "minimal" => {
            line(10.0, 64.0, 78.0, dark, 1.0);
            line(70.0, 10.0, 78.0, accent, 1.0);
            line(78.0, 10.0, 54.0, Color32::BLACK, 3.0);
            line(85.0, 10.0, 40.0, accent, 1.5);
            line(90.0, 10.0, 30.0, dark, 1.0);
        }
        "frame" => {
            let fr = Rect::from_min_size(page.min + vec2(14.0, 26.0), vec2(60.0, 26.0));
            p.rect_stroke(fr, 0.0, Stroke::new(1.0, accent), StrokeKind::Inside);
            p.rect_stroke(fr.shrink(2.0), 0.0, Stroke::new(0.6, accent), StrokeKind::Inside);
            line(36.0, 24.0, 64.0, accent, 3.0);
            line(44.0, 30.0, 58.0, dark, 1.5);
            line(86.0, 34.0, 54.0, dark, 1.5);
            line(90.0, 38.0, 50.0, dark, 1.0);
        }
        "shaded" => {
            p.rect_filled(Rect::from_min_size(page.min + vec2(10.0, 24.0), vec2(68.0, 28.0)), 0.0, Color32::from_rgb(0xC1, 0xE4, 0xF5));
            line(35.0, 22.0, 66.0, dark, 3.0);
            line(43.0, 30.0, 58.0, accent, 1.5);
            line(86.0, 34.0, 54.0, dark, 1.5);
            line(90.0, 38.0, 50.0, dark, 1.0);
        }
        _ => {
            line(32.0, 18.0, 70.0, accent, 3.0);
            line(38.0, 14.0, 74.0, accent, 1.0);
            line(44.0, 28.0, 60.0, dark, 1.5);
            line(88.0, 34.0, 54.0, Color32::BLACK, 1.5);
            line(92.0, 38.0, 50.0, dark, 1.0);
        }
    }
    p.text(pos2(rect.center().x, rect.bottom() - 12.0), Align2::CENTER_CENTER, tr(name), ui_font(11.0), pal().text);
    r.clicked()
}

pub fn cover_menu(app: &App, r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        heading(ui, "Built-In");
        egui::Grid::new("cover-gallery").spacing([4.0, 4.0]).show(ui, |ui| {
            for (i, (id, name)) in design::COVER_PAGES.iter().enumerate() {
                if cover_tile(ui, id, name) {
                    cmds.push(Cmd::CoverPage(Some(id)));
                    ui.close();
                }
                if i % 3 == 2 {
                    ui.end_row();
                }
            }
        });
        ui.separator();
        if ui.add_enabled(app.doc.has_cover_page(), egui::Button::new(tr("Remove Current Cover Page")).frame(false).min_size(vec2(ui.min_rect().width().max(150.0), 24.0))).clicked() {
            cmds.push(Cmd::CoverPage(None));
        }
    });
}

// ---------------------------------------------------------------------------
// Drop cap, line numbers, hyphenation

/// The drop cap at the caret: (kind, lines, distance) of the cap paragraph or the one before.
fn caret_drop_cap(app: &App) -> Option<(String, u32, f32)> {
    let path = &app.caret.path;
    if app.caret.story != rusty_document_writer::layout::Story::Body || path.len() != 1 {
        return None;
    }
    let cap = |i: usize| match app.doc.body.get(i) {
        Some(rusty_document_writer::model::Block::Paragraph(p)) => design::drop_cap_of(p),
        _ => None,
    };
    cap(path[0]).or_else(|| path[0].checked_sub(1).and_then(cap))
}

pub fn drop_cap_menu(app: &App, r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(200.0);
        let cur = caret_drop_cap(app);
        let kind = cur.as_ref().map(|c| c.0.as_str());
        let lines = cur.as_ref().map(|c| c.1).unwrap_or(3);
        let dist = cur.as_ref().map(|c| c.2).unwrap_or(0.0);
        if check_item(ui, "None", kind.is_none()) {
            cmds.push(Cmd::DropCap(None, lines, dist));
        }
        if check_item(ui, "Dropped", kind == Some("drop")) {
            cmds.push(Cmd::DropCap(Some("drop"), lines, dist));
        }
        if check_item(ui, "In margin", kind == Some("margin")) {
            cmds.push(Cmd::DropCap(Some("margin"), lines, dist));
        }
        ui.separator();
        if super::ribbon::menu_item(ui, "Drop Cap Options…") {
            cmds.push(Cmd::DropCapOptions);
        }
    });
}

pub fn line_numbers_menu(app: &App, r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(260.0);
        let block = app.caret.path.first().copied().unwrap_or(0);
        let cur = if app.caret.story == rusty_document_writer::layout::Story::Body { app.doc.line_numbers(block) } else { None };
        if check_item(ui, "None", cur.is_none()) {
            cmds.push(Cmd::LineNumbers(None));
        }
        for (label, mode) in [("Continuous", "continuous"), ("Restart Each Page", "newPage"), ("Restart Each Section", "newSection")] {
            if check_item(ui, label, cur.as_deref() == Some(mode)) {
                cmds.push(Cmd::LineNumbers(Some(mode)));
            }
        }
        ui.separator();
        let suppressed = rusty_document_writer::edit::para(&app.doc, &app.caret).is_some_and(|p| app.doc.resolver().para(p.ppr.as_ref(), None).suppress_line_numbers);
        if check_item(ui, "Suppress for Current Paragraph", suppressed) {
            cmds.push(Cmd::SuppressLineNumbers(!suppressed));
        }
    });
}

pub fn hyphenation_menu(app: &App, r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(180.0);
        let on = app.doc.settings.auto_hyphenation;
        if check_item(ui, "None", !on) {
            cmds.push(Cmd::Hyphenation(false));
        }
        if check_item(ui, "Automatic", on) {
            cmds.push(Cmd::Hyphenation(true));
        }
    });
}

// ---------------------------------------------------------------------------
// Dialogs

impl App {
    pub fn open_page_borders(&mut self) {
        let block = self.caret.path.first().copied().unwrap_or(0);
        let sect = self.doc.sectpr_for_block_mut(block).clone();
        let (b, display, setting) = match PageBorder::of(&sect) {
            Some((b, d)) => {
                let s = if b.shadow { 2 } else { 1 };
                (b, d, s)
            }
            None => (PageBorder::default(), "allPages".to_string(), 0),
        };
        let apply = match display.as_str() {
            "firstPage" => ApplyTo::SectionFirstPage,
            "notFirstPage" => ApplyTo::SectionNotFirstPage,
            _ => ApplyTo::Document,
        };
        self.design_dlg = Some(Dlg::PageBorders(BorderDlg { setting, b, apply }));
    }

    pub fn open_watermark(&mut self) {
        let current = self.doc.watermark_text();
        let kind = match &current {
            Some(t) if !t.is_empty() => 2,
            Some(_) => 1,
            None => 2,
        };
        self.design_dlg = Some(Dlg::Watermark(WatermarkDlg {
            kind,
            text: current.filter(|t| !t.is_empty()).unwrap_or_else(|| tr("CONFIDENTIAL").to_string()),
            font: self.doc.theme.minor_latin.clone(),
            size: None,
            color: "C0C0C0".into(),
            semi: true,
            diagonal: true,
            picture: None,
            scale: None,
            washout: true,
        }));
    }

    pub fn open_drop_cap(&mut self) {
        let cur = caret_drop_cap(self);
        self.design_dlg = Some(Dlg::DropCap(DropCapDlg {
            kind: match cur.as_ref().map(|c| c.0.as_str()) {
                Some("drop") => 1,
                Some("margin") => 2,
                _ => 0,
            },
            lines: cur.as_ref().map(|c| c.1).unwrap_or(3),
            dist: cur.as_ref().map(|c| c.2).unwrap_or(0.0),
        }));
    }
}

const BORDER_STYLES: &[(&str, &str)] = &[
    ("single", "Single"),
    ("dotted", "Dotted"),
    ("dashed", "Dashed"),
    ("dashSmallGap", "Dashed (small gap)"),
    ("dotDash", "Dot dash"),
    ("double", "Double"),
    ("triple", "Triple"),
    ("thickThinSmallGap", "Thick-thin"),
    ("thinThickSmallGap", "Thin-thick"),
];

const BORDER_WIDTHS: &[(u32, &str)] = &[(2, "¼ pt"), (4, "½ pt"), (6, "¾ pt"), (8, "1 pt"), (12, "1½ pt"), (18, "2¼ pt"), (24, "3 pt"), (36, "4½ pt"), (48, "6 pt")];

/// Paint a horizontal sample of a border style.
fn style_sample(p: &egui::Painter, x0: f32, x1: f32, y: f32, style: &str, w: f32, c: Color32) {
    border_sample(p, x0, x1, y, true, style, w, c);
}

/// Paint a border style along `a0..a1` at cross position `at` (horizontal: x range at y;
/// vertical: y range at x).
#[allow(clippy::too_many_arguments)]
fn border_sample(p: &egui::Painter, a0: f32, a1: f32, at: f32, horizontal: bool, style: &str, w: f32, c: Color32) {
    let line = |from: f32, to: f32, off: f32, t: f32| {
        if horizontal {
            p.hline(from..=to, at + off, Stroke::new(t, c));
        } else {
            p.vline(at + off, from..=to, Stroke::new(t, c));
        }
    };
    match style {
        "double" => {
            line(a0, a1, -1.5, w);
            line(a0, a1, 1.5, w);
        }
        "triple" => {
            for d in [-3.0, 0.0, 3.0] {
                line(a0, a1, d, w);
            }
        }
        "thickThinSmallGap" => {
            line(a0, a1, -1.5, w * 2.5);
            line(a0, a1, 2.0, w);
        }
        "thinThickSmallGap" => {
            line(a0, a1, -2.0, w);
            line(a0, a1, 1.5, w * 2.5);
        }
        "dotted" | "dashed" | "dashSmallGap" | "dotDash" => {
            let (on, off) = match style {
                "dotted" => (w.max(1.5), 2.5),
                "dashSmallGap" => (6.0, 2.0),
                _ => (6.0, 4.0),
            };
            let mut x = a0;
            let mut k = 0;
            while x < a1 {
                let len = if style == "dotDash" && k % 2 == 1 { w.max(1.5) } else { on };
                line(x, (x + len).min(a1), 0.0, w.max(1.0));
                x += len + off;
                k += 1;
            }
        }
        _ => line(a0, a1, 0.0, w),
    }
}

fn setting_tile(ui: &mut Ui, label: &str, selected: bool, paint: impl FnOnce(&egui::Painter, Rect)) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(64.0, 72.0), Sense::click());
    let p = ui.painter();
    if selected {
        p.rect_filled(rect, 3.0, pal().checked);
        p.rect_stroke(rect, 3.0, Stroke::new(1.0, pal().accent), StrokeKind::Inside);
    } else if r.hovered() {
        p.rect_filled(rect, 3.0, pal().hover);
    }
    let icon = Rect::from_center_size(pos2(rect.center().x, rect.top() + 26.0), vec2(30.0, 36.0));
    paint(p, icon);
    p.text(pos2(rect.center().x, rect.bottom() - 9.0), Align2::CENTER_CENTER, tr(label), ui_font(11.0), pal().text);
    r.clicked()
}

fn color_button(ui: &mut Ui, id: &str, hex: &mut String, automatic: &str) {
    let c = if hex == "auto" { Color32::BLACK } else { rgb(hex) };
    let r = ui.add(egui::Button::new(egui::RichText::new("■■■■").color(c)).min_size(vec2(80.0, 22.0)));
    let _ = id;
    egui::Popup::from_toggle_button_response(&r).show(|ui| {
        ui.set_min_width(180.0);
        if let Some(pick) = super::ribbon::color_grid(ui, automatic) {
            *hex = pick.unwrap_or_else(|| "auto".into());
            ui.close();
        }
    });
}

pub fn dialog(app: &mut App, ctx: &egui::Context, cmds: &mut Vec<Cmd>) {
    let Some(dlg) = app.design_dlg.as_mut() else { return };
    let (mut ok, mut cancel) = (false, false);
    let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let buttons = |ui: &mut Ui, ok: &mut bool, cancel: &mut bool| {
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui.button(format!("  {}  ", tr("OK"))).clicked() {
                *ok = true;
            }
            if ui.button(format!("  {}  ", tr("Cancel"))).clicked() {
                *cancel = true;
            }
        });
    };
    match dlg {
        Dlg::PageBorders(d) => {
            egui::Modal::new(egui::Id::NULL.with("page-borders")).show(ctx, |ui| {
                ui.set_width(560.0);
                ui.heading(tr("Page Borders"));
                ui.add_space(6.0);
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.label(tr("Setting:"));
                        for (k, label) in [(0u8, "None"), (1, "Box"), (2, "Shadow")] {
                            let col = pal().icon;
                            if setting_tile(ui, label, d.setting == k, |p, r| {
                                p.rect_filled(r, 0.0, Color32::WHITE);
                                if k > 0 {
                                    p.rect_stroke(r.shrink(3.0), 0.0, Stroke::new(1.2, Color32::BLACK), StrokeKind::Inside);
                                }
                                if k == 2 {
                                    p.hline((r.left() + 6.0)..=(r.right() - 1.0), r.bottom() - 2.0, Stroke::new(2.5, Color32::BLACK));
                                    p.vline(r.right() - 2.0, (r.top() + 6.0)..=(r.bottom() - 1.0), Stroke::new(2.5, Color32::BLACK));
                                }
                                p.rect_stroke(r, 0.0, Stroke::new(0.5, col), StrokeKind::Outside);
                            }) {
                                d.setting = k;
                            }
                        }
                    });
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.set_width(220.0);
                        ui.label(tr("Style:"));
                        egui::Frame::new().fill(Color32::WHITE).stroke(Stroke::new(1.0, pal().sep)).show(ui, |ui| {
                            ui.set_width(210.0);
                            for (style, name) in BORDER_STYLES {
                                let (rect, r) = ui.allocate_exact_size(vec2(210.0, 22.0), Sense::click());
                                let sel = d.b.style == *style;
                                if sel {
                                    ui.painter().rect_filled(rect, 0.0, Color32::from_rgb(0xCC, 0xE4, 0xF7));
                                } else if r.hovered() {
                                    ui.painter().rect_filled(rect, 0.0, Color32::from_gray(0xEE));
                                }
                                style_sample(ui.painter(), rect.left() + 8.0, rect.right() - 8.0, rect.center().y, style, 1.2, Color32::BLACK);
                                let r = r.on_hover_text(tr(name));
                                if r.clicked() {
                                    d.b.style = style.to_string();
                                    if d.setting == 0 {
                                        d.setting = 1;
                                    }
                                }
                            }
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(tr("Color:"));
                            color_button(ui, "pb-color", &mut d.b.color, "Automatic");
                        });
                        ui.horizontal(|ui| {
                            ui.label(tr("Width:"));
                            let cur = BORDER_WIDTHS.iter().find(|w| w.0 == d.b.sz).map(|w| w.1).unwrap_or("½ pt");
                            egui::ComboBox::from_id_salt("pb-width").selected_text(cur).show_ui(ui, |ui| {
                                for (sz, name) in BORDER_WIDTHS {
                                    if ui.selectable_label(d.b.sz == *sz, *name).clicked() {
                                        d.b.sz = *sz;
                                    }
                                }
                            });
                        });
                    });
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.label(tr("Preview"));
                        let (rect, _) = ui.allocate_exact_size(vec2(150.0, 190.0), Sense::hover());
                        let p = ui.painter();
                        p.rect_filled(rect, 0.0, pal().field);
                        let page = Rect::from_center_size(rect.center(), vec2(110.0, 142.0));
                        p.rect_filled(page, 0.0, Color32::WHITE);
                        for k in 0..8 {
                            let y = page.top() + 30.0 + k as f32 * 10.0;
                            p.hline((page.left() + 22.0)..=(page.right() - 22.0), y, Stroke::new(1.5, Color32::from_gray(0xC8)));
                        }
                        if d.setting > 0 {
                            let c = if d.b.color == "auto" { Color32::BLACK } else { rgb(&d.b.color) };
                            let w = (d.b.sz as f32 / 8.0).clamp(0.6, 3.0);
                            let inner = page.shrink(10.0);
                            let p2 = ui.painter();
                            border_sample(p2, inner.left(), inner.right(), inner.top(), true, &d.b.style, w, c);
                            border_sample(p2, inner.left(), inner.right(), inner.bottom(), true, &d.b.style, w, c);
                            border_sample(p2, inner.top(), inner.bottom(), inner.left(), false, &d.b.style, w, c);
                            border_sample(p2, inner.top(), inner.bottom(), inner.right(), false, &d.b.style, w, c);
                            if d.setting == 2 {
                                p2.hline((inner.left() + 3.0)..=(inner.right() + 3.0), inner.bottom() + 2.5, Stroke::new(w * 2.0, c));
                                p2.vline(inner.right() + 2.5, (inner.top() + 3.0)..=(inner.bottom() + 3.0), Stroke::new(w * 2.0, c));
                            }
                        }
                        ui.add_space(6.0);
                        ui.label(tr("Apply to:"));
                        let names = [
                            (ApplyTo::Document, "Whole document"),
                            (ApplyTo::Section, "This section"),
                            (ApplyTo::SectionFirstPage, "This section - First page only"),
                            (ApplyTo::SectionNotFirstPage, "This section - All except first page"),
                        ];
                        let cur = names.iter().find(|n| n.0 == d.apply).map(|n| tr(n.1)).unwrap_or_default();
                        egui::ComboBox::from_id_salt("pb-apply").width(150.0).selected_text(cur).show_ui(ui, |ui| {
                            for (a, n) in names {
                                if ui.selectable_label(d.apply == a, tr(n)).clicked() {
                                    d.apply = a;
                                }
                            }
                        });
                    });
                });
                ui.add_space(8.0);
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(tr("Measure from:"));
                    ui.radio_value(&mut d.b.from_page, true, tr("Edge of page"));
                    ui.radio_value(&mut d.b.from_page, false, tr("Text"));
                });
                ui.horizontal(|ui| {
                    for (k, label) in [(0usize, "Top:"), (2, "Bottom:"), (1, "Left:"), (3, "Right:")] {
                        ui.label(tr(label));
                        ui.add(egui::DragValue::new(&mut d.b.space[k]).range(0..=31).suffix(" pt"));
                        ui.add_space(6.0);
                    }
                });
                buttons(ui, &mut ok, &mut cancel);
            });
            if ok {
                d.b.shadow = d.setting == 2;
                let border = (d.setting > 0).then(|| d.b.clone());
                cmds.push(Cmd::ApplyPageBorder(border, d.apply));
            }
        }
        Dlg::Watermark(d) => {
            let font_names = app.font_names.clone();
            egui::Modal::new(egui::Id::NULL.with("watermark")).show(ctx, |ui| {
                ui.set_width(470.0);
                ui.heading(tr("Printed Watermark"));
                ui.add_space(6.0);
                ui.radio_value(&mut d.kind, 0, tr("No watermark"));
                ui.radio_value(&mut d.kind, 1, tr("Picture watermark"));
                ui.add_enabled_ui(d.kind == 1, |ui| {
                    ui.indent("wm-pic", |ui| {
                        ui.horizontal(|ui| {
                            if ui.button(tr("Select Picture…")).clicked()
                                && let Some(path) = rfd::FileDialog::new().add_filter(tr("Pictures"), &["png", "jpg", "jpeg", "gif", "bmp"]).pick_file()
                                && let Ok(bytes) = std::fs::read(&path)
                            {
                                let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("png").to_ascii_lowercase();
                                d.picture = Some((path, bytes, ext));
                            }
                            let name = d.picture.as_ref().and_then(|p| p.0.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| tr("No picture selected").to_string());
                            ui.label(name);
                        });
                        ui.horizontal(|ui| {
                            ui.label(tr("Scale:"));
                            let label = d.scale.map(|s| format!("{}%", (s * 100.0).round())).unwrap_or_else(|| tr("Auto").to_string());
                            egui::ComboBox::from_id_salt("wm-scale").selected_text(label).show_ui(ui, |ui| {
                                if ui.selectable_label(d.scale.is_none(), tr("Auto")).clicked() {
                                    d.scale = None;
                                }
                                for s in [0.5f32, 1.0, 1.5, 2.0, 5.0] {
                                    if ui.selectable_label(d.scale == Some(s), format!("{}%", (s * 100.0) as u32)).clicked() {
                                        d.scale = Some(s);
                                    }
                                }
                            });
                            ui.checkbox(&mut d.washout, tr("Washout"));
                        });
                    });
                });
                ui.radio_value(&mut d.kind, 2, tr("Text watermark"));
                ui.add_enabled_ui(d.kind == 2, |ui| {
                    ui.indent("wm-text", |ui| {
                        egui::Grid::new("wm-grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                            ui.label(tr("Text:"));
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(&mut d.text).desired_width(220.0));
                                egui::ComboBox::from_id_salt("wm-presets").width(24.0).selected_text("").show_ui(ui, |ui| {
                                    let mut seen = Vec::new();
                                    for (_, t, _) in design::WATERMARK_PRESETS {
                                        if !seen.contains(t) {
                                            seen.push(*t);
                                            if ui.selectable_label(false, tr(t)).clicked() {
                                                d.text = tr(t).to_string();
                                            }
                                        }
                                    }
                                });
                            });
                            ui.end_row();
                            ui.label(tr("Font:"));
                            egui::ComboBox::from_id_salt("wm-font").width(220.0).height(300.0).selected_text(d.font.clone()).show_ui(ui, |ui| {
                                for f in &font_names {
                                    if ui.selectable_label(*f == d.font, f).clicked() {
                                        d.font = f.clone();
                                    }
                                }
                            });
                            ui.end_row();
                            ui.label(tr("Size:"));
                            let label = d.size.map(|s| format!("{s}")).unwrap_or_else(|| tr("Auto").to_string());
                            egui::ComboBox::from_id_salt("wm-size").selected_text(label).show_ui(ui, |ui| {
                                if ui.selectable_label(d.size.is_none(), tr("Auto")).clicked() {
                                    d.size = None;
                                }
                                for s in [36.0f32, 40.0, 44.0, 48.0, 54.0, 60.0, 66.0, 72.0, 80.0, 90.0, 96.0, 105.0, 120.0, 144.0] {
                                    if ui.selectable_label(d.size == Some(s), format!("{s}")).clicked() {
                                        d.size = Some(s);
                                    }
                                }
                            });
                            ui.end_row();
                            ui.label(tr("Color:"));
                            ui.horizontal(|ui| {
                                color_button(ui, "wm-color", &mut d.color, "Automatic");
                                ui.checkbox(&mut d.semi, tr("Semitransparent"));
                            });
                            ui.end_row();
                            ui.label(tr("Layout:"));
                            ui.horizontal(|ui| {
                                ui.radio_value(&mut d.diagonal, true, tr("Diagonal"));
                                ui.radio_value(&mut d.diagonal, false, tr("Horizontal"));
                            });
                            ui.end_row();
                        });
                    });
                });
                buttons(ui, &mut ok, &mut cancel);
            });
            if ok {
                let wm = match d.kind {
                    1 => d.picture.as_ref().map(|(_, bytes, ext)| Watermark::Picture { bytes: bytes.clone(), ext: ext.clone(), scale: d.scale, washout: d.washout }),
                    2 if !d.text.trim().is_empty() => Some(Watermark::Text {
                        text: d.text.trim().to_string(),
                        font: d.font.clone(),
                        size: d.size,
                        color: if d.color == "auto" { "000000".into() } else { d.color.clone() },
                        semitransparent: d.semi,
                        diagonal: d.diagonal,
                    }),
                    _ => None,
                };
                // Picture chosen but no file: keep the dialog open.
                if d.kind == 1 && wm.is_none() {
                    ok = false;
                } else {
                    cmds.push(Cmd::ApplyWatermark(wm));
                }
            }
        }
        Dlg::DropCap(d) => {
            egui::Modal::new(egui::Id::NULL.with("drop-cap")).show(ctx, |ui| {
                ui.set_width(300.0);
                ui.heading(tr("Drop Cap"));
                ui.add_space(6.0);
                ui.label(tr("Position"));
                ui.horizontal(|ui| {
                    for (k, label) in [(0u8, "None"), (1, "Dropped"), (2, "In margin")] {
                        if setting_tile(ui, label, d.kind == k, |p, r| {
                            p.rect_filled(r, 0.0, Color32::WHITE);
                            let x0 = r.left() + if k == 2 { 12.0 } else { 3.0 };
                            for j in 0..5 {
                                let y = r.top() + 6.0 + j as f32 * 6.0;
                                let start = if k == 1 && j < 3 { x0 + 10.0 } else { x0 };
                                p.hline(start..=(r.right() - 3.0), y, Stroke::new(1.5, Color32::from_gray(0xA0)));
                            }
                            if k > 0 {
                                let cx = if k == 2 { r.left() + 4.0 } else { r.left() + 7.0 };
                                p.text(pos2(cx, r.top() + 18.0), Align2::CENTER_CENTER, "A", ui_font(18.0), Color32::BLACK);
                            }
                        }) {
                            d.kind = k;
                        }
                    }
                });
                ui.add_space(6.0);
                ui.add_enabled_ui(d.kind > 0, |ui| {
                    egui::Grid::new("dc-grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                        ui.label(tr("Lines to drop:"));
                        ui.add(egui::DragValue::new(&mut d.lines).range(1..=10));
                        ui.end_row();
                        ui.label(tr("Distance from text:"));
                        ui.add(egui::DragValue::new(&mut d.dist).range(0.0..=72.0).speed(0.5).suffix(" pt"));
                        ui.end_row();
                    });
                });
                buttons(ui, &mut ok, &mut cancel);
            });
            if ok {
                let kind = match d.kind {
                    1 => Some("drop"),
                    2 => Some("margin"),
                    _ => None,
                };
                cmds.push(Cmd::DropCap(kind, d.lines, d.dist));
            }
        }
        Dlg::SetDefault => {
            egui::Modal::new(egui::Id::NULL.with("set-default")).show(ctx, |ui| {
                ui.set_width(400.0);
                ui.heading(tr("Set as Default"));
                ui.add_space(6.0);
                ui.label(tr("Do you want to set the current style set and theme as default? This affects all new documents."));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button(format!("  {}  ", tr("Yes"))).clicked() {
                        ok = true;
                    }
                    if ui.button(format!("  {}  ", tr("No"))).clicked() {
                        cancel = true;
                    }
                });
            });
            if ok {
                match save_default(&app.doc) {
                    Ok(()) => {}
                    Err(e) => app.dialog = super::Dialog::Message(tr("Set as Default").into(), tf("Couldn't save the defaults: {}", &[&e])),
                }
            }
        }
    }
    if ok || cancel || esc {
        app.design_dlg = None;
    }
}

// ---------------------------------------------------------------------------
// Set as Default: the user's own styles and theme for new documents

fn defaults_dir() -> Option<PathBuf> {
    std::env::var("LOCALAPPDATA").or_else(|_| std::env::var("HOME")).ok().map(|b| PathBuf::from(b).join("RustyDocumentWriter").join("defaults"))
}

/// Save the document's styles and theme as the defaults for new documents.
pub fn save_default(doc: &Document) -> Result<(), String> {
    let dir = defaults_dir().ok_or("no home folder")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for (rel, name) in [(opc::REL_STYLES, "styles.xml"), (opc::REL_THEME, "theme1.xml")] {
        let root = doc.aux_root(rel);
        std::fs::write(dir.join(name), rusty_document_writer::xml::serialize_document(&root, None)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// A new blank document with the user's saved defaults (Set as Default), if any.
pub fn new_document() -> Document {
    let mut doc = Document::new_blank();
    if let Some(dir) = defaults_dir() {
        for (rel, name) in [(opc::REL_STYLES, "styles.xml"), (opc::REL_THEME, "theme1.xml")] {
            if let Some(root) = std::fs::read(dir.join(name)).ok().and_then(|b| rusty_document_writer::xml::parse(&b).ok()) {
                doc.set_aux_root(rel, &root.root);
            }
        }
    }
    doc
}
