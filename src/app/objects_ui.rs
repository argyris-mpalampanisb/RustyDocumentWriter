//! Objects & Arrange in the ribbon: Insert-tab galleries and dialogs (text box, icons,
//! SmartArt, chart, screenshot, Quick Parts, signature line, object, equation, header &
//! footer), Home ▸ Format Painter and Sort, and Layout ▸ Arrange on the selected object.

use super::theme::*;
use super::{tf, tr, App, Cmd, Dialog};
use egui::{vec2, Color32, Ui};
use rusty_document_writer::charts::{self, Chart, ChartKind};
use rusty_document_writer::document::Document;
use rusty_document_writer::edit::{self, Pos};
use rusty_document_writer::inserts::{self, SortBy};
use rusty_document_writer::layout::{Story, MATH_OFF};
use rusty_document_writer::objects::{AlignTo, Order, Wrap, WRAPS};
use std::path::PathBuf;

/// An object to group: (paragraph path, offset, page box).
type Member = (Vec<usize>, usize, (f32, f32, f32, f32));

/// An object being moved, resized or turned with the mouse.
#[derive(Clone, Debug)]
pub struct ObjDrag {
    pub mode: DragMode,
    pub page: usize,
    /// The object's box when the drag started (page points) and its rotation.
    pub orig: (f32, f32, f32, f32),
    pub rot: f32,
    /// Pointer at the start and now (page points).
    pub start: (f32, f32),
    pub now: (f32, f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragMode {
    Move,
    /// Handle index: 0..8 clockwise from the top-left corner.
    Resize(u8),
    Rotate,
}

impl ObjDrag {
    /// The box (x, y, w, h) and rotation the drag would give.
    pub fn result(&self, keep_aspect: bool) -> ((f32, f32, f32, f32), f32) {
        let (x, y, w, h) = self.orig;
        let (dx, dy) = (self.now.0 - self.start.0, self.now.1 - self.start.1);
        match self.mode {
            DragMode::Move => ((x + dx, y + dy, w, h), self.rot),
            DragMode::Rotate => {
                let (cx, cy) = (x + w / 2.0, y + h / 2.0);
                let a = (self.now.1 - cy).atan2(self.now.0 - cx).to_degrees() + 90.0;
                // Snap to 15° steps near them.
                let snapped = (a / 15.0).round() * 15.0;
                let a = if (a - snapped).abs() < 3.0 { snapped } else { a };
                ((x, y, w, h), a.rem_euclid(360.0))
            }
            DragMode::Resize(k) => {
                let (mut l, mut t, mut r, mut b) = (x, y, x + w, y + h);
                match k {
                    0 => (l, t) = (l + dx, t + dy),
                    1 => t += dy,
                    2 => (r, t) = (r + dx, t + dy),
                    3 => r += dx,
                    4 => (r, b) = (r + dx, b + dy),
                    5 => b += dy,
                    6 => (l, b) = (l + dx, b + dy),
                    _ => l += dx,
                }
                let (mut nw, mut nh) = ((r - l).max(4.0), (b - t).max(4.0));
                // Corner handles keep the proportions.
                if keep_aspect && k % 2 == 0 && w > 0.0 && h > 0.0 {
                    let s = (nw / w).max(nh / h);
                    nw = w * s;
                    nh = h * s;
                    if k == 0 || k == 6 {
                        l = r - nw;
                    }
                    if k == 0 || k == 2 {
                        t = b - nh;
                    }
                }
                ((l, t, nw, nh), self.rot)
            }
        }
    }
}

/// An open Objects dialog.
pub enum Dlg {
    Text { path: Vec<usize>, off: usize, text: String },
    SmartArt { target: Option<(Vec<usize>, usize)>, layout: String, items: String, preview: Option<(String, egui::TextureHandle)> },
    Chart { target: Option<(Vec<usize>, usize)>, chart: Chart, preview: Option<(Chart, egui::TextureHandle)> },
    Equation { target: Option<(Vec<usize>, usize)>, latex: String, display: bool, preview: Option<(String, egui::TextureHandle)> },
    Signature { signer: String, title: String, email: String },
    Field { pick: usize },
    Sort { by: SortBy, descending: bool, column: usize, header: bool },
    SavePart { name: String },
}

fn menu_item(ui: &mut Ui, text: &str) -> bool {
    super::ribbon::menu_item(ui, text)
}

fn heading(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(tr(text)).small().strong().color(pal().text_dim));
}

// ---------------------------------------------------------------------------
// Insert-tab menus

pub fn text_box_menu(r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(200.0);
        heading(ui, "Built-In");
        if menu_item(ui, "Simple Text Box") {
            cmds.push(Cmd::InsertTextBox);
        }
    });
}

/// Icons gallery: symbols drawn with the system's symbol fonts.
pub fn icons_menu(app: &mut App, r: &egui::Response, cmds: &mut Vec<Cmd>) {
    let open = egui::Popup::is_id_open(&r.ctx, egui::Popup::default_response_id(r)) || r.clicked();
    if open && app.icon_tiles.is_none() {
        let mut tiles = Vec::new();
        for (_, set) in inserts::ICONS {
            for ch in set.chars() {
                if let Some(png) = inserts::icon_png(&app.fonts, ch, rusty_document_writer::props::Color(0x30, 0x30, 0x30), 48)
                    && let Ok(img) = image::load_from_memory(&png)
                {
                    let rgba = img.to_rgba8();
                    let ci = egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], &rgba);
                    tiles.push((ch, r.ctx.load_texture(format!("icon-{}", ch as u32), ci, egui::TextureOptions::LINEAR)));
                }
            }
        }
        app.icon_tiles = Some(tiles);
    }
    let Some(tiles) = app.icon_tiles.as_ref() else { return };
    egui::Popup::from_toggle_button_response(r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.set_max_width(460.0);
        egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
            for (cat, set) in inserts::ICONS {
                heading(ui, cat);
                ui.horizontal_wrapped(|ui| {
                    for ch in set.chars() {
                        if let Some((_, tex)) = tiles.iter().find(|t| t.0 == ch) {
                            let b = egui::Button::image(egui::Image::new((tex.id(), vec2(30.0, 30.0)))).fill(Color32::WHITE);
                            if ui.add(b).clicked() {
                                cmds.push(Cmd::InsertIcon(ch));
                                ui.close();
                            }
                        }
                    }
                });
            }
        });
    });
}

pub fn chart_menu(r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(180.0);
        for (k, name) in charts::KINDS {
            if menu_item(ui, name) {
                cmds.push(Cmd::InsertChart(*k));
            }
        }
    });
}

pub fn screenshot_menu(r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(180.0);
        if menu_item(ui, "Full Screen") {
            cmds.push(Cmd::Screenshot(false));
        }
        if menu_item(ui, "Screen Clipping") {
            cmds.push(Cmd::Screenshot(true));
        }
    });
}

pub fn quick_parts_menu(app: &App, r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(240.0);
        let parts = saved_parts();
        if !parts.is_empty() {
            heading(ui, "Quick Parts");
            for name in &parts {
                if ui.add(egui::Button::new(name).frame(false).min_size(vec2(ui.min_rect().width().max(150.0), 24.0))).clicked() {
                    cmds.push(Cmd::InsertQuickPart(name.clone()));
                }
            }
            ui.separator();
        }
        ui.menu_button(tr("Document Property"), |ui| {
            for (i, (name, ..)) in inserts::PROPERTIES.iter().enumerate() {
                if menu_item(ui, name) {
                    cmds.push(Cmd::InsertProperty(i));
                }
            }
        });
        if menu_item(ui, "Field…") {
            cmds.push(Cmd::FieldDialog);
        }
        ui.separator();
        if ui.add_enabled(app.has_sel(), egui::Button::new(tr("Save Selection to Quick Part Gallery…")).frame(false)).clicked() {
            cmds.push(Cmd::SaveQuickPart);
        }
        if !parts.is_empty() {
            ui.menu_button(tr("Delete a Quick Part"), |ui| {
                for name in &parts {
                    if ui.button(name).clicked() {
                        cmds.push(Cmd::DeleteQuickPart(name.clone()));
                    }
                }
            });
        }
    });
}

pub fn object_menu(r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(180.0);
        if menu_item(ui, "Text from File…") {
            cmds.push(Cmd::TextFromFile);
        }
    });
}

pub fn equation_menu(r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(260.0);
        heading(ui, "Built-In");
        for (name, latex) in rusty_document_writer::math::GALLERY {
            if menu_item(ui, name) {
                cmds.push(Cmd::InsertEquation(Some(latex.to_string())));
            }
        }
        ui.separator();
        if menu_item(ui, "Insert New Equation") {
            cmds.push(Cmd::InsertEquation(None));
        }
    });
}

pub fn header_menu(r: &egui::Response, footer: bool, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(220.0);
        heading(ui, "Built-In");
        for (id, name) in inserts::HF_DESIGNS {
            if menu_item(ui, name) {
                cmds.push(Cmd::HeaderDesign(footer, id));
            }
        }
        ui.separator();
        if menu_item(ui, if footer { "Edit Footer" } else { "Edit Header" }) {
            cmds.push(Cmd::EditHeader(footer));
        }
        if menu_item(ui, if footer { "Remove Footer" } else { "Remove Header" }) {
            cmds.push(Cmd::RemoveHeader(footer));
        }
    });
}

// ---------------------------------------------------------------------------
// Arrange menus (Layout tab)

pub fn position_menu(r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        heading(ui, "In Line with Text");
        if menu_item(ui, "In Line with Text") {
            cmds.push(Cmd::ObjWrap(Wrap::Inline));
        }
        heading(ui, "With Text Wrapping");
        egui::Grid::new("pos-grid").spacing([4.0, 4.0]).show(ui, |ui| {
            for row in 0..3 {
                for col in 0..3 {
                    let (rect, resp) = ui.allocate_exact_size(vec2(44.0, 52.0), egui::Sense::click());
                    let p = ui.painter();
                    p.rect_filled(rect, 1.0, if resp.hovered() { pal().hover } else { Color32::WHITE });
                    p.rect_stroke(rect, 1.0, egui::Stroke::new(1.0, Color32::from_gray(0xA0)), egui::StrokeKind::Inside);
                    for k in 0..6 {
                        p.hline((rect.left() + 5.0)..=(rect.right() - 5.0), rect.top() + 7.0 + k as f32 * 7.0, egui::Stroke::new(1.0, Color32::from_gray(0xC8)));
                    }
                    let b = egui::Rect::from_min_size(rect.min + vec2(4.0 + col as f32 * 12.0, 5.0 + row as f32 * 15.0), vec2(12.0, 12.0));
                    p.rect_filled(b, 0.0, Color32::from_rgb(0x2B, 0x6C, 0xB0));
                    if resp.on_hover_text(tr(["Top Left", "Top Center", "Top Right", "Middle Left", "Middle Center", "Middle Right", "Bottom Left", "Bottom Center", "Bottom Right"][row * 3 + col])).clicked() {
                        cmds.push(Cmd::ObjPosition(row, col));
                        ui.close();
                    }
                }
                ui.end_row();
            }
        });
    });
}

pub fn wrap_menu(app: &App, r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(200.0);
        let cur = app.selected_info().map(|i| i.wrap);
        for (w, name) in WRAPS {
            let label = if cur == Some(*w) { format!("✓  {}", tr(name)) } else { format!("     {}", tr(name)) };
            if ui.add(egui::Button::new(label).frame(false).min_size(vec2(ui.min_rect().width().max(150.0), 24.0))).clicked() {
                cmds.push(Cmd::ObjWrap(*w));
            }
        }
    });
}

pub fn order_menu(r: &egui::Response, forward: bool, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(200.0);
        if forward {
            if menu_item(ui, "Bring Forward") {
                cmds.push(Cmd::ObjOrder(Order::Forward));
            }
            if menu_item(ui, "Bring to Front") {
                cmds.push(Cmd::ObjOrder(Order::Front));
            }
            if menu_item(ui, "Bring in Front of Text") {
                cmds.push(Cmd::ObjWrap(Wrap::Front));
            }
        } else {
            if menu_item(ui, "Send Backward") {
                cmds.push(Cmd::ObjOrder(Order::Backward));
            }
            if menu_item(ui, "Send to Back") {
                cmds.push(Cmd::ObjOrder(Order::Back));
            }
            if menu_item(ui, "Send Behind Text") {
                cmds.push(Cmd::ObjWrap(Wrap::Behind));
            }
        }
    });
}

pub fn align_menu(app: &App, r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(200.0);
        for (a, name) in [(AlignTo::Left, "Align Left"), (AlignTo::Center, "Align Center"), (AlignTo::Right, "Align Right"), (AlignTo::Top, "Align Top"), (AlignTo::Middle, "Align Middle"), (AlignTo::Bottom, "Align Bottom")] {
            if menu_item(ui, name) {
                cmds.push(Cmd::ObjAlign(a));
            }
        }
        ui.separator();
        for (page, name) in [(true, "Align to Page"), (false, "Align to Margin")] {
            let label = if app.align_to_page == page { format!("✓  {}", tr(name)) } else { format!("     {}", tr(name)) };
            if ui.add(egui::Button::new(label).frame(false)).clicked() {
                cmds.push(Cmd::ObjAlignTarget(page));
            }
        }
    });
}

pub fn group_menu(r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(160.0);
        if menu_item(ui, "Group") {
            cmds.push(Cmd::ObjGroup(true));
        }
        if menu_item(ui, "Ungroup") {
            cmds.push(Cmd::ObjGroup(false));
        }
    });
}

pub fn rotate_menu(r: &egui::Response, cmds: &mut Vec<Cmd>) {
    egui::Popup::from_toggle_button_response(r).show(|ui| {
        ui.set_min_width(180.0);
        if menu_item(ui, "Rotate Right 90°") {
            cmds.push(Cmd::ObjRotate(90.0));
        }
        if menu_item(ui, "Rotate Left 90°") {
            cmds.push(Cmd::ObjRotate(-90.0));
        }
        if menu_item(ui, "Flip Vertical") {
            cmds.push(Cmd::ObjFlip(false));
        }
        if menu_item(ui, "Flip Horizontal") {
            cmds.push(Cmd::ObjFlip(true));
        }
    });
}

/// Selection Pane: every object in the document, with show/hide and rename.
pub fn selection_pane(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(tr("Selection")).size(16.0).color(pal().text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(egui::Button::new("✕").frame(false)).clicked() {
                app.side = None;
            }
        });
    });
    ui.add_space(6.0);
    let objs = rusty_document_writer::objects::all_objects(&app.doc);
    if objs.is_empty() {
        ui.label(egui::RichText::new(tr("There are no shapes or pictures in this document.")).color(pal().text_dim));
        return;
    }
    // Topmost first, as in Word.
    let mut objs = objs;
    objs.sort_by_key(|o| std::cmp::Reverse(o.2.z));
    for (path, off, info) in objs {
        let selected = app.sel_obj.as_ref().is_some_and(|s| s.0 == path && s.1 == off);
        ui.horizontal(|ui| {
            let eye = if info.hidden { "◌" } else { "👁" };
            if ui.small_button(eye).on_hover_text(tr(if info.hidden { "Show" } else { "Hide" })).clicked() {
                cmds.push(Cmd::ObjHide(path.clone(), off, !info.hidden));
            }
            let id = egui::Id::NULL.with(("rename", path.clone(), off));
            let editing = ui.data(|d| d.get_temp::<String>(id));
            match editing {
                Some(mut name) => {
                    let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(ui.available_width()));
                    r.request_focus();
                    if r.lost_focus() {
                        cmds.push(Cmd::ObjRename(path.clone(), off, name.clone()));
                        ui.data_mut(|d| d.remove::<String>(id));
                    } else {
                        ui.data_mut(|d| d.insert_temp(id, name));
                    }
                }
                None => {
                    let label = format!("{}  ·  {}", if info.name.is_empty() { tr(info.kind).to_string() } else { info.name.clone() }, tr(info.kind));
                    let r = ui.selectable_label(selected, label);
                    if r.clicked() {
                        cmds.push(Cmd::SelectObject(Some((path.clone(), off))));
                    }
                    if r.double_clicked() {
                        ui.data_mut(|d| d.insert_temp(id, info.name.clone()));
                    }
                }
            }
        });
    }
    ui.add_space(8.0);
    ui.label(egui::RichText::new(tr("Double-click a name to rename it. Ctrl+click objects on the page to select several (for Group).")).small().color(pal().text_dim));
}

// ---------------------------------------------------------------------------
// Quick Parts storage

fn parts_dir() -> Option<PathBuf> {
    std::env::var("LOCALAPPDATA").or_else(|_| std::env::var("HOME")).ok().map(|b| PathBuf::from(b).join("RustyDocumentWriter").join("quickparts"))
}

pub fn saved_parts() -> Vec<String> {
    let mut v: Vec<String> = parts_dir()
        .and_then(|d| std::fs::read_dir(d).ok())
        .map(|rd| rd.flatten().filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".xml").map(str::to_string)).collect())
        .unwrap_or_default();
    v.sort();
    v
}

fn safe_name(n: &str) -> String {
    n.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect::<String>().trim().to_string()
}

// ---------------------------------------------------------------------------
// Previews

fn texture(ctx: &egui::Context, name: &str, items: &[rusty_document_writer::layout::Item], w: f32, h: f32) -> egui::TextureHandle {
    let mut r = rusty_document_writer::render::Renderer::new();
    let mut all = vec![rusty_document_writer::layout::Item::Rect { x: 0.0, y: 0.0, w, h, color: rusty_document_writer::props::Color::WHITE }];
    all.extend_from_slice(items);
    let raster = r.render_transparent(&all, w, h, 1.5);
    let img = egui::ColorImage::from_rgba_unmultiplied([raster.width as usize, raster.height as usize], &raster.pixels);
    ctx.load_texture(name, img, egui::TextureOptions::LINEAR)
}

fn smartart_preview(ctx: &egui::Context, fonts: &rusty_document_writer::fonts::FontDb, layout: &str, items: &str) -> egui::TextureHandle {
    let mut d = Document::new_blank();
    let lines: Vec<String> = items.lines().map(str::to_string).collect();
    let at = edit::start_of_doc(&d);
    d.insert_smartart(&at, layout, &lines);
    let l = rusty_document_writer::layout::layout_document(&d, fonts, &Default::default());
    let mut items = Vec::new();
    if let Some(p) = l.pages.first() {
        // Centre the graphic (its frame fits its shapes) in the preview.
        let (ox, oy) = match p.objects.first() {
            Some(o) => (o.x - (432.0 - o.w) / 2.0, o.y - (252.0 - o.h) / 2.0),
            None => (p.margins.3, p.margins.0),
        };
        for it in &p.items {
            let mut it = it.clone();
            it.translate(-ox, -oy);
            items.push(it);
        }
    }
    texture(ctx, "smartart-preview", &items, 432.0, 252.0)
}

fn show_preview(ui: &mut Ui, tex: &egui::TextureHandle, max: egui::Vec2) {
    let sz = tex.size_vec2();
    let k = (max.x / sz.x).min(max.y / sz.y).min(1.0);
    ui.add(egui::Image::new((tex.id(), sz * k)));
}

// ---------------------------------------------------------------------------
// Dialogs

pub fn dialog(app: &mut App, ctx: &egui::Context, cmds: &mut Vec<Cmd>) {
    let Some(mut dlg) = app.objects_dlg.take() else { return };
    let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let buttons = |ui: &mut Ui, ok_label: &str| -> (bool, bool) {
        let (mut ok, mut cancel) = (false, false);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ok = ui.button(format!("  {}  ", tr(ok_label))).clicked();
            cancel = ui.button(format!("  {}  ", tr("Cancel"))).clicked();
        });
        (ok, cancel)
    };
    let fonts = app.fonts.clone();
    match &mut dlg {
        Dlg::Text { path, off, text } => {
            egui::Modal::new(egui::Id::NULL.with("obj-text")).show(ctx, |ui| {
                ui.set_width(420.0);
                ui.heading(tr("Edit Text"));
                ui.add(egui::TextEdit::multiline(text).desired_rows(6).desired_width(f32::INFINITY));
                let (ok, cancel) = buttons(ui, "OK");
                if ok {
                    cmds.push(Cmd::ApplyObjectText(path.clone(), *off, text.clone()));
                }
                close |= ok || cancel;
            });
        }
        Dlg::SmartArt { target, layout, items, preview } => {
            if preview.as_ref().is_none_or(|(k, _)| *k != format!("{layout}\u{1}{items}")) {
                *preview = Some((format!("{layout}\u{1}{items}"), smartart_preview(ctx, &fonts, layout, items)));
            }
            egui::Modal::new(egui::Id::NULL.with("smartart")).show(ctx, |ui| {
                ui.set_width(620.0);
                ui.heading(tr("SmartArt Graphic"));
                ui.horizontal(|ui| {
                    for (id, name) in inserts::SMARTART_LAYOUTS {
                        if ui.selectable_label(layout == id, tr(name)).clicked() {
                            *layout = id.to_string();
                        }
                    }
                });
                ui.add_space(6.0);
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.label(tr("Text (one item per line; indent for a level below):"));
                        ui.add(egui::TextEdit::multiline(items).desired_rows(10).desired_width(220.0));
                    });
                    if let Some((_, tex)) = preview {
                        show_preview(ui, tex, vec2(360.0, 220.0));
                    }
                });
                let (ok, cancel) = buttons(ui, "OK");
                if ok {
                    let lines: Vec<String> = items.lines().filter(|l| !l.trim().is_empty()).map(str::to_string).collect();
                    cmds.push(Cmd::ApplySmartArt(target.clone(), layout.clone(), lines));
                }
                close |= ok || cancel;
            });
        }
        Dlg::Chart { target, chart, preview } => {
            if preview.as_ref().is_none_or(|(c, _)| c != chart) {
                let items = chart.items(&fonts, 360.0, 220.0);
                *preview = Some((chart.clone(), texture(ctx, "chart-preview", &items, 360.0, 220.0)));
            }
            egui::Modal::new(egui::Id::NULL.with("chart")).show(ctx, |ui| {
                ui.set_width(760.0);
                ui.heading(tr("Chart"));
                ui.horizontal(|ui| {
                    for (k, name) in charts::KINDS {
                        if ui.selectable_label(chart.kind == *k, tr(name)).clicked() {
                            chart.kind = *k;
                        }
                    }
                    ui.separator();
                    ui.checkbox(&mut chart.stacked, tr("Stacked"));
                    ui.checkbox(&mut chart.legend, tr("Legend"));
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Chart title:"));
                    ui.add(egui::TextEdit::singleline(&mut chart.title).desired_width(260.0));
                });
                ui.add_space(4.0);
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        // Data sheet: categories down, series across.
                        egui::ScrollArea::both().max_height(240.0).max_width(380.0).min_scrolled_width(380.0).show(ui, |ui| {
                            egui::Grid::new("chart-data").spacing([4.0, 3.0]).show(ui, |ui| {
                                ui.label("");
                                for s in chart.series.iter_mut() {
                                    ui.add_sized([72.0, 20.0], egui::TextEdit::singleline(&mut s.name));
                                }
                                ui.end_row();
                                let ncat = chart.categories.len();
                                for c in 0..ncat {
                                    ui.add_sized([90.0, 20.0], egui::TextEdit::singleline(&mut chart.categories[c]));
                                    for s in chart.series.iter_mut() {
                                        while s.values.len() < ncat {
                                            s.values.push(0.0);
                                        }
                                        ui.add_sized([72.0, 20.0], egui::DragValue::new(&mut s.values[c]).speed(0.1).max_decimals(3));
                                    }
                                    ui.end_row();
                                }
                            });
                        });
                        ui.horizontal(|ui| {
                            if ui.small_button(tr("Add Category")).clicked() {
                                let n = chart.categories.len() + 1;
                                chart.categories.push(tf("Category {}", &[&n]));
                            }
                            if ui.small_button(tr("Remove Category")).clicked() && chart.categories.len() > 1 {
                                chart.categories.pop();
                                for s in chart.series.iter_mut() {
                                    s.values.truncate(chart.categories.len());
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            if ui.small_button(tr("Add Series")).clicked() {
                                let n = chart.series.len() + 1;
                                chart.series.push(charts::Series { name: tf("Series {}", &[&n]), values: vec![1.0; chart.categories.len()], color: None });
                            }
                            if ui.small_button(tr("Remove Series")).clicked() && chart.series.len() > 1 {
                                chart.series.pop();
                            }
                        });
                    });
                    if let Some((_, tex)) = preview {
                        show_preview(ui, tex, vec2(360.0, 220.0));
                    }
                });
                let (ok, cancel) = buttons(ui, "OK");
                if ok {
                    cmds.push(Cmd::ApplyChart(target.clone(), chart.clone()));
                }
                close |= ok || cancel;
            });
        }
        Dlg::Equation { target, latex, display, preview } => {
            if preview.as_ref().is_none_or(|(l, _)| l != latex) {
                let e = rusty_document_writer::math::latex_to_omml(latex, false);
                let (items, w, h, _) = rusty_document_writer::math::layout(&e, &fonts, 20.0, rusty_document_writer::props::Color::BLACK);
                let mut items = items;
                for it in items.iter_mut() {
                    it.translate(8.0, 6.0);
                }
                *preview = Some((latex.clone(), texture(ctx, "eq-preview", &items, (w + 16.0).max(40.0), (h + 12.0).max(30.0))));
            }
            egui::Modal::new(egui::Id::NULL.with("equation")).show(ctx, |ui| {
                ui.set_width(560.0);
                ui.heading(tr("Equation"));
                ui.horizontal_wrapped(|ui| {
                    for (label, snippet) in [("x/y", r"\frac{a}{b}"), ("xʸ", "^{2}"), ("xᵧ", "_{i}"), ("√", r"\sqrt{x}"), ("ⁿ√", r"\sqrt[n]{x}"), ("∑", r"\sum_{i=1}^{n}"), ("∫", r"\int_{a}^{b}"), ("(…)", r"\left(x\right)"), ("lim", r"\lim_{x\to\infty}"), ("sin", r"\sin"), ("x̄", r"\overline{x}"), ("[⋯]", r"\begin{matrix}a&b\\c&d\end{matrix}")] {
                        if ui.button(label).clicked() {
                            latex.push_str(snippet);
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    for (sym, name) in [("α", "alpha"), ("β", "beta"), ("γ", "gamma"), ("δ", "delta"), ("θ", "theta"), ("λ", "lambda"), ("μ", "mu"), ("π", "pi"), ("σ", "sigma"), ("ω", "omega"), ("Δ", "Delta"), ("Ω", "Omega"), ("±", "pm"), ("×", "times"), ("÷", "div"), ("≤", "le"), ("≥", "ge"), ("≠", "ne"), ("≈", "approx"), ("∞", "infty"), ("→", "to"), ("∂", "partial"), ("∈", "in")] {
                        if ui.button(sym).clicked() {
                            latex.push_str(&format!("\\{name} "));
                        }
                    }
                });
                ui.add(egui::TextEdit::multiline(latex).desired_rows(3).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace));
                ui.label(egui::RichText::new(format!("{} {}", tr("LaTeX syntax:"), r"\frac{a}{b}  x^{2}  x_{i}  \sqrt{x}  \sum_{i=1}^{n}  \alpha …")).small().color(pal().text_dim));
                if let Some((_, tex)) = preview {
                    egui::Frame::new().fill(Color32::WHITE).inner_margin(6.0).show(ui, |ui| show_preview(ui, tex, vec2(520.0, 160.0)));
                }
                if target.is_none() {
                    ui.checkbox(display, tr("Display (on its own line)"));
                }
                let (ok, cancel) = buttons(ui, "OK");
                if ok && !latex.trim().is_empty() {
                    cmds.push(Cmd::ApplyEquation(target.clone(), latex.trim().to_string(), *display));
                }
                close |= ok || cancel;
            });
        }
        Dlg::Signature { signer, title, email } => {
            egui::Modal::new(egui::Id::NULL.with("signature")).show(ctx, |ui| {
                ui.set_width(380.0);
                ui.heading(tr("Signature Setup"));
                egui::Grid::new("sig-g").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    ui.label(tr("Suggested signer:"));
                    ui.add(egui::TextEdit::singleline(signer).desired_width(220.0));
                    ui.end_row();
                    ui.label(tr("Suggested signer's title:"));
                    ui.add(egui::TextEdit::singleline(title).desired_width(220.0));
                    ui.end_row();
                    ui.label(tr("Suggested signer's e-mail:"));
                    ui.add(egui::TextEdit::singleline(email).desired_width(220.0));
                    ui.end_row();
                });
                let (ok, cancel) = buttons(ui, "OK");
                if ok {
                    cmds.push(Cmd::ApplySignature(signer.clone(), title.clone(), email.clone()));
                }
                close |= ok || cancel;
            });
        }
        Dlg::Field { pick } => {
            egui::Modal::new(egui::Id::NULL.with("field")).show(ctx, |ui| {
                ui.set_width(340.0);
                ui.heading(tr("Field"));
                egui::Frame::new().stroke(egui::Stroke::new(1.0, pal().sep)).show(ui, |ui| {
                    egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for (i, (instr, name)) in inserts::FIELDS.iter().enumerate() {
                            let kw = instr.split_whitespace().next().unwrap_or("");
                            if ui.selectable_label(*pick == i, format!("{kw}  —  {}", tr(name))).clicked() {
                                *pick = i;
                            }
                        }
                    });
                });
                let (ok, cancel) = buttons(ui, "OK");
                if ok {
                    cmds.push(Cmd::ApplyField(inserts::FIELDS[*pick].0.to_string()));
                }
                close |= ok || cancel;
            });
        }
        Dlg::Sort { by, descending, column, header } => {
            let in_table = app.caret.story == Story::Body && app.caret.path.len() >= 4;
            egui::Modal::new(egui::Id::NULL.with("sort")).show(ctx, |ui| {
                ui.set_width(340.0);
                ui.heading(tr("Sort Text"));
                egui::Grid::new("sort-g").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    ui.label(tr("Sort by:"));
                    if in_table {
                        ui.add(egui::DragValue::new(column).range(0..=30).custom_formatter(|v, _| tf("Column {}", &[&(v as usize + 1)])));
                    } else {
                        ui.label(tr("Paragraphs"));
                    }
                    ui.end_row();
                    ui.label(tr("Type:"));
                    ui.horizontal(|ui| {
                        ui.radio_value(by, SortBy::Text, tr("Text"));
                        ui.radio_value(by, SortBy::Number, tr("Number"));
                    });
                    ui.end_row();
                    ui.label("");
                    ui.horizontal(|ui| {
                        ui.radio_value(descending, false, tr("Ascending"));
                        ui.radio_value(descending, true, tr("Descending"));
                    });
                    ui.end_row();
                });
                if in_table {
                    ui.checkbox(header, tr("My list has a header row"));
                }
                let (ok, cancel) = buttons(ui, "OK");
                if ok {
                    cmds.push(Cmd::ApplySort(*by, *descending, *column, *header));
                }
                close |= ok || cancel;
            });
        }
        Dlg::SavePart { name } => {
            egui::Modal::new(egui::Id::NULL.with("savepart")).show(ctx, |ui| {
                ui.set_width(320.0);
                ui.heading(tr("Create New Building Block"));
                ui.horizontal(|ui| {
                    ui.label(tr("Name:"));
                    ui.add(egui::TextEdit::singleline(name).desired_width(200.0));
                });
                let (ok, cancel) = buttons(ui, "OK");
                if ok && !safe_name(name).is_empty() {
                    cmds.push(Cmd::ApplySaveQuickPart(safe_name(name)));
                }
                close |= ok || cancel;
            });
        }
    }
    if !close {
        app.objects_dlg = Some(dlg);
    }
}

// ---------------------------------------------------------------------------
// Commands

/// Run a screenshot tool; returns the PNG.
fn screenshot(region: bool) -> Result<Vec<u8>, String> {
    let out = std::env::temp_dir().join(format!("rdw-shot-{}.png", std::process::id()));
    let _ = std::fs::remove_file(&out);
    let o = out.to_string_lossy().to_string();
    #[cfg(target_os = "macos")]
    let tries: Vec<Vec<String>> = vec![vec!["screencapture".into(), if region { "-i".into() } else { "-x".into() }, o.clone()]];
    #[cfg(target_os = "windows")]
    let tries: Vec<Vec<String>> = vec![vec![
        "powershell".into(),
        "-NoProfile".into(),
        "-Command".into(),
        format!("Add-Type -AssemblyName System.Windows.Forms,System.Drawing; $b=[System.Windows.Forms.SystemInformation]::VirtualScreen; $i=New-Object System.Drawing.Bitmap $b.Width,$b.Height; $g=[System.Drawing.Graphics]::FromImage($i); $g.CopyFromScreen($b.Left,$b.Top,0,0,$i.Size); $i.Save('{o}')"),
    ]];
    #[cfg(all(unix, not(target_os = "macos")))]
    let tries: Vec<Vec<String>> = if region {
        vec![
            vec!["spectacle".into(), "-b".into(), "-n".into(), "-r".into(), "-o".into(), o.clone()],
            vec!["gnome-screenshot".into(), "-a".into(), "-f".into(), o.clone()],
            vec!["sh".into(), "-c".into(), format!("grim -g \"$(slurp)\" '{o}'")],
            vec!["scrot".into(), "-s".into(), o.clone()],
            vec!["import".into(), o.clone()],
        ]
    } else {
        vec![
            vec!["spectacle".into(), "-b".into(), "-n".into(), "-f".into(), "-o".into(), o.clone()],
            vec!["gnome-screenshot".into(), "-f".into(), o.clone()],
            vec!["grim".into(), o.clone()],
            vec!["scrot".into(), o.clone()],
            vec!["import".into(), "-window".into(), "root".into(), o.clone()],
        ]
    };
    for t in tries {
        if std::process::Command::new(&t[0]).args(&t[1..]).status().is_ok_and(|s| s.success()) && out.exists() {
            let bytes = std::fs::read(&out).map_err(|e| e.to_string())?;
            let _ = std::fs::remove_file(&out);
            return Ok(bytes);
        }
    }
    Err(tr("No screenshot tool was found (Spectacle, GNOME Screenshot, grim, scrot or ImageMagick).").into())
}

impl App {
    /// The selected object's arrangement, if an object (not an equation) is selected.
    pub fn selected_info(&self) -> Option<rusty_document_writer::objects::ObjInfo> {
        let (p, o) = self.sel_obj.as_ref()?;
        if *o >= MATH_OFF {
            return None;
        }
        rusty_document_writer::objects::object_info(&self.doc, p, *o)
    }

    /// The selected object's box on its page: (page, x, y, w, h).
    pub fn selected_box(&self) -> Option<(usize, f32, f32, f32, f32)> {
        let (p, o) = self.sel_obj.as_ref()?;
        let l = self.layout.as_ref()?;
        l.pages.iter().enumerate().find_map(|(pi, pg)| pg.objects.iter().find(|x| x.path == *p && x.off == *o).map(|x| (pi, x.x, x.y, x.w, x.h)))
    }

    fn need_object(&mut self) -> Option<(Vec<usize>, usize)> {
        match self.sel_obj.clone().filter(|s| s.1 < MATH_OFF) {
            Some(s) => Some(s),
            None => {
                self.dialog = Dialog::Message(tr("Arrange").into(), tr("Select a picture, shape, chart or text box first (click it on the page).").into());
                None
            }
        }
    }

    fn obj_edit(&mut self, f: impl FnOnce(&mut Document, &[usize], usize)) {
        if let Some((p, o)) = self.need_object() {
            self.checkpoint("object");
            f(&mut self.doc, &p, o);
            self.invalidate();
        }
    }

    /// Open the editor for an object (double-click).
    pub fn edit_object_at(&mut self, path: Vec<usize>, off: usize) {
        if off >= MATH_OFF {
            if let Some((latex, display)) = self.doc.equation_latex(&path, off - MATH_OFF) {
                self.objects_dlg = Some(Dlg::Equation { target: Some((path, off)), latex, display, preview: None });
            }
            return;
        }
        if let Some((layout, items)) = self.doc.smartart_at(&path, off) {
            self.objects_dlg = Some(Dlg::SmartArt { target: Some((path, off)), layout, items: items.join("\n"), preview: None });
        } else if let Some(chart) = self.doc.chart_at(&path, off) {
            self.objects_dlg = Some(Dlg::Chart { target: Some((path, off)), chart, preview: None });
        } else if let Some(text) = self.doc.object_text(&path, off) {
            self.objects_dlg = Some(Dlg::Text { path, off, text });
        }
    }

    pub(super) fn run_objects(&mut self, cmd: Cmd) -> Option<Cmd> {
        let fonts = self.fonts.clone();
        match cmd {
            Cmd::SelectObject(s) => {
                self.sel_obj = s;
                self.multi_sel.clear();
            }
            Cmd::ObjWrap(w) => {
                let pos = self.selected_box().map(|b| (b.1, b.2));
                self.obj_edit(|d, p, o| d.set_wrap(p, o, w, pos));
            }
            Cmd::ObjPosition(r, c) => self.obj_edit(|d, p, o| d.set_position_preset(p, o, r, c)),
            Cmd::ObjOrder(ord) => self.obj_edit(|d, p, o| d.reorder_object(p, o, ord)),
            Cmd::ObjAlign(a) => {
                let page = self.align_to_page;
                if self.selected_info().is_some_and(|i| i.wrap == Wrap::Inline) {
                    let pos = self.selected_box().map(|b| (b.1, b.2));
                    self.obj_edit(|d, p, o| d.set_wrap(p, o, Wrap::Square, pos));
                }
                self.obj_edit(|d, p, o| d.align_object(p, o, a, page));
            }
            Cmd::ObjAlignTarget(page) => self.align_to_page = page,
            Cmd::ObjRotate(delta) => {
                let cur = self.selected_info().map(|i| i.rot).unwrap_or(0.0);
                self.obj_edit(|d, p, o| d.transform_object(p, o, Some(cur + delta), None, None));
            }
            Cmd::ObjRotateTo(deg) => self.obj_edit(|d, p, o| d.transform_object(p, o, Some(deg), None, None)),
            Cmd::ObjFlip(horizontal) => {
                let cur = self.selected_info().map(|i| i.flip).unwrap_or((false, false));
                self.obj_edit(|d, p, o| if horizontal { d.transform_object(p, o, None, Some(!cur.0), None) } else { d.transform_object(p, o, None, None, Some(!cur.1)) });
            }
            Cmd::ObjMove(x, y) => self.obj_edit(|d, p, o| d.move_object(p, o, x, y)),
            Cmd::ObjResize(w, h) => self.obj_edit(|d, p, o| d.resize_object(p, o, w, h)),
            Cmd::ObjMoveInline(to) => {
                if let Some((p, o)) = self.need_object() {
                    self.checkpoint("object");
                    let item = edit::para(&self.doc, &Pos::body(p.clone(), o)).and_then(|par| {
                        let (rp, ii, _) = par.locate(o, false)?;
                        let mut items = &par.inlines;
                        let mut run = None;
                        for (k, &i) in rp.iter().enumerate() {
                            match items.get(i)? {
                                rusty_document_writer::model::Inline::Run(r) if k + 1 == rp.len() => run = Some(r),
                                rusty_document_writer::model::Inline::Container { children, .. } => items = children,
                                _ => return None,
                            }
                        }
                        run?.items.get(ii).cloned()
                    });
                    if let Some(item) = item {
                        let from = Pos::body(p.clone(), o);
                        // Insert first when the target comes later, so offsets stay valid.
                        if to.cmp_doc(&from) == std::cmp::Ordering::Greater {
                            edit::insert_item(&mut self.doc, &to, item, None);
                            self.doc.delete_object(&p, o);
                            let mut t = to.clone();
                            if t.path == p {
                                t.off -= 1;
                            }
                            self.sel_obj = Some((t.path.clone(), t.off));
                        } else {
                            self.doc.delete_object(&p, o);
                            edit::insert_item(&mut self.doc, &to, item, None);
                            self.sel_obj = Some((to.path.clone(), to.off));
                        }
                        self.invalidate();
                    }
                }
            }
            Cmd::ObjGroup(group) => {
                if group {
                    let mut members: Vec<(Vec<usize>, usize)> = self.multi_sel.clone();
                    if let Some(s) = self.sel_obj.clone()
                        && !members.contains(&s)
                    {
                        members.push(s);
                    }
                    let boxes: Vec<Member> = members
                        .iter()
                        .filter_map(|(p, o)| {
                            let l = self.layout.as_ref()?;
                            let b = l.pages.iter().find_map(|pg| pg.objects.iter().find(|x| x.path == *p && x.off == *o && !x.inline))?;
                            Some((p.clone(), *o, (b.x, b.y, b.w, b.h)))
                        })
                        .collect();
                    if boxes.len() < 2 {
                        self.dialog = Dialog::Message(tr("Group").into(), tr("Ctrl+click two or more floating objects on the page to group them.").into());
                    } else {
                        self.checkpoint("object");
                        let at = self.doc.group_objects(&boxes);
                        self.sel_obj = at.map(|a| (a.path, a.off));
                        self.multi_sel.clear();
                        self.invalidate();
                    }
                } else if let (Some((p, o)), Some(b)) = (self.need_object(), self.selected_box()) {
                    self.checkpoint("object");
                    if !self.doc.ungroup_object(&p, o, (b.1, b.2)) {
                        self.dialog = Dialog::Message(tr("Ungroup").into(), tr("The selected object isn't a group.").into());
                    }
                    self.sel_obj = None;
                    self.invalidate();
                }
            }
            Cmd::ObjDelete => {
                if let Some((p, o)) = self.sel_obj.take() {
                    self.checkpoint("object");
                    if o >= MATH_OFF {
                        self.doc.set_equation(&p, o - MATH_OFF, None);
                    } else {
                        self.doc.delete_object(&p, o);
                    }
                    self.caret = edit::clamp(&self.doc, &Pos::body(p, if o >= MATH_OFF { o - MATH_OFF } else { o }));
                    self.anchor = self.caret.clone();
                    self.invalidate();
                }
            }
            Cmd::ObjRename(p, o, name) => {
                self.checkpoint("object");
                self.doc.rename_object(&p, o, &name);
                self.invalidate();
            }
            Cmd::ObjHide(p, o, hide) => {
                self.checkpoint("object");
                self.doc.set_object_hidden(&p, o, hide);
                self.invalidate();
            }
            Cmd::SelectionPane => self.side = if self.side == Some(super::review_ui::Side::Selection) { None } else { Some(super::review_ui::Side::Selection) },
            Cmd::EditObject(p, o) => self.edit_object_at(p, o),
            // Insert tab.
            Cmd::InsertTextBox => {
                self.checkpoint("object");
                let at = self.caret.clone();
                let text = tr("Type your text here").to_string();
                self.doc.insert_text_box(&at, 180.0, 72.0, &text);
                self.sel_obj = Some((at.path.clone(), at.off));
                self.invalidate();
                self.objects_dlg = Some(Dlg::Text { path: at.path, off: at.off, text });
            }
            Cmd::ApplyObjectText(p, o, text) => {
                self.checkpoint("object");
                self.doc.set_object_text(&p, o, &text);
                self.invalidate();
            }
            Cmd::InsertIcon(ch) => {
                let color = self.doc.theme.colors.get("dk2").copied().unwrap_or(rusty_document_writer::props::Color(0x30, 0x30, 0x30));
                if let Some(png) = inserts::icon_png(&fonts, ch, color, 256) {
                    return Some(Cmd::InsertPictureBytes(png, "png".into(), format!("Icon {}", ch as u32), 72.0, 72.0));
                }
            }
            Cmd::SmartArt => self.objects_dlg = Some(Dlg::SmartArt { target: None, layout: "process".into(), items: [tr("First"), tr("Second"), tr("Third")].join("\n"), preview: None }),
            Cmd::ApplySmartArt(target, layout, items) => {
                self.checkpoint("object");
                match target {
                    Some((p, o)) => self.doc.update_smartart(&p, o, &layout, &items),
                    None => {
                        let at = self.caret.clone();
                        self.doc.insert_smartart(&at, &layout, &items);
                        self.caret = Pos { off: at.off + 1, ..at };
                        self.anchor = self.caret.clone();
                    }
                }
                self.invalidate();
            }
            Cmd::InsertChart(kind) => {
                let mut c = Chart { kind, ..Default::default() };
                c.title = tr("Chart Title").into();
                if matches!(kind, ChartKind::Pie | ChartKind::Doughnut) {
                    c.series.truncate(1);
                    c.series[0].name = tr("Sales").into();
                }
                for (i, s) in c.series.iter_mut().enumerate() {
                    s.name = tf("Series {}", &[&(i + 1)]);
                }
                for (i, cat) in c.categories.iter_mut().enumerate() {
                    *cat = tf("Category {}", &[&(i + 1)]);
                }
                self.objects_dlg = Some(Dlg::Chart { target: None, chart: c, preview: None });
            }
            Cmd::ApplyChart(target, chart) => {
                self.checkpoint("object");
                match target {
                    Some((p, o)) => {
                        self.doc.update_chart(&p, o, &chart);
                    }
                    None => {
                        let at = self.caret.clone();
                        self.doc.insert_chart(&at, &chart);
                        self.caret = Pos { off: at.off + 1, ..at };
                        self.anchor = self.caret.clone();
                    }
                }
                self.invalidate();
            }
            Cmd::Screenshot(region) => match screenshot(region) {
                Ok(png) => {
                    if let Ok(img) = image::load_from_memory(&png) {
                        let (w, h) = (img.width() as f32 * 0.75, img.height() as f32 * 0.75);
                        return Some(Cmd::InsertPictureBytes(png, "png".into(), tr("Screenshot").into(), w, h));
                    }
                }
                Err(e) => self.dialog = Dialog::Message(tr("Screenshot").into(), e),
            },
            Cmd::InsertProperty(i) => {
                if let Some(&(name, el, pfx)) = inserts::PROPERTIES.get(i) {
                    self.checkpoint("field");
                    let at = self.caret.clone();
                    let p = self.doc.insert_property(&at, tr(name), el, pfx);
                    self.caret = p.clone();
                    self.anchor = p;
                    self.invalidate();
                }
            }
            Cmd::FieldDialog => self.objects_dlg = Some(Dlg::Field { pick: 0 }),
            Cmd::ApplyField(instr) => {
                self.checkpoint("field");
                let page = self.locate(&self.caret).and_then(|(pi, _)| self.layout.as_ref().map(|l| l.pages[pi].number)).unwrap_or(1);
                let pages = self.layout.as_ref().map(|l| l.pages.len()).unwrap_or(1);
                let result = self.doc.field_result(&instr, page, pages);
                let at = self.caret.clone();
                let p = self.doc.insert_field(&at, &instr, &result);
                self.caret = p.clone();
                self.anchor = p;
                self.invalidate();
            }
            Cmd::SaveQuickPart => self.objects_dlg = Some(Dlg::SavePart { name: String::new() }),
            Cmd::ApplySaveQuickPart(name) => {
                let (a, b) = self.sel();
                let blocks = self.doc.selection_blocks(&a, &b);
                let mut root = rusty_document_writer::xml::Element::new("w:body").with_attr("xmlns:w", "http://schemas.openxmlformats.org/wordprocessingml/2006/main");
                rusty_document_writer::model::blocks_to_xml(&blocks, &mut root);
                // Pictures belong to this document's package: they aren't kept.
                let xml = root.to_xml();
                if let Some(dir) = parts_dir() {
                    let _ = std::fs::create_dir_all(&dir);
                    if let Err(e) = std::fs::write(dir.join(format!("{name}.xml")), xml) {
                        self.dialog = Dialog::Message(tr("Quick Parts").into(), e.to_string());
                    }
                }
            }
            Cmd::InsertQuickPart(name) => {
                let x = parts_dir().and_then(|d| std::fs::read(d.join(format!("{name}.xml"))).ok()).and_then(|b| rusty_document_writer::xml::parse(&b).ok());
                if let Some(x) = x {
                    let blocks: Vec<_> = rusty_document_writer::model::parse_blocks(&x.root)
                        .into_iter()
                        .filter(|b| !rusty_document_writer::model::block_to_xml(b).to_xml().contains("w:drawing"))
                        .collect();
                    self.checkpoint("paste");
                    let at = self.caret.clone();
                    let p = self.doc.insert_blocks(&at, blocks);
                    self.caret = edit::clamp(&self.doc, &p);
                    self.anchor = self.caret.clone();
                    self.invalidate();
                }
            }
            Cmd::DeleteQuickPart(name) => {
                if let Some(d) = parts_dir() {
                    let _ = std::fs::remove_file(d.join(format!("{name}.xml")));
                }
            }
            Cmd::SignatureLine => self.objects_dlg = Some(Dlg::Signature { signer: self.settings.user_name.clone(), title: String::new(), email: String::new() }),
            Cmd::ApplySignature(signer, title, email) => {
                self.checkpoint("object");
                let at = self.caret.clone();
                let p = self.doc.insert_signature_line(&at, &fonts, &signer, &title, &email);
                self.caret = p.clone();
                self.anchor = p;
                self.invalidate();
            }
            Cmd::TextFromFile => {
                if let Some(path) = rfd::FileDialog::new().add_filter(tr("All Word Documents"), &["docx", "docm", "dotx", "dotm", "doc", "odt", "rtf", "txt", "html", "htm"]).pick_file() {
                    match Document::import(&path) {
                        Ok((other, _)) => {
                            self.checkpoint("paste");
                            let at = self.caret.clone();
                            let p = self.doc.insert_file(&at, &other);
                            self.caret = edit::clamp(&self.doc, &p);
                            self.anchor = self.caret.clone();
                            self.invalidate();
                        }
                        Err(e) => self.dialog = Dialog::Message(tr("Couldn't open the document").into(), e),
                    }
                }
            }
            Cmd::InsertEquation(latex) => match latex {
                Some(l) => return Some(Cmd::ApplyEquation(None, l, true)),
                None => self.objects_dlg = Some(Dlg::Equation { target: None, latex: String::new(), display: true, preview: None }),
            },
            Cmd::ApplyEquation(target, latex, display) => {
                self.checkpoint("equation");
                match target {
                    Some((p, o)) => self.doc.set_equation(&p, o - MATH_OFF, Some(&latex)),
                    None => {
                        let at = self.caret.clone();
                        let p = self.doc.insert_equation(&at, &latex, display);
                        self.caret = edit::clamp(&self.doc, &p);
                        self.anchor = self.caret.clone();
                    }
                }
                self.invalidate();
            }
            Cmd::HeaderDesign(footer, design) => {
                self.checkpoint("header");
                if let Some(rid) = self.doc.set_header_design(footer, design) {
                    let story = Story::HeaderFooter(rid);
                    self.caret = edit::clamp(&self.doc, &Pos { story, path: vec![0], off: 0 });
                    self.anchor = self.caret.clone();
                }
                self.invalidate();
            }
            Cmd::EditHeader(footer) => {
                self.checkpoint("header");
                let rid = self.doc.header_to_edit(footer);
                let story = Story::HeaderFooter(rid);
                let n = edit::blocks_ref(&self.doc, &story).map(|b| edit::para_paths(b)).unwrap_or_default();
                let path = n.last().cloned().unwrap_or_else(|| vec![0]);
                self.caret = edit::clamp(&self.doc, &Pos { story, path, off: 0 });
                self.anchor = self.caret.clone();
                self.invalidate();
                self.scroll_to_caret = true;
            }
            Cmd::RemoveHeader(footer) => {
                self.checkpoint("header");
                self.doc.remove_header(footer);
                if matches!(self.caret.story, Story::HeaderFooter(_)) {
                    self.caret = edit::start_of_doc(&self.doc);
                    self.anchor = self.caret.clone();
                }
                self.invalidate();
            }
            // Home tab.
            Cmd::FormatPainter(sticky) => {
                if self.painter.is_some() {
                    self.painter = None;
                } else {
                    let rpr = self.current_rpr();
                    let ppr = edit::para(&self.doc, &self.caret).and_then(|p| p.ppr.clone()).map(|mut p| {
                        p.remove_child("w:sectPr");
                        p
                    });
                    self.painter = Some((rpr, ppr, sticky));
                }
            }
            Cmd::ApplyPainter => {
                if let Some((rpr, ppr, sticky)) = self.painter.clone() {
                    let (a, b) = if self.has_sel() {
                        self.sel()
                    } else {
                        match edit::para(&self.doc, &self.caret) {
                            Some(p) => {
                                let (s, e) = edit::word_at(p, self.caret.off);
                                (Pos { off: s, ..self.caret.clone() }, Pos { off: e, ..self.caret.clone() })
                            }
                            None => (self.caret.clone(), self.caret.clone()),
                        }
                    };
                    self.checkpoint("format");
                    let r = rpr.clone();
                    edit::format_runs(&mut self.doc, &a, &b, &move |x| {
                        x.children = r.as_ref().map(|r| r.children.clone()).unwrap_or_default();
                    });
                    // A whole paragraph (or more) also takes the paragraph formatting.
                    if a.path != b.path || (a.off == 0 && b.off >= edit::para_len(&self.doc, &a.story, &a.path)) {
                        let p = ppr.clone();
                        edit::format_paras(&mut self.doc, &a, &b, &move |x| {
                            let keep: Vec<rusty_document_writer::xml::Element> = x.elements().filter(|e| e.name == "w:sectPr").cloned().collect();
                            x.children = p.as_ref().map(|p| p.children.clone()).unwrap_or_default();
                            for k in keep {
                                x.set_child(k, rusty_document_writer::props::PPR_ORDER);
                            }
                        });
                    }
                    if !sticky {
                        self.painter = None;
                    }
                    self.invalidate();
                }
            }
            Cmd::SortDialog => self.objects_dlg = Some(Dlg::Sort { by: SortBy::Text, descending: false, column: 0, header: true }),
            Cmd::ApplySort(by, desc, column, header) => {
                let (a, b) = self.sel();
                let (a, b) = if a.path == b.path && a.path.len() == 1 {
                    // A single paragraph: sort it and the paragraphs that follow it up to the next empty one.
                    let mut end = a.path[0];
                    while end + 1 < self.doc.body.len() && matches!(&self.doc.body[end + 1], rusty_document_writer::model::Block::Paragraph(p) if !p.plain_text().trim().is_empty()) {
                        end += 1;
                    }
                    let mut start = a.path[0];
                    while start > 0 && matches!(&self.doc.body[start - 1], rusty_document_writer::model::Block::Paragraph(p) if !p.plain_text().trim().is_empty()) {
                        start -= 1;
                    }
                    (Pos::body(vec![start], 0), Pos::body(vec![end], 0))
                } else {
                    (a, b)
                };
                self.checkpoint("sort");
                if !self.doc.sort(&a, &b, by, desc, column, header) {
                    self.dialog = Dialog::Message(tr("Sort").into(), tr("Select the paragraphs (or put the cursor in the table) to sort.").into());
                }
                self.caret = edit::clamp(&self.doc, &self.caret);
                self.anchor = self.caret.clone();
                self.invalidate();
            }
            other => return Some(other),
        }
        None
    }
}

