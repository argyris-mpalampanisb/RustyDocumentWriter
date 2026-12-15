//! Title bar, tab strip, ribbon and status bar — dark ribbon theme.

use super::icons::{self, Icon};
use super::theme::{self, *};
use super::{tf, tr, App, Cmd, Tab};
use egui::{pos2, vec2, Align2, Popup, Color32, CornerRadius, CursorIcon, Id, Rect, Response, Sense, Stroke, StrokeKind, Ui};
use rusty_document_writer::props::Align;

const TITLE_H: f32 = 40.0;
const TABS_H: f32 = 32.0;
const CONTENT_H: f32 = 76.0;
const LABEL_H: f32 = 18.0;
pub const STATUS_H: f32 = 26.0;

// ---------------------------------------------------------------------------
// Widgets

fn paint_bg(ui: &Ui, r: &Response, rect: Rect, checked: bool, enabled: bool) {
    let p = ui.painter();
    if !enabled {
        return;
    }
    if r.is_pointer_button_down_on() {
        p.rect_filled(rect, 4.0, pal().pressed);
    } else if r.hovered() {
        p.rect_filled(rect, 4.0, pal().hover);
    } else if checked {
        p.rect_filled(rect, 4.0, pal().checked);
    }
    if checked {
        p.rect_stroke(rect, 4.0, Stroke::new(1.0, pal().border()), StrokeKind::Inside);
    }
}

fn chevron(ui: &Ui, center: egui::Pos2, color: Color32) {
    let p = ui.painter();
    p.add(egui::Shape::line(vec![center + vec2(-3.0, -1.5), center + vec2(0.0, 1.5), center + vec2(3.0, -1.5)], Stroke::new(1.1, color)));
}

fn text_width(ui: &Ui, text: &str, size: f32) -> f32 {
    ui.painter().layout_no_wrap(text.to_string(), theme::ui_font(size), pal().text).size().x
}

/// Large ribbon button: 32px icon above a (possibly two-line) label.
pub fn big(ui: &mut Ui, icon: Icon, label: &str, dropdown: bool, enabled: bool) -> Response {
    big_c(ui, icon, label, dropdown, enabled, false)
}

/// Large ribbon button that can show as checked (the current view, a toggle that's on).
pub fn big_c(ui: &mut Ui, icon: Icon, label: &str, dropdown: bool, enabled: bool, checked: bool) -> Response {
    // In a compact group a one-line label wraps onto two lines when that makes the button narrower.
    let wrapped = if compact() { Some(wrap_label(ui, tr(label))) } else { None };
    let label = wrapped.as_deref().unwrap_or(tr(label));
    let lines: Vec<&str> = label.split('\n').collect();
    let tw = lines.iter().map(|l| text_width(ui, l, 12.0)).fold(0.0, f32::max);
    let w = (tw + 10.0).max(46.0);
    let (rect, r) = ui.allocate_exact_size(vec2(w, CONTENT_H), Sense::click());
    paint_bg(ui, &r, rect, checked, enabled);
    let fg = if enabled { pal().icon } else { pal().text_disabled };
    let ir = Rect::from_center_size(pos2(rect.center().x, rect.top() + 22.0), vec2(30.0, 30.0));
    icons::paint(ui.painter(), icon, ir, fg);
    let tc = if enabled { pal().text } else { pal().text_disabled };
    let mut y = rect.top() + 46.0;
    for (i, l) in lines.iter().enumerate() {
        let last = i + 1 == lines.len();
        let extra = if dropdown && last && lines.len() > 1 { 7.0 } else { 0.0 };
        ui.painter().text(pos2(rect.center().x - extra, y), Align2::CENTER_CENTER, *l, theme::ui_font(12.0), tc);
        if dropdown && last && lines.len() > 1 {
            let lw = text_width(ui, l, 12.0);
            chevron(ui, pos2(rect.center().x + lw / 2.0, y + 1.0), tc);
        }
        y += 15.0;
    }
    if dropdown && lines.len() == 1 {
        chevron(ui, pos2(rect.center().x, y + 1.0), tc);
    }
    if enabled { r.on_hover_text(label.replace('\n', " ")) } else { r }
}

/// Small ribbon button: 16px icon + label (stacked three per column).
pub fn small(ui: &mut Ui, icon: Icon, label: &str, dropdown: bool, enabled: bool) -> Response {
    small_c(ui, icon, label, dropdown, enabled, false)
}

/// Small ribbon button that can show as checked.
pub fn small_c(ui: &mut Ui, icon: Icon, label: &str, dropdown: bool, enabled: bool, checked: bool) -> Response {
    let label = tr(label);
    // In a compact group only the icon is shown; the label becomes the tooltip.
    let icon_only = compact();
    let tw = if icon_only { 0.0 } else { text_width(ui, label, 12.5) };
    let w = if icon_only { 26.0 + if dropdown { 10.0 } else { 0.0 } } else { 28.0 + tw + if dropdown { 14.0 } else { 6.0 } };
    let (rect, r) = ui.allocate_exact_size(vec2(w, 24.0), Sense::click());
    paint_bg(ui, &r, rect, checked, enabled);
    let fg = if enabled { pal().icon } else { pal().text_disabled };
    icons::paint(ui.painter(), icon, Rect::from_center_size(pos2(rect.left() + 13.0, rect.center().y), vec2(16.0, 16.0)), fg);
    let tc = if enabled { pal().text } else { pal().text_disabled };
    if !icon_only {
        ui.painter().text(pos2(rect.left() + 26.0, rect.center().y), Align2::LEFT_CENTER, label, theme::ui_font(12.5), tc);
    }
    if dropdown {
        chevron(ui, pos2(rect.right() - if icon_only { 6.0 } else { 8.0 }, rect.center().y), tc);
    }
    if icon_only && enabled { r.on_hover_text(label) } else { r }
}

/// Square icon-only button with tooltip (formatting buttons).
pub fn icon_btn(ui: &mut Ui, icon: Icon, tip: &str, checked: bool, dropdown: bool) -> Response {
    let w = if dropdown { 36.0 } else { 26.0 };
    let (rect, r) = ui.allocate_exact_size(vec2(w, 24.0), Sense::click());
    paint_bg(ui, &r, rect, checked, true);
    let ir = Rect::from_center_size(pos2(rect.left() + 13.0, rect.center().y), vec2(16.0, 16.0));
    icons::paint(ui.painter(), icon, ir, pal().icon);
    if dropdown {
        chevron(ui, pos2(rect.right() - 6.0, rect.center().y), pal().icon);
    }
    r.on_hover_text(tr(tip))
}

pub(super) fn group_pub(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    group(ui, label, add)
}

// ---------------------------------------------------------------------------
// Shrinking (Word-style): when a tab doesn't fit, groups are reduced from the right, first to a
// compact form (small buttons lose their labels, one-line big labels wrap), then to a single
// dropdown button that opens the whole group in a popup. Widths are measured as groups are drawn
// and planned from the previous frames' measurements.

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Fit {
    Full,
    Compact,
    Collapsed,
}

#[derive(Default)]
struct Shrink {
    /// Measured widths (tab, translated group label, fit) → px, including the separator.
    widths: std::collections::HashMap<(Tab, String, Fit), f32>,
    /// Group labels in drawing order, per tab (from the last frame).
    order: std::collections::HashMap<Tab, Vec<String>>,
    // This frame:
    tab: Option<Tab>,
    fits: std::collections::HashMap<String, Fit>,
    drawn: Vec<String>,
    /// Width left over in the ribbon, handed to galleries.
    spare: f32,
    /// The group being drawn is compact / is inside a collapsed group's popup.
    compact: bool,
    in_popup: bool,
    /// Gallery width above its minimum in the group being drawn (not part of its measured width).
    extra: f32,
    /// The collapsed group whose popup is open, and whether it was drawn this frame.
    open: Option<(Tab, String)>,
    open_drawn: bool,
    /// A measurement changed: plan again next frame.
    changed: bool,
    /// Even fully reduced the tab doesn't fit: the ribbon scrolls sideways.
    overflow: bool,
}

thread_local! {
    static SHRINK: std::cell::RefCell<Shrink> = std::cell::RefCell::new(Shrink::default());
}

fn shrink<R>(f: impl FnOnce(&mut Shrink) -> R) -> R {
    SHRINK.with(|s| f(&mut s.borrow_mut()))
}

/// Small buttons in a compact group show only their icon.
fn compact() -> bool {
    shrink(|s| s.compact)
}

impl Shrink {
    fn width(&self, tab: Tab, label: &str, fit: Fit) -> Option<f32> {
        self.widths.get(&(tab, label.to_string(), fit)).copied()
    }

    /// Choose a fit for every group of `tab` so the tab fits in `avail` px.
    fn plan(&mut self, tab: Tab, avail: f32) {
        self.tab = Some(tab);
        self.fits.clear();
        self.drawn.clear();
        self.spare = 0.0;
        self.open_drawn = false;
        self.changed = false;
        self.overflow = false;
        let order = self.order.get(&tab).cloned().unwrap_or_default();
        let full: Option<Vec<f32>> = order.iter().map(|l| self.width(tab, l, Fit::Full)).collect();
        let Some(full) = full else { return }; // first time: draw everything full and measure it
        let mut w = full.clone();
        let mut total: f32 = w.iter().sum();
        // Pass 1: compact, from the right.
        for i in (0..order.len()).rev() {
            if total <= avail {
                break;
            }
            // Not measured compact yet: guess, the next frame corrects it.
            let c = self.width(tab, &order[i], Fit::Compact).unwrap_or(full[i] * 0.75);
            if c < w[i] - 0.5 {
                total -= w[i] - c;
                w[i] = c;
                self.fits.insert(order[i].clone(), Fit::Compact);
            }
        }
        // Pass 2: collapse to one button, from the right (keep at least the first group).
        for i in (1..order.len()).rev() {
            if total <= avail {
                break;
            }
            let c = self.width(tab, &order[i], Fit::Collapsed).unwrap_or(70.0);
            if c < w[i] {
                total -= w[i] - c;
                w[i] = c;
                self.fits.insert(order[i].clone(), Fit::Collapsed);
            }
        }
        // Pass 3: collapsing a wide group can leave room; give it back, from the left.
        for i in 0..order.len() {
            for fit in [Fit::Full, Fit::Compact] {
                let Some(c) = self.width(tab, &order[i], fit) else { continue };
                let cur = self.fits.get(&order[i]).copied().unwrap_or(Fit::Full);
                if cur == fit {
                    break;
                }
                if c > w[i] && total + c - w[i] <= avail {
                    total += c - w[i];
                    w[i] = c;
                    self.fits.insert(order[i].clone(), fit);
                    break;
                }
            }
        }
        self.spare = (avail - total).max(0.0);
        self.overflow = total > avail + 0.5;
    }

    fn record(&mut self, label: &str, fit: Fit, w: f32) {
        let Some(tab) = self.tab else { return };
        let old = self.widths.insert((tab, label.to_string(), fit), w);
        if old.is_none_or(|o| (o - w).abs() > 0.5) {
            self.changed = true;
        }
        self.drawn.push(label.to_string());
    }

    /// After the tab is drawn: keep the group order, close a popup whose group is gone.
    fn finish(&mut self, ctx: &egui::Context, command_issued: bool) {
        let Some(tab) = self.tab else { return };
        if self.order.get(&tab) != Some(&self.drawn) {
            self.order.insert(tab, std::mem::take(&mut self.drawn));
            self.changed = true;
        }
        if (!self.open_drawn || command_issued) && self.open.take().is_some() {
            ctx.request_repaint();
        }
        if self.changed {
            ctx.request_repaint();
        }
    }
}

/// How many gallery tiles to show: `min` always, more while the ribbon has room (all of them in a popup).
fn gallery_count(tile_w: f32, min: usize, max: usize) -> usize {
    shrink(|s| {
        let n = if s.in_popup { max.min(6) } else { (min + (s.spare / tile_w) as usize).min(max) };
        s.spare -= (n - min) as f32 * tile_w;
        s.extra += (n - min) as f32 * tile_w;
        n.max(min)
    })
}

/// The icon a collapsed group shows (by its English label).
fn group_icon(label: &str) -> Icon {
    match label {
        "Clipboard" => Icon::Paste,
        "Font" => Icon::FontColor,
        "Paragraph" => Icon::AlignLeft,
        "Styles" => Icon::Effects,
        "Editing" => Icon::Find,
        "Voice" | "Speech" => Icon::ReadAloud,
        "Pages" => Icon::CoverPage,
        "Tables" => Icon::Table,
        "Illustrations" => Icon::Pictures,
        "Links" => Icon::Link,
        "Comments" => Icon::Comment,
        "Header & Footer" => Icon::Header,
        "Text" => Icon::TextBox,
        "Symbols" => Icon::Symbol,
        "Document Formatting" => Icon::Themes,
        "Page Background" => Icon::PageColor,
        "Page Setup" => Icon::Margins,
        "Arrange" => Icon::Position,
        "Table of Contents" => Icon::Toc,
        "Footnotes" => Icon::Footnote,
        "Citations & Bibliography" => Icon::Citation,
        "Captions" => Icon::Caption,
        "Index" => Icon::Index,
        "Table of Authorities" => Icon::MarkCitation,
        "Create" => Icon::Envelopes,
        "Start Mail Merge" => Icon::StartMerge,
        "Write & Insert Fields" => Icon::MergeField,
        "Preview Results" => Icon::Preview,
        "Finish" => Icon::FinishMerge,
        "Proofing" => Icon::Spelling,
        "Accessibility" => Icon::Accessibility,
        "Language" => Icon::Language,
        "Tracking" => Icon::TrackChanges,
        "Changes" => Icon::Accept,
        "Compare" => Icon::Compare,
        "Protect" => Icon::Protect,
        "Views" => Icon::PrintLayout,
        "Dark Mode" => Icon::DarkMode,
        "Show" => Icon::Ruler,
        "Zoom" => Icon::Zoom,
        "Window" => Icon::NewWindow,
        "Macros" => Icon::Macros,
        "Help" => Icon::Help,
        "Outline Tools" => Icon::Outline,
        _ => Icon::Generic,
    }
}

fn group(ui: &mut Ui, label_en: &str, add: impl FnOnce(&mut Ui)) {
    let label = tr(label_en);
    let fit = shrink(|s| s.fits.get(label).copied().unwrap_or(Fit::Full));
    let start = ui.cursor().left();
    let top = ui.cursor().top();
    if fit == Fit::Collapsed {
        collapsed_group(ui, label_en, label, add);
    } else {
        shrink(|s| {
            s.compact = fit == Fit::Compact;
            s.extra = 0.0;
        });
        full_group(ui, label, add);
    }
    let w = ui.cursor().left() - start;
    // Where the group is, for the guided tour (Help ▸ Show Training).
    if !shrink(|s| s.in_popup) {
        let r = Rect::from_min_size(egui::pos2(start, top), vec2(w.max(1.0), CONTENT_H + LABEL_H));
        super::help::record_group_rect(ui.ctx(), label_en, r);
    }
    shrink(|s| {
        s.compact = false;
        let extra = std::mem::take(&mut s.extra);
        s.record(label, fit, w - extra);
    });
}

/// A group reduced to one big button; clicking it shows the whole group in a popup.
fn collapsed_group(ui: &mut Ui, label_en: &str, label: &str, add: impl FnOnce(&mut Ui)) {
    let tab = shrink(|s| s.tab);
    let key = tab.map(|t| (t, label.to_string()));
    let is_open = shrink(|s| key.is_some() && s.open == key);
    let r = ui.vertical(|ui| {
        let lines = wrap_label(ui, label);
        big_c(ui, group_icon(label_en), &lines, true, true, is_open)
    });
    let resp = r.inner;
    let rect = r.response.rect;
    if resp.clicked() {
        shrink(|s| s.open = if is_open { None } else { key.clone() });
    }
    let open_now = shrink(|s| key.is_some() && s.open == key);
    if open_now {
        let ctx = ui.ctx().clone();
        let mut open = true;
        let shown = Popup::new(Id::NULL.with(("ribbon-collapsed", label)), ctx.clone(), egui::PopupAnchor::from(&resp), ui.layer_id())
            .kind(egui::PopupKind::Popup)
            .open_bool(&mut open)
            .close_behavior(egui::PopupCloseBehavior::IgnoreClicks)
            .gap(4.0)
            .show(|ui| {
                ui.set_min_height(CONTENT_H + LABEL_H);
                shrink(|s| s.in_popup = true);
                ui.horizontal_top(|ui| {
                    full_group_body(ui, label, add);
                });
                shrink(|s| s.in_popup = false);
            });
        // Close on a click on the window itself (not in this popup, nor in a menu opened from it).
        // (ctx.layer_id_at must not be called inside ctx.input: both lock the context.)
        let click = ctx.input(|i| if i.pointer.any_click() { i.pointer.interact_pos() } else { None });
        let outside = click.is_some_and(|p| ctx.layer_id_at(p).is_none_or(|l| l.order != egui::Order::Foreground && l.order != egui::Order::Tooltip));
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if !open || esc || (outside && !resp.clicked()) || shown.is_none() {
            shrink(|s| s.open = None);
        } else {
            shrink(|s| s.open_drawn = true);
        }
    }
    separator(ui, rect);
}

/// A one-line label split over two lines at its middle space (for compact and collapsed buttons).
fn wrap_label(ui: &Ui, label: &str) -> String {
    if label.contains('\n') || !label.contains(' ') {
        return label.to_string();
    }
    let mid = label.len() / 2;
    let best = label.match_indices(' ').map(|(i, _)| i).min_by_key(|i| i.abs_diff(mid)).unwrap();
    let two = format!("{}\n{}", &label[..best], &label[best + 1..]);
    let w1 = text_width(ui, label, 12.0);
    let w2 = two.split('\n').map(|l| text_width(ui, l, 12.0)).fold(0.0, f32::max);
    if w2 < w1 - 4.0 { two } else { label.to_string() }
}

/// A group's content with its label underneath (in the ribbon, or in a collapsed group's popup).
fn full_group_body(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) -> Rect {
    ui.vertical(|ui| {
        let inner = ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = vec2(2.0, 1.0);
            ui.set_min_height(CONTENT_H);
            add(ui);
        });
        let w = inner.response.rect.width().max(text_width(ui, label, 11.5) + 8.0);
        let (lr, _) = ui.allocate_exact_size(vec2(w, LABEL_H), Sense::hover());
        ui.painter().text(lr.center(), Align2::CENTER_CENTER, label, theme::ui_font(11.5), pal().text_dim);
    })
    .response
    .rect
}

fn full_group(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    let rect = full_group_body(ui, label, add);
    separator(ui, rect);
}

/// The vertical line after a group.
fn separator(ui: &mut Ui, rect: Rect) {
    ui.add_space(5.0);
    let x = ui.cursor().left();
    ui.painter().vline(x, (rect.top() + 4.0)..=(rect.bottom() - 4.0), Stroke::new(1.0, pal().sep));
    ui.add_space(6.0);
}

fn column(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(1.0, 1.0);
        ui.add_space(1.0);
        add(ui);
    });
}

fn popup(resp: &Response, add: impl FnOnce(&mut Ui)) {
    egui::Popup::from_toggle_button_response(resp).show(|ui| {
        ui.set_min_width(160.0);
        add(ui);
    });
}

pub(super) fn menu_item(ui: &mut Ui, text: &str) -> bool {
    // As wide as the menu's content (the available width would stretch the popup).
    ui.add(egui::Button::new(tr(text)).frame(false).min_size(vec2(ui.min_rect().width().max(150.0), 24.0))).clicked()
}

// ---------------------------------------------------------------------------
// Title bar

fn window_button(ui: &mut Ui, rect: Rect, glyph: &str, fallback: &str, close: bool, icon_font: bool) -> Response {
    let r = ui.interact(rect, Id::NULL.with(("winbtn", glyph)), Sense::click());
    if r.hovered() {
        ui.painter().rect_filled(rect, 0.0, if close { Color32::from_rgb(0xC4, 0x2B, 0x1C) } else { pal().hover });
    }
    if icon_font {
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, glyph, theme::icon_font(10.0), pal().text);
    } else {
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, fallback, theme::ui_font(14.0), pal().text);
    }
    r
}

fn qat_button(ui: &mut Ui, x: f32, rect_y: f32, glyph: &str, fallback: Icon, enabled: bool, icon_font: bool, tip: &str) -> (Response, f32) {
    let rect = Rect::from_min_size(pos2(x, rect_y), vec2(30.0, 30.0));
    let r = ui.interact(rect, Id::NULL.with(("qat", glyph)), Sense::click());
    if r.hovered() && enabled {
        ui.painter().rect_filled(rect, 4.0, pal().hover);
    }
    let c = if enabled { pal().text } else { pal().text_disabled };
    if icon_font {
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, glyph, theme::icon_font(15.0), c);
    } else {
        icons::paint(ui.painter(), fallback, rect.shrink(7.0), c);
    }
    (r.on_hover_text(tr(tip)), x + 30.0)
}

pub fn window_chrome(app: &mut App, ui: &mut Ui, title: &str, cmds: &mut Vec<Cmd>) {
    let full = ui.max_rect();
    let (bar, bar_resp) = ui.allocate_exact_size(vec2(full.width(), TITLE_H), Sense::click_and_drag());
    let ctx = ui.ctx().clone();
    if bar_resp.drag_started() {
        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    if bar_resp.double_clicked() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
    }
    let p = ui.painter().clone();
    p.rect_filled(bar, 0.0, pal().bg);
    // App logo: a stylised "R" page.
    let logo = Rect::from_min_size(pos2(bar.left() + 14.0, bar.center().y - 9.0), vec2(18.0, 18.0));
    p.rect_filled(logo, 3.0, Color32::from_rgb(0x6B, 0x4F, 0xD8));
    p.rect_filled(Rect::from_min_max(pos2(logo.center().x, logo.top()), logo.right_bottom()), CornerRadius { nw: 0, ne: 3, sw: 0, se: 3 }, Color32::from_rgb(0x8E, 0x74, 0xF0));
    p.text(logo.center(), Align2::CENTER_CENTER, "R", theme::bold_font(12.0), Color32::WHITE);

    let mut x = logo.right() + 14.0;
    p.text(pos2(x, bar.center().y), Align2::LEFT_CENTER, tr("AutoSave"), theme::ui_font(13.0), pal().text);
    x += text_width(ui, tr("AutoSave"), 13.0) + 8.0;
    // AutoSave switch: saves the document to its own file a few seconds after each change.
    let tr = Rect::from_min_size(pos2(x, bar.center().y - 10.0), vec2(40.0, 20.0));
    let on = app.settings.autosave;
    let tip = if !on {
        super::tr("AutoSave is off. Turn it on to save your changes to the file automatically, a few seconds after you stop typing.").to_string()
    } else if app.can_autosave() {
        super::tf("AutoSave is on: changes are saved to “{}” automatically.", &[&app.doc_title()])
    } else {
        super::tr("AutoSave is on: save the document once (Ctrl+S) and it is saved automatically from then on.").to_string()
    };
    let resp = ui.interact(tr, Id::NULL.with("autosave"), Sense::click()).on_hover_text(tip);
    if on {
        p.rect_filled(tr, 10.0, pal().accent);
        p.circle_filled(pos2(tr.right() - 10.0, tr.center().y), 6.0, Color32::WHITE);
    } else {
        p.rect_stroke(tr, 10.0, Stroke::new(1.0, if resp.hovered() { pal().accent } else { pal().text }), StrokeKind::Inside);
        p.circle_filled(pos2(tr.left() + 10.0, tr.center().y), 6.0, pal().text);
    }
    if resp.clicked() {
        cmds.push(Cmd::ToggleAutoSave);
    }
    x = tr.right() + 10.0;
    let y = bar.center().y - 15.0;
    let icf = app.icon_font;
    let (r, nx) = qat_button(ui, x, y, "\u{E74E}", Icon::Generic, true, icf, "Save (Ctrl+S)");
    if r.clicked() {
        cmds.push(Cmd::Save);
    }
    let (r, nx) = qat_button(ui, nx, y, "\u{E7A7}", Icon::Prev, app.can_undo(), icf, "Undo (Ctrl+Z)");
    if r.clicked() {
        cmds.push(Cmd::Undo);
    }
    chevron(ui, pos2(nx + 2.0, bar.center().y), pal().text_disabled);
    let (r, nx) = qat_button(ui, nx + 8.0, y, "\u{E7A6}", Icon::Next, app.can_redo(), icf, "Redo (Ctrl+Y)");
    if r.clicked() {
        cmds.push(Cmd::Redo);
    }
    chevron(ui, pos2(nx + 10.0, bar.center().y), pal().text);
    let title_x = nx + 34.0;
    p.text(pos2(title_x, bar.center().y), Align2::LEFT_CENTER, title, theme::ui_font(13.0), pal().text);

    // Search box (centred) — opens Find & Replace.
    let sw = (full.width() * 0.22).clamp(200.0, 430.0);
    let sx = (full.center().x - sw / 2.0).max(title_x + text_width(ui, title, 13.0) + 20.0);
    let sr = Rect::from_min_size(pos2(sx, bar.center().y - 15.0), vec2(sw, 30.0));
    if sr.right() < full.right() - 160.0 {
        let resp = ui.interact(sr, Id::NULL.with("searchbox"), Sense::click());
        p.rect_filled(sr, 6.0, pal().field);
        p.rect_stroke(sr, 6.0, Stroke::new(1.0, if resp.hovered() { pal().border() } else { pal().sep }), StrokeKind::Inside);
        if icf {
            p.text(pos2(sr.left() + 18.0, sr.center().y), Align2::CENTER_CENTER, "\u{E721}", theme::icon_font(13.0), pal().text_dim);
        } else {
            icons::paint(&p, Icon::Find, Rect::from_center_size(pos2(sr.left() + 18.0, sr.center().y), vec2(14.0, 14.0)), pal().text_dim);
        }
        p.text(pos2(sr.left() + 36.0, sr.center().y), Align2::LEFT_CENTER, super::tr("Search"), theme::ui_font(13.0), pal().text_dim);
        if resp.clicked() {
            cmds.push(Cmd::Find);
        }
    }

    // Window buttons.
    let bw = 46.0;
    let close = Rect::from_min_size(pos2(bar.right() - bw, bar.top()), vec2(bw, TITLE_H));
    let maxr = close.translate(vec2(-bw, 0.0));
    let minr = maxr.translate(vec2(-bw, 0.0));
    if window_button(ui, minr, "\u{E921}", "–", false, icf).clicked() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
    }
    if window_button(ui, maxr, if maximized { "\u{E923}" } else { "\u{E922}" }, "□", false, icf).clicked() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
    }
    if window_button(ui, close, "\u{E8BB}", "✕", true, icf).clicked() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

/// Resize handles for the undecorated window.
pub fn resize_edges(ctx: &egui::Context) {
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    let screen = ctx.content_rect();
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else { return };
    let m = 5.0;
    let l = pos.x < screen.left() + m;
    let r = pos.x > screen.right() - m;
    let t = pos.y < screen.top() + m;
    let b = pos.y > screen.bottom() - m;
    use egui::viewport::ResizeDirection as D;
    let dir = match (l, r, t, b) {
        (true, _, true, _) => Some((D::NorthWest, CursorIcon::ResizeNorthWest)),
        (_, true, true, _) => Some((D::NorthEast, CursorIcon::ResizeNorthEast)),
        (true, _, _, true) => Some((D::SouthWest, CursorIcon::ResizeSouthWest)),
        (_, true, _, true) => Some((D::SouthEast, CursorIcon::ResizeSouthEast)),
        (true, ..) => Some((D::West, CursorIcon::ResizeWest)),
        (_, true, ..) => Some((D::East, CursorIcon::ResizeEast)),
        (_, _, true, _) => Some((D::North, CursorIcon::ResizeNorth)),
        (_, _, _, true) => Some((D::South, CursorIcon::ResizeSouth)),
        _ => None,
    };
    if let Some((d, c)) = dir {
        ctx.set_cursor_icon(c);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(d));
        }
    }
}

// ---------------------------------------------------------------------------
// Tabs

pub fn tabs_row(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    let full = ui.max_rect();
    let (row, _) = ui.allocate_exact_size(vec2(full.width(), TABS_H), Sense::hover());
    let p = ui.painter().clone();
    let tabs: Vec<Tab> = if app.view == super::views::ViewMode::Outline { std::iter::once(Tab::Outlining).chain(Tab::ALL).collect() } else { Tab::ALL.to_vec() };
    let tab_w = |label: &str, bold: bool| p.layout_no_wrap(tr(label).to_string(), if bold { theme::bold_font(13.5) } else { theme::ui_font(13.5) }, pal().text).size().x;
    // Narrow window: Share shows only its icon, then the tabs move closer, then the last tabs go into a "»" menu.
    let share_label = tr("Share");
    let share_full = text_width(ui, share_label, 13.0) + 44.0;
    let widths: Vec<f32> = std::iter::once(tab_w("File", false)).chain(tabs.iter().map(|t| tab_w(t.label(), app.tab == *t))).collect();
    let need = |pad: f32, gap: f32| widths.iter().map(|w| w + pad + gap).sum::<f32>();
    let room = |share_w: f32| row.width() - 6.0 - share_w - 12.0 - 8.0;
    let (share_icon, pad, gap) = if need(16.0, 4.0) <= room(share_full) {
        (false, 16.0, 4.0)
    } else if need(16.0, 4.0) <= room(34.0) {
        (true, 16.0, 4.0)
    } else {
        (true, 10.0, 1.0)
    };
    let share_w = if share_icon { 34.0 } else { share_full };
    let more_w = 28.0;
    // How many tabs (after File) fit; the rest go into the "»" menu.
    let mut shown = tabs.len();
    if need(pad, gap) > room(share_w) {
        let mut used = widths[0] + pad + gap + more_w;
        shown = 0;
        for w in &widths[1..] {
            if used + w + pad + gap > room(share_w) {
                break;
            }
            used += w + pad + gap;
            shown += 1;
        }
    }
    let mut x = row.left() + 6.0;
    let mut draw_tab = |ui: &mut Ui, label: &str, selected: bool| -> Response {
        let label = tr(label);
        let font = if selected { theme::bold_font(13.5) } else { theme::ui_font(13.5) };
        let w = p.layout_no_wrap(label.to_string(), font.clone(), pal().text).size().x + pad;
        let rect = Rect::from_min_size(pos2(x, row.top() + 2.0), vec2(w, TABS_H - 4.0));
        x += w + gap;
        let r = ui.interact(rect, Id::NULL.with(("tab", label)), Sense::click());
        if r.hovered() && !selected {
            p.rect_filled(rect, 4.0, pal().hover);
        }
        p.text(rect.center(), Align2::CENTER_CENTER, label, font, pal().text);
        if selected {
            let tw = p.layout_no_wrap(label.to_string(), theme::bold_font(13.5), pal().text).size().x;
            p.rect_filled(Rect::from_center_size(pos2(rect.center().x, rect.bottom() - 2.0), vec2(tw, 2.5)), 1.0, pal().text);
        }
        r
    };
    if draw_tab(ui, "File", false).clicked() {
        app.backstage = true;
    }
    let collapsed = app.settings.ribbon_collapsed;
    let select = |app: &mut App, t: Tab, r: &Response, cmds: &mut Vec<Cmd>| {
        if r.double_clicked() {
            // Word: double-clicking a tab collapses or pins the ribbon.
            cmds.push(Cmd::ToggleRibbon);
        } else if r.clicked() {
            if collapsed {
                app.ribbon_peek = !(app.ribbon_peek && app.tab == t);
            }
            app.tab = t;
        }
    };
    for &t in &tabs[..shown] {
        // While collapsed, the selected tab is only underlined when its ribbon is showing.
        let r = draw_tab(ui, t.label(), app.tab == t && (!collapsed || app.ribbon_peek));
        select(app, t, &r, cmds);
    }
    if shown < tabs.len() {
        let rest = &tabs[shown..];
        let rect = Rect::from_min_size(pos2(x, row.top() + 2.0), vec2(more_w, TABS_H - 4.0));
        let r = ui.interact(rect, Id::NULL.with("tabs-more"), Sense::click());
        let hidden_selected = rest.contains(&app.tab);
        if r.hovered() || hidden_selected {
            p.rect_filled(rect, 4.0, if r.hovered() { pal().hover } else { pal().checked });
        }
        p.text(rect.center(), Align2::CENTER_CENTER, "»", theme::ui_font(15.0), pal().text);
        let r = r.on_hover_text(tr("More tabs"));
        Popup::from_toggle_button_response(&r).show(|ui| {
            ui.set_min_width(160.0);
            for &t in rest {
                let label = format!("{}  {}", if app.tab == t { "✔" } else { "   " }, tr(t.label()));
                if ui.add(egui::Button::new(label).frame(false).min_size(vec2(ui.min_rect().width().max(150.0), 24.0))).clicked() {
                    if collapsed {
                        app.ribbon_peek = true;
                    }
                    app.tab = t;
                }
            }
        });
    }
    // "Share" button: saves a copy (no cloud integration).
    let sr = Rect::from_min_size(pos2(row.right() - share_w - 12.0, row.top() + 3.0), vec2(share_w, TABS_H - 6.0));
    let r = ui.interact(sr, Id::NULL.with("share"), Sense::click());
    p.rect_filled(sr, 4.0, if r.hovered() { pal().accent.lerp_to_gamma(Color32::WHITE, 0.12) } else { pal().accent });
    let ic = if share_icon { sr.center() } else { pos2(sr.left() + 15.0, sr.center().y) };
    icons::paint(&p, Icon::Share, Rect::from_center_size(ic, vec2(14.0, 14.0)), Color32::WHITE);
    if !share_icon {
        p.text(pos2(sr.left() + 28.0, sr.center().y), Align2::LEFT_CENTER, share_label, theme::ui_font(13.0), Color32::WHITE);
    }
    if r.on_hover_text(tr("Save a copy to share")).clicked() {
        cmds.push(Cmd::SaveAs);
    }
}

// ---------------------------------------------------------------------------
// Ribbon

pub fn ribbon(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    let full = ui.max_rect();
    let h = CONTENT_H + LABEL_H + 10.0;
    let (outer, _) = ui.allocate_exact_size(vec2(full.width(), h + 8.0), Sense::hover());
    let panel = Rect::from_min_max(pos2(outer.left() + 10.0, outer.top() + 2.0), pos2(outer.right() - 10.0, outer.bottom() - 6.0));
    ui.painter().rect_filled(panel, 8.0, pal().ribbon);
    let inner = panel.shrink2(vec2(10.0, 4.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Min)));
    child.set_clip_rect(panel);
    // Leave room for the collapse button in the bottom-right corner.
    shrink(|s| s.plan(app.tab, inner.width() - 22.0));
    let n_cmds = cmds.len();
    if shrink(|s| s.overflow) {
        // Very narrow window: even with every group reduced the tab is too wide, so it scrolls.
        let view = Rect::from_min_size(inner.min, vec2(inner.width() - 22.0, inner.height()));
        let mut area = ui.new_child(egui::UiBuilder::new().max_rect(view).layout(egui::Layout::left_to_right(egui::Align::Min)));
        area.set_clip_rect(view);
        // The mouse wheel scrolls it sideways (no Shift needed).
        area.style_mut().always_scroll_the_only_direction = true;
        egui::ScrollArea::horizontal().id_salt("ribbon-scroll").auto_shrink([false, false]).show(&mut area, |ui| {
            ui.horizontal_top(|ui| tab_content(app, ui, cmds));
        });
    } else {
        tab_content(app, &mut child, cmds);
    }
    shrink(|s| s.finish(ui.ctx(), cmds.len() > n_cmds));
    // Collapse / pin button.
    let pin = Rect::from_center_size(pos2(panel.right() - 14.0, panel.bottom() - 12.0), vec2(20.0, 16.0));
    let r = ui.interact(pin, Id::NULL.with("ribbon-pin"), Sense::click());
    if r.hovered() {
        ui.painter().rect_filled(pin, 3.0, pal().hover);
    }
    let c = pin.center();
    if app.settings.ribbon_collapsed {
        // A pin: keep the ribbon open.
        let p = ui.painter();
        p.circle_stroke(c + vec2(0.0, -2.0), 3.0, Stroke::new(1.2, pal().text_dim));
        p.line_segment([c + vec2(0.0, 1.0), c + vec2(0.0, 6.0)], Stroke::new(1.2, pal().text_dim));
    } else {
        // An up-chevron: collapse.
        let s = Stroke::new(1.3, pal().text_dim);
        ui.painter().line_segment([c + vec2(-4.0, 2.0), c + vec2(0.0, -2.0)], s);
        ui.painter().line_segment([c + vec2(0.0, -2.0), c + vec2(4.0, 2.0)], s);
    }
    let tip = tr(if app.settings.ribbon_collapsed { "Keep the ribbon open (Ctrl+F1)" } else { "Collapse the ribbon (Ctrl+F1)" });
    if r.on_hover_text(tip).clicked() {
        cmds.push(Cmd::ToggleRibbon);
    }
}

/// The groups of the selected tab.
fn tab_content(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    match app.tab {
        Tab::Home => home(app, ui, cmds),
        Tab::Insert => insert(app, ui, cmds),
        Tab::Design => design(app, ui, cmds),
        Tab::Layout => layout_tab(app, ui, cmds),
        Tab::References => references(app, ui, cmds),
        Tab::Mailings => super::mailings_ui::mailings_tab(app, ui, cmds),
        Tab::Outlining => super::views::outlining_tab(app, ui, cmds),
        Tab::Review => review(app, ui, cmds),
        Tab::View => view(app, ui, cmds),
        Tab::Help => help(ui, cmds),
    }
}

/// Height of the status bar, or 0 when it's hidden.
pub fn status_h(app: &App) -> f32 {
    if app.settings.show_status_bar { STATUS_H } else { 0.0 }
}

const THEME_COLORS: [[&str; 10]; 1] = [["FFFFFF", "000000", "E8E8E8", "0E2841", "156082", "E97132", "196B24", "0F9ED5", "A02B93", "4EA72E"]];
const STD_COLORS: [&str; 10] = ["C00000", "FF0000", "FFC000", "FFFF00", "92D050", "00B050", "00B0F0", "0070C0", "002060", "7030A0"];

pub(super) fn color_grid(ui: &mut Ui, automatic: &str) -> Option<Option<String>> {
    let mut out = None;
    if menu_item(ui, automatic) {
        out = Some(None);
    }
    ui.label(egui::RichText::new(tr("Theme Colors")).small().color(pal().text_dim));
    for row in THEME_COLORS {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for hex in row {
                if swatch(ui, hex) {
                    out = Some(Some(hex.to_string()));
                }
            }
        });
    }
    // Tints of the theme colours.
    for t in [0.8f32, 0.6, 0.4] {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for hex in THEME_COLORS[0] {
                let c = rusty_document_writer::props::Color::from_hex(hex).unwrap().tint(1.0 - t * 0.5);
                if swatch(ui, &c.to_hex()) {
                    out = Some(Some(c.to_hex()));
                }
            }
        });
    }
    ui.label(egui::RichText::new(tr("Standard Colors")).small().color(pal().text_dim));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        for hex in STD_COLORS {
            if swatch(ui, hex) {
                out = Some(Some(hex.to_string()));
            }
        }
    });
    out
}

// ---------------------------------------------------------------------------
// Underline styles & text effects

const UNDERLINES: [(&str, &str); 11] = [
    ("single", "Single"),
    ("words", "Words only"),
    ("double", "Double"),
    ("thick", "Thick"),
    ("dotted", "Dotted"),
    ("dash", "Dashed"),
    ("dotDash", "Dot-dash"),
    ("dotDotDash", "Dot-dot-dash"),
    ("wave", "Wave"),
    ("wavyHeavy", "Heavy wave"),
    ("wavyDouble", "Double wave"),
];

/// Paint an underline (or strike) sample of `style` from `x0` to `x1` at height `y`.
fn paint_line_style(p: &egui::Painter, x0: f32, x1: f32, y: f32, style: &str, color: Color32) {
    let st = |w: f32| Stroke::new(w, color);
    match style {
        "double" => {
            p.hline(x0..=x1, y - 1.5, st(1.0));
            p.hline(x0..=x1, y + 1.5, st(1.0));
        }
        "thick" => {
            p.hline(x0..=x1, y, st(2.5));
        }
        "dotted" | "dash" | "dotDash" | "dotDotDash" => {
            let pattern: &[f32] = match style {
                "dotted" => &[1.5, 2.0],
                "dash" => &[5.0, 3.0],
                "dotDash" => &[5.0, 2.5, 1.5, 2.5],
                _ => &[5.0, 2.0, 1.5, 2.0, 1.5, 2.0],
            };
            let (mut x, mut i) = (x0, 0);
            while x < x1 {
                if i % 2 == 0 {
                    p.hline(x..=(x + pattern[i % pattern.len()]).min(x1), y, st(1.2));
                }
                x += pattern[i % pattern.len()];
                i += 1;
            }
        }
        "wave" | "wavyHeavy" | "wavyDouble" => {
            let rows: &[f32] = if style == "wavyDouble" { &[-2.0, 2.0] } else { &[0.0] };
            for dy in rows {
                let pts: Vec<egui::Pos2> = (0..=((x1 - x0) as usize)).map(|i| pos2(x0 + i as f32, y + dy + 1.5 * (i as f32 * 0.9).sin())).collect();
                p.add(egui::Shape::line(pts, st(if style == "wavyHeavy" { 2.0 } else { 1.0 })));
            }
        }
        "words" => {
            for (a, b) in [(0.0, 0.3), (0.4, 0.65), (0.75, 1.0)] {
                p.hline((x0 + (x1 - x0) * a)..=(x0 + (x1 - x0) * b), y, st(1.0));
            }
        }
        _ => {
            p.hline(x0..=x1, y, st(1.0));
        }
    }
}

fn underline_menu(ui: &mut Ui, current: Option<&str>, cmds: &mut Vec<Cmd>) {
    for (val, label) in UNDERLINES {
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
        let sel = current == Some(val);
        if sel || r.hovered() {
            ui.painter().rect_filled(rect, 3.0, if sel { pal().checked } else { pal().hover });
        }
        let p = ui.painter();
        paint_line_style(p, rect.left() + 10.0, rect.left() + 80.0, rect.center().y + 3.0, val, pal().text);
        p.text(pos2(rect.left() + 94.0, rect.center().y), Align2::LEFT_CENTER, tr(label), theme::ui_font(13.0), pal().text);
        if r.clicked() {
            cmds.push(Cmd::UnderlineStyle(val));
            ui.close();
        }
    }
    ui.separator();
    ui.label(egui::RichText::new(tr("Underline Color")).small().color(pal().text_dim));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        for hex in ["000000", "0E2841", "156082", "E97132", "196B24"].iter().chain(STD_COLORS.iter()) {
            if swatch(ui, hex) {
                cmds.push(Cmd::UnderlineColor(Some(hex.to_string())));
                ui.close();
            }
        }
    });
    if menu_item(ui, "Automatic Color") {
        cmds.push(Cmd::UnderlineColor(None));
    }
    if menu_item(ui, "No Underline") {
        cmds.push(Cmd::UnderlineStyle("none"));
    }
}

fn hex32(hex: &str) -> Color32 {
    let c = rusty_document_writer::props::Color::from_hex(hex).unwrap_or(rusty_document_writer::props::Color::BLACK);
    Color32::from_rgb(c.0, c.1, c.2)
}

/// A gallery tile previewing a text theme with the egui painter (an approximation of the page rendering).
fn theme_tile(ui: &mut Ui, t: &rusty_document_writer::texttheme::TextTheme) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(96.0, 58.0), Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, 3.0, Color32::WHITE);
    if r.hovered() {
        p.rect_stroke(rect, 3.0, Stroke::new(2.0, pal().accent), StrokeKind::Outside);
    }
    let text = if t.caps { "ABC" } else if t.small_caps { "Aʙᴄ" } else { "Abc" };
    let font = if t.bold { theme::bold_font(22.0) } else { theme::ui_font(22.0) };
    let col = hex32(t.color);
    let c = pos2(rect.center().x, rect.top() + 22.0);
    let size = p.layout_no_wrap(text.to_string(), font.clone(), col).size();
    let tr = Rect::from_center_size(c, size);
    if let Some(h) = t.highlight.and_then(rusty_document_writer::props::highlight_color) {
        p.rect_filled(tr.expand2(vec2(5.0, 0.0)), 0.0, Color32::from_rgb(h.0, h.1, h.2));
    }
    let bg = t.highlight.and_then(rusty_document_writer::props::highlight_color).map(|h| Color32::from_rgb(h.0, h.1, h.2)).unwrap_or(Color32::WHITE);
    let draw = |off: egui::Vec2, color: Color32| {
        p.text(c + off, Align2::CENTER_CENTER, text, font.clone(), color);
    };
    if t.emboss || t.imprint {
        let s = if t.emboss { 1.2 } else { -1.2 };
        draw(vec2(s, s), Color32::from_gray(0x50));
        draw(vec2(-s, -s), Color32::WHITE);
        draw(vec2(0.0, 0.0), col.lerp_to_gamma(Color32::WHITE, 0.72));
    } else {
        if t.shadow {
            draw(vec2(1.6, 1.6), Color32::from_gray(0xA0));
        }
        if t.outline {
            for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (-0.7, -0.7), (0.7, 0.7), (-0.7, 0.7), (0.7, -0.7)] {
                draw(vec2(dx, dy), col);
            }
            draw(vec2(0.0, 0.0), bg);
        } else {
            draw(vec2(0.0, 0.0), col);
        }
    }
    if let Some(u) = t.underline {
        paint_line_style(p, tr.left(), tr.right(), tr.bottom() - 1.0, u, t.underline_color.map(hex32).unwrap_or(col));
    }
    if t.strike || t.dstrike {
        paint_line_style(p, tr.left(), tr.right(), tr.center().y + 1.0, if t.dstrike { "double" } else { "single" }, col);
    }
    p.text(pos2(rect.center().x, rect.bottom() - 9.0), Align2::CENTER_CENTER, super::tr(t.name), theme::ui_font(11.0), Color32::from_gray(0x40));
    r.on_hover_text(super::tr(t.name)).clicked()
}

fn text_effects_menu(ui: &mut Ui, tb: &super::Toolbar, cmds: &mut Vec<Cmd>) {
    use rusty_document_writer::texttheme::THEMES;
    ui.set_min_width(310.0);
    ui.label(egui::RichText::new(tr("Text Themes")).small().color(pal().text_dim));
    egui::Grid::new("text-themes").spacing([4.0, 4.0]).show(ui, |ui| {
        for (i, t) in THEMES.iter().enumerate() {
            if theme_tile(ui, t) {
                cmds.push(Cmd::TextTheme(i));
                ui.close();
            }
            if i % 3 == 2 {
                ui.end_row();
            }
        }
    });
    ui.separator();
    ui.label(egui::RichText::new(tr("Effects")).small().color(pal().text_dim));
    for (name, label, on) in [
        ("w:outline", "Outline", tb.outline),
        ("w:shadow", "Shadow", tb.shadow),
        ("w:emboss", "Emboss", tb.emboss),
        ("w:imprint", "Engrave", tb.imprint),
        ("w:smallCaps", "Small Caps    Ctrl+Shift+K", tb.small_caps),
        ("w:caps", "All Caps    Ctrl+Shift+A", tb.caps),
        ("w:dstrike", "Double Strikethrough", tb.dstrike),
    ] {
        if ui.add(egui::Button::selectable(on, format!("{}  {}", if on { "✔" } else { "   " }, tr(label))).frame(false).min_size(vec2(ui.min_rect().width().max(150.0), 24.0))).clicked() {
            cmds.push(Cmd::Effect(name));
        }
    }
    ui.separator();
    if menu_item(ui, "Remove Text Effects") {
        cmds.push(Cmd::ClearEffects);
    }
}

// ---------------------------------------------------------------------------
// 3D shape library

const SHAPE_COLORS: [&str; 12] = ["156082", "0F9ED5", "196B24", "4EA72E", "E97132", "FFC000", "C00000", "A02B93", "7030A0", "0E2841", "404040", "FFFFFF"];

/// (Re)build the gallery thumbnails when the library is first shown or the shape colour changes.
fn ensure_shape_thumbs(app: &mut App, ctx: &egui::Context) {
    use rusty_document_writer::shapes::{tint_rgba, SHAPES};
    if app.shape_thumbs.as_ref().is_some_and(|(c, _)| *c == app.shape_color) {
        return;
    }
    let color = app.shape_color.as_deref().and_then(rusty_document_writer::props::Color::from_hex);
    let thumbs = SHAPES
        .iter()
        .filter_map(|s| {
            let img = image::load_from_memory(s.png).ok()?.thumbnail(112, 112);
            let mut rgba = img.to_rgba8();
            if let Some(c) = color {
                tint_rgba(&mut rgba, c);
            }
            let ci = egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], &rgba);
            Some(ctx.load_texture(format!("shape-{}", s.id), ci, egui::TextureOptions::LINEAR))
        })
        .collect();
    app.shape_thumbs = Some((app.shape_color.clone(), thumbs));
}

fn shapes_menu(ui: &mut Ui, app: &App, cmds: &mut Vec<Cmd>) {
    use rusty_document_writer::shapes::SHAPES;
    ui.set_min_width(400.0);
    ui.label(egui::RichText::new(tr("3D Shapes")).small().color(pal().text_dim));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        // "Silver": the neutral render, untinted.
        let silver = color_chip(ui, Color32::from_gray(0xA6), app.shape_color.is_none()).on_hover_text(tr("Silver"));
        if silver.clicked() {
            cmds.push(Cmd::ShapeColor(None));
        }
        for hex in SHAPE_COLORS {
            if color_chip(ui, hex32(hex), app.shape_color.as_deref() == Some(hex)).clicked() {
                cmds.push(Cmd::ShapeColor(Some(hex.to_string())));
            }
        }
    });
    ui.add_space(4.0);
    let Some((_, thumbs)) = &app.shape_thumbs else { return };
    egui::Grid::new("shape-gallery").spacing([4.0, 4.0]).show(ui, |ui| {
        for (i, (shape, tex)) in SHAPES.iter().zip(thumbs).enumerate() {
            let (rect, r) = ui.allocate_exact_size(vec2(62.0, 62.0), Sense::click());
            let p = ui.painter();
            p.rect_filled(rect, 4.0, if r.hovered() { Color32::from_gray(0xF4) } else { Color32::WHITE });
            if r.hovered() {
                p.rect_stroke(rect, 4.0, Stroke::new(2.0, pal().accent), StrokeKind::Outside);
            }
            let sz = tex.size_vec2();
            let k = 54.0 / sz.x.max(sz.y);
            p.image(tex.id(), Rect::from_center_size(rect.center(), sz * k), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            if r.on_hover_text(tr(shape.name)).clicked() {
                cmds.push(Cmd::InsertShape(i));
                ui.close();
            }
            if i % 6 == 5 {
                ui.end_row();
            }
        }
    });
    ui.add_space(2.0);
    ui.label(egui::RichText::new(tr("Shapes are inserted as pictures, so they look the same in any word processor.")).small().color(pal().text_dim));
}

fn color_chip(ui: &mut Ui, c: Color32, selected: bool) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
    let p = ui.painter();
    p.circle_filled(rect.center(), 8.0, c);
    p.circle_stroke(rect.center(), 8.0, Stroke::new(0.8, Color32::from_gray(0x70)));
    if selected || r.hovered() {
        p.circle_stroke(rect.center(), 10.0, Stroke::new(1.6, if selected { pal().text } else { pal().accent }));
    }
    r
}

fn swatch(ui: &mut Ui, hex: &str) -> bool {
    let c = rusty_document_writer::props::Color::from_hex(hex).unwrap_or(rusty_document_writer::props::Color::BLACK);
    let (rect, r) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::click());
    ui.painter().rect_filled(rect, 0.0, Color32::from_rgb(c.0, c.1, c.2));
    ui.painter().rect_stroke(rect, 0.0, Stroke::new(if r.hovered() { 2.0 } else { 0.5 }, if r.hovered() { pal().accent_text } else { Color32::from_gray(0x60) }), StrokeKind::Inside);
    r.on_hover_text(format!("#{hex}")).clicked()
}

fn home(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    group(ui, "Clipboard", |ui| {
        // Split button: the icon pastes, the label with its arrow opens Paste Options.
        let r = big(ui, Icon::Paste, "Paste", true, true);
        let on_arrow = r.interact_pointer_pos().or(r.hover_pos()).is_some_and(|p| p.y > r.rect.center().y);
        if r.clicked() && !on_arrow {
            cmds.push(Cmd::Paste);
        }
        egui::Popup::from_response(&r).open_memory((r.clicked() && on_arrow).then_some(egui::SetOpenCommand::Toggle)).show(|ui| {
            use rusty_document_writer::clipboard::PasteMode;
            ui.set_min_width(250.0);
            ui.label(egui::RichText::new(tr("Paste Options:")).size(11.5).strong().color(pal().text_dim));
            for (mode, label, tip) in [
                (PasteMode::KeepSource, "Keep Source Formatting", "Paste with the formatting it was copied with (Ctrl+V)"),
                (PasteMode::Merge, "Merge Formatting", "Take the formatting where it lands; keep bold, italic and underline"),
                (PasteMode::TextOnly, "Keep Text Only", "Paste plain text (Ctrl+Shift+V)"),
            ] {
                if ui.button(tr(label)).on_hover_text(tr(tip)).clicked() {
                    cmds.push(Cmd::PasteAs(mode));
                    ui.close();
                }
            }
        });
        column(ui, |ui| {
            if icon_btn(ui, Icon::Cut, "Cut (Ctrl+X)", false, false).clicked() {
                cmds.push(Cmd::Cut);
            }
            if icon_btn(ui, Icon::Copy, "Copy (Ctrl+C)", false, false).clicked() {
                cmds.push(Cmd::Copy);
            }
            let r = icon_btn(ui, Icon::FormatPainter, "Format Painter (double-click to keep it on)", app.painter.is_some(), false);
            if r.double_clicked() {
                if app.painter.is_none() {
                    cmds.push(Cmd::FormatPainter(true));
                } else if let Some(p) = app.painter.as_mut() {
                    p.2 = true;
                }
            } else if r.clicked() {
                cmds.push(Cmd::FormatPainter(false));
            }
        });
    });
    group(ui, "Font", |ui| {
        column(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let font_label = app.tb.font.clone();
                egui::ComboBox::from_id_salt("font-family").width(150.0).height(400.0).selected_text(font_label).show_ui(ui, |ui| {
                    let theme = &app.doc.theme;
                    for (name, tag) in [(theme.major_latin.clone(), "{} (Headings)"), (theme.minor_latin.clone(), "{} (Body)")] {
                        if !name.is_empty() && ui.selectable_label(false, tf(tag, &[&name])).clicked() {
                            cmds.push(Cmd::FontFamily(name));
                        }
                    }
                    ui.separator();
                    for f in &app.font_names {
                        if ui.selectable_label(false, f).clicked() {
                            cmds.push(Cmd::FontFamily(f.clone()));
                        }
                    }
                });
                let size_text = if app.tb.size.fract() == 0.0 { format!("{}", app.tb.size as i32) } else { format!("{:.1}", app.tb.size) };
                egui::ComboBox::from_id_salt("font-size").width(46.0).height(400.0).selected_text(size_text).show_ui(ui, |ui| {
                    for s in [8.0, 9.0, 10.0, 10.5, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 22.0, 24.0, 26.0, 28.0, 36.0, 48.0, 72.0] {
                        if ui.selectable_label((app.tb.size - s).abs() < 0.01, format!("{s}")).clicked() {
                            cmds.push(Cmd::FontSize(s));
                        }
                    }
                });
                if icon_btn(ui, Icon::GrowFont, "Increase Font Size (Ctrl+])", false, false).clicked() {
                    cmds.push(Cmd::GrowFont);
                }
                if icon_btn(ui, Icon::ShrinkFont, "Decrease Font Size (Ctrl+[)", false, false).clicked() {
                    cmds.push(Cmd::ShrinkFont);
                }
                let r = icon_btn(ui, Icon::ChangeCase, "Change Case", false, true);
                popup(&r, |ui| {
                    for (i, t) in ["UPPERCASE", "lowercase", "Capitalize Each Word"].iter().enumerate() {
                        if menu_item(ui, t) {
                            cmds.push(Cmd::ChangeCase(i as u8));
                        }
                    }
                });
                if icon_btn(ui, Icon::ClearFormat, "Clear All Formatting", false, false).clicked() {
                    cmds.push(Cmd::ClearFormat);
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                if icon_btn(ui, Icon::Bold, "Bold (Ctrl+B)", app.tb.bold, false).clicked() {
                    cmds.push(Cmd::Toggle("w:b"));
                }
                if icon_btn(ui, Icon::Italic, "Italic (Ctrl+I)", app.tb.italic, false).clicked() {
                    cmds.push(Cmd::Toggle("w:i"));
                }
                // Split button: the icon toggles the underline, the chevron opens the style menu.
                let r = icon_btn(ui, Icon::Underline, "Underline (Ctrl+U)", app.tb.underline, true);
                let on_chevron = r.interact_pointer_pos().or(r.hover_pos()).is_some_and(|p| p.x > r.rect.right() - 12.0);
                if r.clicked() && !on_chevron {
                    cmds.push(Cmd::Underline);
                }
                egui::Popup::from_response(&r).open_memory((r.clicked() && on_chevron).then_some(egui::SetOpenCommand::Toggle)).show(|ui| {
                    ui.set_min_width(200.0);
                    underline_menu(ui, app.tb.underline_style.as_deref(), cmds);
                });
                if icon_btn(ui, Icon::Strike, "Strikethrough", app.tb.strike, false).clicked() {
                    cmds.push(Cmd::Toggle("w:strike"));
                }
                if icon_btn(ui, Icon::Subscript, "Subscript (Ctrl+=)", app.tb.sub, false).clicked() {
                    cmds.push(Cmd::VertAlign("subscript"));
                }
                if icon_btn(ui, Icon::Superscript, "Superscript (Ctrl+Shift++)", app.tb.sup, false).clicked() {
                    cmds.push(Cmd::VertAlign("superscript"));
                }
                ui.add_space(4.0);
                let tb = &app.tb;
                let any_fx = tb.outline || tb.shadow || tb.emboss || tb.imprint;
                let r = icon_btn(ui, Icon::TextEffects, "Text Effects and Themes", any_fx, true);
                popup(&r, |ui| text_effects_menu(ui, tb, cmds));
                let r = icon_btn(ui, Icon::Highlight, "Text Highlight Color", false, true);
                popup(&r, |ui| {
                    let hl = ["yellow", "green", "cyan", "magenta", "blue", "red", "darkBlue", "darkCyan", "darkGreen", "darkMagenta", "darkRed", "darkYellow", "darkGray", "lightGray", "black"];
                    egui::Grid::new("hlgrid").spacing([3.0, 3.0]).show(ui, |ui| {
                        for (i, n) in hl.iter().enumerate() {
                            let c = rusty_document_writer::props::highlight_color(n).unwrap();
                            if swatch(ui, &c.to_hex()) {
                                cmds.push(Cmd::Highlight(Some(n.to_string())));
                            }
                            if i % 5 == 4 {
                                ui.end_row();
                            }
                        }
                    });
                    if menu_item(ui, "No Color") {
                        cmds.push(Cmd::Highlight(None));
                    }
                });
                let r = icon_btn(ui, Icon::FontColor, "Font Color", false, true);
                popup(&r, |ui| {
                    if let Some(c) = color_grid(ui, "Automatic") {
                        cmds.push(Cmd::FontColor(c));
                    }
                });
            });
        });
    });
    group(ui, "Paragraph", |ui| {
        column(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                if icon_btn(ui, Icon::Bullets, "Bullets", app.tb.list == Some(true), true).clicked() {
                    cmds.push(Cmd::Bullets);
                }
                if icon_btn(ui, Icon::Numbering, "Numbering", app.tb.list == Some(false), true).clicked() {
                    cmds.push(Cmd::Numbering);
                }
                if icon_btn(ui, Icon::Multilevel, "Multilevel List", false, true).clicked() {
                    cmds.push(Cmd::Numbering);
                }
                ui.add_space(4.0);
                if icon_btn(ui, Icon::IndentDec, "Decrease Indent", false, false).clicked() {
                    cmds.push(Cmd::IndentDec);
                }
                if icon_btn(ui, Icon::IndentInc, "Increase Indent", false, false).clicked() {
                    cmds.push(Cmd::IndentInc);
                }
                ui.add_space(4.0);
                if icon_btn(ui, Icon::Sort, "Sort", false, false).clicked() {
                    cmds.push(Cmd::SortDialog);
                }
                if icon_btn(ui, Icon::Pilcrow, "Show/Hide ¶ (Ctrl+*)", app.show_marks, false).clicked() {
                    cmds.push(Cmd::ShowMarks);
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                let a = app.tb.align;
                if icon_btn(ui, Icon::AlignLeft, "Align Left (Ctrl+L)", a == Some(Align::Left), false).clicked() {
                    cmds.push(Cmd::Align("left"));
                }
                if icon_btn(ui, Icon::AlignCenter, "Center (Ctrl+E)", a == Some(Align::Center), false).clicked() {
                    cmds.push(Cmd::Align("center"));
                }
                if icon_btn(ui, Icon::AlignRight, "Align Right (Ctrl+R)", a == Some(Align::Right), false).clicked() {
                    cmds.push(Cmd::Align("right"));
                }
                if icon_btn(ui, Icon::Justify, "Justify (Ctrl+J)", a == Some(Align::Justify), false).clicked() {
                    cmds.push(Cmd::Align("both"));
                }
                ui.add_space(4.0);
                let r = icon_btn(ui, Icon::LineSpacing, "Line and Paragraph Spacing", false, true);
                popup(&r, |ui| {
                    for m in [1.0f32, 1.08, 1.15, 1.5, 2.0, 2.5, 3.0] {
                        let checked = (app.tb.line - m).abs() < 0.02;
                        if ui.selectable_label(checked, format!("{m}")).clicked() {
                            cmds.push(Cmd::LineSpacing(m));
                        }
                    }
                    ui.separator();
                    if menu_item(ui, "Remove Space After Paragraph") {
                        cmds.push(Cmd::SpaceAfter(0.0));
                    }
                    if menu_item(ui, "Add Space Before Paragraph") {
                        cmds.push(Cmd::SpaceBefore(12.0));
                    }
                });
                let r = icon_btn(ui, Icon::Shading, "Shading", false, true);
                popup(&r, |ui| {
                    if let Some(c) = color_grid(ui, "No Color") {
                        cmds.push(Cmd::ParaShading(c));
                    }
                });
                let r = icon_btn(ui, Icon::Borders, "Borders", false, true);
                popup(&r, |ui| {
                    if menu_item(ui, "Outside Borders") {
                        cmds.push(Cmd::ParaBorder(true));
                    }
                    if menu_item(ui, "No Border") {
                        cmds.push(Cmd::ParaBorder(false));
                    }
                });
            });
        });
    });
    group(ui, "Styles", |ui| {
        let styles: Vec<(&str, &str)> = vec![("Normal", "Normal"), ("NoSpacing", "No Spacing"), ("Heading1", "Heading 1"), ("Heading2", "Heading 2"), ("Title", "Title"), ("Subtitle", "Subtitle"), ("Quote", "Quote")];
        let tile_w = 92.0;
        let n = gallery_count(tile_w + 3.0, 2, styles.len());
        ui.vertical(|ui| {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                for (id, name) in styles.iter().take(n) {
                    let name = &tr(name);
                    let exists = app.doc.styles.get(id).is_some() || *id == "Normal";
                    let (rect, r) = ui.allocate_exact_size(vec2(tile_w, 54.0), Sense::click());
                    let sel = app.tb.style == *id || (app.tb.style.is_empty() && *id == "Normal");
                    let p = ui.painter();
                    p.rect_filled(rect, 2.0, Color32::WHITE);
                    if sel || r.hovered() {
                        p.rect_stroke(rect, 2.0, Stroke::new(2.0, if sel { Color32::from_gray(0x90) } else { pal().accent }), StrokeKind::Outside);
                    }
                    // Preview using the style's resolved formatting.
                    let rp = app.doc.resolver().run(id, None, None);
                    let col = rp.color.map(|c| Color32::from_rgb(c.0, c.1, c.2)).unwrap_or(Color32::BLACK);
                    let mk = |size: f32| if rp.bold { theme::bold_font(size) } else { theme::ui_font(size) };
                    let mut size = (rp.size * 1.15).clamp(10.0, 22.0);
                    // Shrink large previews (headings, title) so the whole name fits the tile.
                    let tw = p.layout_no_wrap(name.to_string(), mk(size), col).size().x;
                    let room = tile_w - 14.0;
                    if tw > room {
                        size = (size * room / tw).max(9.0);
                    }
                    let font = mk(size);
                    let clip = rect.shrink(4.0);
                    p.with_clip_rect(clip).text(pos2(rect.left() + 8.0, rect.center().y), Align2::LEFT_CENTER, *name, font, col);
                    let r = r.on_hover_text(*name);
                    if r.clicked() && exists {
                        cmds.push(Cmd::Style(id.to_string()));
                    }
                }
                let (rect, r) = ui.allocate_exact_size(vec2(16.0, 54.0), Sense::click());
                if r.hovered() {
                    ui.painter().rect_filled(rect, 2.0, pal().hover);
                }
                ui.painter().rect_stroke(rect, 2.0, Stroke::new(1.0, pal().sep), StrokeKind::Inside);
                chevron(ui, rect.center() + vec2(0.0, 4.0), pal().text);
                ui.painter().hline((rect.center().x - 3.0)..=(rect.center().x + 3.0), rect.center().y - 1.0, Stroke::new(1.0, pal().text));
                popup(&r, |ui| {
                    let mut all: Vec<(String, String)> = app
                        .doc
                        .styles
                        .map
                        .values()
                        .filter(|s| s.kind == rusty_document_writer::props::StyleKind::Paragraph && (s.q_format || !s.hidden))
                        .map(|s| (s.id.clone(), app.doc.styles.display_name(&s.id)))
                        .collect();
                    all.sort_by(|a, b| a.1.cmp(&b.1));
                    egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                        for (id, name) in all {
                            if ui.selectable_label(app.tb.style == id, name).clicked() {
                                cmds.push(Cmd::Style(id));
                            }
                        }
                    });
                });
            });
        });
    });
    group(ui, "Editing", |ui| {
        column(ui, |ui| {
            // Split buttons: the left part does the obvious thing, the arrow opens the menu.
            let r = small(ui, Icon::Find, "Find", true, true);
            let on_arrow = r.interact_pointer_pos().or(r.hover_pos()).is_some_and(|p| p.x > r.rect.right() - 14.0);
            if r.clicked() && !on_arrow {
                cmds.push(Cmd::Find);
            }
            egui::Popup::from_response(&r).open_memory((r.clicked() && on_arrow).then_some(egui::SetOpenCommand::Toggle)).show(|ui| {
                ui.set_min_width(200.0);
                for (cmd, label) in [(Cmd::Find, "Find... (Ctrl+F)"), (Cmd::FindAdvanced, "Advanced Find..."), (Cmd::GoToDialog, "Go To... (Ctrl+G)")] {
                    if ui.button(tr(label)).clicked() {
                        cmds.push(cmd);
                        ui.close();
                    }
                }
            });
            if small(ui, Icon::Replace, "Replace", false, true).clicked() {
                cmds.push(Cmd::Find);
            }
            let r = small(ui, Icon::Select, "Select", true, true);
            egui::Popup::from_toggle_button_response(&r).show(|ui| {
                ui.set_min_width(200.0);
                for (cmd, label) in [(Cmd::SelectAll, "Select All (Ctrl+A)"), (Cmd::SelectObjects, "Select Objects"), (Cmd::SelectParagraph, "Select Paragraph")] {
                    if ui.button(tr(label)).clicked() {
                        cmds.push(cmd);
                        ui.close();
                    }
                }
            });
        });
    });
}

fn insert(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    group(ui, "Pages", |ui| {
        let r = big(ui, Icon::CoverPage, "Cover\nPage", true, true);
        super::design_ui::cover_menu(app, &r, cmds);
        if big(ui, Icon::BlankPage, "Blank\nPage", false, true).clicked() {
            cmds.push(Cmd::BlankPage);
        }
        if big(ui, Icon::PageBreak, "Page\nBreak", false, true).clicked() {
            cmds.push(Cmd::PageBreak);
        }
    });
    group(ui, "Tables", |ui| {
        let r = big(ui, Icon::Table, "Table", true, true);
        popup(&r, |ui| {
            let id = Id::NULL.with("tblpick");
            let mut hover: (usize, usize) = ui.data(|d| d.get_temp(id)).unwrap_or((0, 0));
            ui.label(if hover.0 > 0 { tf("{}x{} Table", &[&hover.1, &hover.0]) } else { tr("Insert Table").into() });
            let mut new_hover = (0, 0);
            let mut clicked = None;
            for r in 1..=8 {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for c in 1..=10 {
                        let (rect, resp) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::click());
                        let on = r <= hover.0 && c <= hover.1;
                        ui.painter().rect_filled(rect, 1.0, if on { Color32::from_rgb(0xFF, 0xC8, 0x6E) } else { Color32::WHITE });
                        ui.painter().rect_stroke(rect, 1.0, Stroke::new(1.0, Color32::from_gray(0x80)), StrokeKind::Inside);
                        if resp.hovered() {
                            new_hover = (r, c);
                        }
                        if resp.clicked() {
                            clicked = Some((r, c));
                        }
                    }
                });
            }
            if new_hover.0 > 0 {
                hover = new_hover;
            }
            ui.data_mut(|d| d.insert_temp(id, hover));
            if let Some((r, c)) = clicked {
                cmds.push(Cmd::InsertTable(r, c));
                ui.close();
            }
            ui.separator();
            if menu_item(ui, "Insert Table… (3 x 3)") {
                cmds.push(Cmd::InsertTable(3, 3));
            }
        });
    });
    group(ui, "Illustrations", |ui| {
        if big(ui, Icon::Pictures, "Pictures", true, true).clicked() {
            cmds.push(Cmd::InsertPicture);
        }
        let r = big(ui, Icon::Shapes, "Shapes", true, true);
        if Popup::is_id_open(ui.ctx(), Popup::default_response_id(&r)) || r.clicked() {
            ensure_shape_thumbs(app, ui.ctx());
        }
        // Stays open while picking a colour; choosing a shape closes it.
        Popup::from_toggle_button_response(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| shapes_menu(ui, app, cmds));
        let r = big(ui, Icon::Icons3D, "Icons", true, true);
        super::objects_ui::icons_menu(app, &r, cmds);
        if big(ui, Icon::SmartArt, "SmartArt", false, true).clicked() {
            cmds.push(Cmd::SmartArt);
        }
        let r = big(ui, Icon::Chart, "Chart", true, true);
        super::objects_ui::chart_menu(&r, cmds);
        let r = big(ui, Icon::Screenshot, "Screenshot", true, true);
        super::objects_ui::screenshot_menu(&r, cmds);
    });
    group(ui, "Links", |ui| {
        column(ui, |ui| {
            if small(ui, Icon::Link, "Link", false, true).clicked() {
                cmds.push(Cmd::Link);
            }
            if small(ui, Icon::Bookmark, "Bookmark", false, true).clicked() {
                cmds.push(Cmd::Bookmark);
            }
            if small(ui, Icon::CrossRef, "Cross-reference", false, true).clicked() {
                cmds.push(Cmd::CrossReference);
            }
        });
    });
    group(ui, "Comments", |ui| {
        if big(ui, Icon::Comment, "Comment", false, true).clicked() {
            cmds.push(Cmd::NewComment);
        }
    });
    group(ui, "Header & Footer", |ui| {
        for (ic, l, footer) in [(Icon::Header, "Header", false), (Icon::Footer, "Footer", true)] {
            let r = big(ui, ic, l, true, true);
            super::objects_ui::header_menu(&r, footer, cmds);
        }
        let r = big(ui, Icon::PageNumber, "Page\nNumber", true, true);
        page_number_menu(app, &r, cmds);
    });
    group(ui, "Text", |ui| {
        let r = big(ui, Icon::TextBox, "Text\nBox", true, true);
        super::objects_ui::text_box_menu(&r, cmds);
        column(ui, |ui| {
            let r = small(ui, Icon::QuickParts, "Quick Parts", true, true);
            super::objects_ui::quick_parts_menu(app, &r, cmds);
            let r = small(ui, Icon::WordArt, "WordArt", true, true);
            super::wordart_ui::menu(app, ui, &r, cmds);
            let r = small(ui, Icon::DropCap, "Drop Cap", true, true);
            super::design_ui::drop_cap_menu(app, &r, cmds);
        });
        column(ui, |ui| {
            if small(ui, Icon::Signature, "Signature Line", false, true).clicked() {
                cmds.push(Cmd::SignatureLine);
            }
            if small(ui, Icon::DateTime, "Date & Time", false, true).clicked() {
                cmds.push(Cmd::InsertDateTime);
            }
            let r = small(ui, Icon::Object, "Object", true, true);
            super::objects_ui::object_menu(&r, cmds);
        });
    });
    group(ui, "Symbols", |ui| {
        let r = big(ui, Icon::Equation, "Equation", true, true);
        super::objects_ui::equation_menu(&r, cmds);
        let r = big(ui, Icon::Symbol, "Symbol", true, true);
        popup(&r, |ui| {
            let syms = "€£¥©®™±≠≤≥÷×∞µαβγδπΩ∑√∫°§¶†‡•…–—«»“”‘’←→↑↓⇒✓✗☐☑★☆♥";
            egui::Grid::new("symgrid").spacing([2.0, 2.0]).show(ui, |ui| {
                for (i, c) in syms.chars().enumerate() {
                    if ui.add(egui::Button::new(egui::RichText::new(c.to_string()).size(16.0)).min_size(vec2(26.0, 26.0))).clicked() {
                        cmds.push(Cmd::InsertSymbol(c));
                        ui.close();
                    }
                    if i % 10 == 9 {
                        ui.end_row();
                    }
                }
            });
        });
    });
}

fn design(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    group(ui, "Document Formatting", |ui| {
        let r = big(ui, Icon::Themes, "Themes", true, true);
        super::design_ui::themes_menu(app, &r, cmds);
        // Style set preview tiles.
        ui.vertical(|ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let n = gallery_count(78.0, 2, 9) as i32;
                for i in 0..n {
                    let (rect, r) = ui.allocate_exact_size(vec2(74.0, 58.0), Sense::click());
                    let p = ui.painter();
                    p.rect_filled(rect, 1.0, Color32::WHITE);
                    if r.hovered() || i == 0 {
                        p.rect_stroke(rect, 1.0, Stroke::new(2.0, if i == 0 { Color32::from_gray(0x90) } else { pal().accent }), StrokeKind::Outside);
                    }
                    let col = [Color32::BLACK, Color32::from_rgb(0x0F, 0x47, 0x61), Color32::from_rgb(0x15, 0x60, 0x82)][i as usize % 3];
                    p.text(rect.left_top() + vec2(6.0, 12.0), Align2::LEFT_CENTER, tr("Title"), theme::ui_font(13.0), Color32::BLACK);
                    p.text(rect.left_top() + vec2(6.0, 28.0), Align2::LEFT_CENTER, tr("Heading 1"), theme::ui_font(9.5), col);
                    for k in 0..3 {
                        p.hline((rect.left() + 6.0)..=(rect.right() - 6.0), rect.top() + 40.0 + k as f32 * 5.0, Stroke::new(1.0, Color32::from_gray(0xA0)));
                    }
                }
            });
        });
        column(ui, |ui| {
            ui.add_space(4.0);
            let r = big(ui, Icon::Colors, "Colors", true, true);
            super::design_ui::colors_menu(app, &r, cmds);
        });
        let r = big(ui, Icon::Fonts, "Fonts", true, true);
        super::design_ui::fonts_menu(app, &r, cmds);
        column(ui, |ui| {
            let r = small(ui, Icon::ParagraphSpacing, "Paragraph Spacing", true, true);
            super::design_ui::spacing_menu(app, &r, cmds);
            let r = small(ui, Icon::Effects, "Effects", true, true);
            super::design_ui::effects_menu(app, &r, cmds);
            if small(ui, Icon::SetDefault, "Set as Default", false, true).clicked() {
                cmds.push(Cmd::SetAsDefault);
            }
        });
    });
    group(ui, "Page Background", |ui| {
        let r = big(ui, Icon::Watermark, "Watermark", true, true);
        super::design_ui::watermark_menu(app, &r, cmds);
        let r = big(ui, Icon::PageColor, "Page\nColor", true, true);
        popup(&r, |ui| {
            if let Some(c) = color_grid(ui, "No Color") {
                cmds.push(Cmd::PageColor(c));
            }
        });
        if big(ui, Icon::PageBorders, "Page\nBorders", false, true).clicked() {
            cmds.push(Cmd::PageBordersDialog);
        }
        let r = big(ui, Icon::Themes, "Page\nStyle", true, true);
        super::design_ui::page_style_menu(app, &r, cmds);
    });
    group(ui, "Styling Brush", |ui| {
        let on = app.brush.is_some();
        let r = big(ui, Icon::FormatPainter, "Styling\nBrush", false, true);
        if on {
            ui.painter().rect_stroke(r.rect.shrink(1.0), 4.0, egui::Stroke::new(1.5, pal().accent), egui::StrokeKind::Inside);
        }
        if r.on_hover_text(tr("Paint areas of a page, then give each one an effect")).clicked() {
            cmds.push(Cmd::ToggleBrush);
        }
    });
    group(ui, "Chapters", |ui| {
        let r = big(ui, Icon::Themes, "Chapter\nTheme", true, true);
        super::chapters_ui::theme_menu(app, &r, cmds);
        if big(ui, Icon::CoverPage, "Insert\nChapter", false, true).clicked() {
            cmds.push(Cmd::InsertChapterDialog);
        }
        column(ui, |ui| {
            if small(ui, Icon::Toc, "Contents", false, true).clicked() {
                cmds.push(Cmd::ChapterContents);
            }
            if small(ui, Icon::Pictures, "Tape Picture", false, app.sel_obj.is_some()).clicked() {
                cmds.push(Cmd::TapePicture);
            }
        });
    });
}

fn inch_spinner(ui: &mut Ui, label: &str, icon: Icon, value_pt: f32, on_change: impl FnOnce(f32)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        icons::paint(ui.painter(), icon, Rect::from_min_size(ui.cursor().min + vec2(0.0, 4.0), vec2(16.0, 16.0)), pal().icon);
        ui.add_space(18.0);
        ui.add_sized(vec2(56.0, 22.0), egui::Label::new(egui::RichText::new(tr(label)).size(12.5)));
        let mut v = (value_pt / 72.0 * 100.0).round() / 100.0;
        let r = ui.add_sized(vec2(70.0, 22.0), egui::DragValue::new(&mut v).speed(0.01).range(-10.0..=22.0).suffix("\"").fixed_decimals(2));
        if r.changed() {
            on_change(v * 72.0);
        }
    });
}

fn pt_spinner(ui: &mut Ui, label: &str, icon: Icon, value_pt: f32, on_change: impl FnOnce(f32)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        icons::paint(ui.painter(), icon, Rect::from_min_size(ui.cursor().min + vec2(0.0, 4.0), vec2(16.0, 16.0)), pal().icon);
        ui.add_space(18.0);
        ui.add_sized(vec2(44.0, 22.0), egui::Label::new(egui::RichText::new(tr(label)).size(12.5)));
        let mut v = value_pt;
        let r = ui.add_sized(vec2(70.0, 22.0), egui::DragValue::new(&mut v).speed(1.0).range(0.0..=1584.0).suffix(" pt").fixed_decimals(0));
        if r.changed() {
            on_change(v);
        }
    });
}

fn layout_tab(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    group(ui, "Page Setup", |ui| {
        let r = big(ui, Icon::Margins, "Margins", true, true);
        popup(&r, |ui| {
            for (name, t, rr, b, l) in [("Normal  (1\" all)", 72.0, 72.0, 72.0, 72.0), ("Narrow  (0.5\" all)", 36.0, 36.0, 36.0, 36.0), ("Moderate  (1\" / 0.75\")", 72.0, 54.0, 72.0, 54.0), ("Wide  (1\" / 2\")", 72.0, 144.0, 72.0, 144.0)] {
                if menu_item(ui, name) {
                    cmds.push(Cmd::Margins(t, rr, b, l));
                }
            }
        });
        let r = big(ui, Icon::Orientation, "Orientation", true, true);
        popup(&r, |ui| {
            if menu_item(ui, "Portrait") {
                cmds.push(Cmd::Orientation(false));
            }
            if menu_item(ui, "Landscape") {
                cmds.push(Cmd::Orientation(true));
            }
        });
        let r = big(ui, Icon::Size, "Size", true, true);
        popup(&r, |ui| {
            for (name, w, h) in [("Letter  8.5\" x 11\"", 612.0, 792.0), ("Legal  8.5\" x 14\"", 612.0, 1008.0), ("Executive  7.25\" x 10.5\"", 522.0, 756.0), ("A4  21 cm x 29.7 cm", 595.3, 841.9), ("A5  14.8 cm x 21 cm", 419.6, 595.3), ("B5 (JIS)  18.2 cm x 25.7 cm", 515.9, 728.5)] {
                if menu_item(ui, name) {
                    cmds.push(Cmd::PageSize(w, h));
                }
            }
        });
        let r = big(ui, Icon::Columns, "Columns", true, true);
        popup(&r, |ui| {
            for (name, n) in [("One", 1), ("Two", 2), ("Three", 3)] {
                if menu_item(ui, name) {
                    cmds.push(Cmd::Columns(n));
                }
            }
        });
        column(ui, |ui| {
            let r = small(ui, Icon::Breaks, "Breaks", true, true);
            popup(&r, |ui| {
                if menu_item(ui, "Page") {
                    cmds.push(Cmd::PageBreak);
                }
                if menu_item(ui, "Column") {
                    cmds.push(Cmd::ColumnBreak);
                }
                ui.separator();
                if menu_item(ui, "Section Break: Next Page") {
                    cmds.push(Cmd::SectionBreak("nextPage"));
                }
                if menu_item(ui, "Section Break: Continuous") {
                    cmds.push(Cmd::SectionBreak("continuous"));
                }
            });
            let r = small(ui, Icon::LineNumbers, "Line Numbers", true, true);
            super::design_ui::line_numbers_menu(app, &r, cmds);
            let r = small(ui, Icon::Hyphenation, "Hyphenation", true, true);
            super::design_ui::hyphenation_menu(app, &r, cmds);
        });
    });
    group(ui, "Paragraph", |ui| {
        column(ui, |ui| {
            ui.label(egui::RichText::new(tr("Indent")).size(12.5));
            let l = app.tb.ind_left;
            let rr = app.tb.ind_right;
            inch_spinner(ui, "Left:", Icon::IndentInc, l, |v| cmds.push(Cmd::IndentLeft(v)));
            inch_spinner(ui, "Right:", Icon::IndentDec, rr, |v| cmds.push(Cmd::IndentRight(v)));
        });
        ui.add_space(8.0);
        column(ui, |ui| {
            ui.label(egui::RichText::new(tr("Spacing")).size(12.5));
            let b = app.tb.before;
            let a = app.tb.after;
            pt_spinner(ui, "Before:", Icon::LineSpacing, b, |v| cmds.push(Cmd::SpaceBefore(v)));
            pt_spinner(ui, "After:", Icon::LineSpacing, a, |v| cmds.push(Cmd::SpaceAfter(v)));
        });
    });
    group(ui, "Arrange", |ui| {
        use super::objects_ui as o;
        let r = big(ui, Icon::Position, "Position", true, true);
        o::position_menu(&r, cmds);
        let r = big(ui, Icon::WrapText, "Wrap\nText", true, true);
        o::wrap_menu(app, &r, cmds);
        let r = big(ui, Icon::BringForward, "Bring\nForward", true, true);
        o::order_menu(&r, true, cmds);
        let r = big(ui, Icon::SendBackward, "Send\nBackward", true, true);
        o::order_menu(&r, false, cmds);
        if big(ui, Icon::SelectionPane, "Selection\nPane", false, true).clicked() {
            cmds.push(Cmd::SelectionPane);
        }
        column(ui, |ui| {
            let r = small(ui, Icon::Align, "Align", true, true);
            o::align_menu(app, &r, cmds);
            let r = small(ui, Icon::Group, "Group", true, true);
            o::group_menu(&r, cmds);
            let r = small(ui, Icon::Rotate, "Rotate", true, true);
            o::rotate_menu(&r, cmds);
        });
    });
}

fn references(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    use super::refs_ui;
    group(ui, "Table of Contents", |ui| {
        let r = big(ui, Icon::Toc, "Table of\nContents", true, true);
        refs_ui::toc_menu(app, &r, cmds);
        column(ui, |ui| {
            let r = small(ui, Icon::AddText, "Add Text", true, true);
            refs_ui::add_text_menu(&r, cmds);
            if small(ui, Icon::Update, "Update Table", false, true).clicked() {
                cmds.push(Cmd::UpdateTables);
            }
        });
    });
    group(ui, "Footnotes", |ui| {
        if big(ui, Icon::Footnote, "Insert\nFootnote", false, true).clicked() {
            cmds.push(Cmd::InsertFootnote);
        }
        column(ui, |ui| {
            if small(ui, Icon::Endnote, "Insert Endnote", false, true).clicked() {
                cmds.push(Cmd::InsertEndnote);
            }
            let r = small(ui, Icon::NextFootnote, "Next Footnote", true, true);
            refs_ui::next_note_menu(&r, cmds);
            if small(ui, Icon::ShowNotes, "Show Notes", false, true).clicked() {
                cmds.push(Cmd::ShowNotes);
            }
        });
    });
    group(ui, "Citations & Bibliography", |ui| {
        let r = big(ui, Icon::Citation, "Insert\nCitation", true, true);
        refs_ui::citation_menu(app, &r, cmds);
        column(ui, |ui| {
            if small(ui, Icon::ManageSources, "Manage Sources", false, true).clicked() {
                cmds.push(Cmd::ManageSources);
            }
            let (_, style) = rusty_document_writer::citations::sources(&app.doc);
            let label = tf("Style: {}", &[&rusty_document_writer::citations::STYLES[style].0]);
            let r = small(ui, Icon::Generic, &label, true, true);
            refs_ui::style_menu(app, &r, cmds);
            let r = small(ui, Icon::Bibliography, "Bibliography", true, true);
            refs_ui::bibliography_menu(&r, cmds);
        });
    });
    group(ui, "Captions", |ui| {
        if big(ui, Icon::Caption, "Insert\nCaption", false, true).clicked() {
            cmds.push(Cmd::InsertCaption);
        }
        column(ui, |ui| {
            if small(ui, Icon::TableOfFigures, "Insert Table of Figures", false, true).clicked() {
                cmds.push(Cmd::TableOfFigures);
            }
            if small(ui, Icon::Update, "captions\u{4}Update Table", false, true).clicked() {
                cmds.push(Cmd::UpdateTables);
            }
            if small(ui, Icon::CrossRef, "Cross-reference", false, true).clicked() {
                cmds.push(Cmd::CrossReference);
            }
        });
    });
    group(ui, "Index", |ui| {
        if big(ui, Icon::MarkEntry, "Mark\nEntry", false, true).clicked() {
            cmds.push(Cmd::MarkEntry);
        }
        column(ui, |ui| {
            if small(ui, Icon::Index, "Insert Index", false, true).clicked() {
                cmds.push(Cmd::InsertIndex);
            }
            if small(ui, Icon::Update, "Update Index", false, true).clicked() {
                cmds.push(Cmd::UpdateTables);
            }
        });
    });
    group(ui, "Table of Authorities", |ui| {
        if big(ui, Icon::MarkCitation, "Mark\nCitation", false, true).clicked() {
            cmds.push(Cmd::MarkCitation);
        }
        column(ui, |ui| {
            if small(ui, Icon::TableOfFigures, "Insert Table of Authorities", false, true).clicked() {
                cmds.push(Cmd::InsertToa);
            }
            if small(ui, Icon::Update, "toa\u{4}Update Table", false, true).clicked() {
                cmds.push(Cmd::UpdateTables);
            }
        });
    });
}

fn review(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    use super::review_ui;
    use rusty_document_writer::layout::Markup;
    group(ui, "Proofing", |ui| {
        if big(ui, Icon::Spelling, "Spelling &\nGrammar", false, true).clicked() {
            cmds.push(Cmd::Spelling);
        }
        column(ui, |ui| {
            if small(ui, Icon::Thesaurus, "Thesaurus", false, true).clicked() {
                cmds.push(Cmd::Thesaurus);
            }
            if small(ui, Icon::WordCount, "Word Count", false, true).clicked() {
                cmds.push(Cmd::WordCount);
            }
            if small(ui, Icon::Update, "Recheck Document", false, true).on_hover_text(tr("Check the whole document again: words ignored with Ignore All are marked again, and the custom dictionary is reloaded")).clicked() {
                cmds.push(Cmd::RecheckDocument);
            }
        });
    });
    group(ui, "Speech", |ui| {
        let reading = review_ui::reading(app);
        let r = big(ui, Icon::ReadAloud, if reading { "Stop\nReading" } else { "Read\nAloud" }, false, true);
        if reading {
            ui.painter().rect_stroke(r.rect, 4.0, Stroke::new(1.0, pal().border()), StrokeKind::Inside);
        }
        if r.clicked() {
            cmds.push(Cmd::ReadAloud);
        }
    });
    group(ui, "Accessibility", |ui| {
        if big(ui, Icon::Accessibility, "Check\nAccessibility", false, true).clicked() {
            cmds.push(Cmd::Accessibility);
        }
    });
    group(ui, "Language", |ui| {
        let r = big(ui, Icon::Language, "Language", true, true);
        review_ui::language_menu(&r, cmds);
    });
    group(ui, "Comments", |ui| {
        column(ui, |ui| {
            if small(ui, Icon::NewComment, "New Comment", false, true).clicked() {
                cmds.push(Cmd::NewComment);
            }
            let r = small(ui, Icon::DeleteComment, "Delete", true, true);
            review_ui::delete_comment_menu(&r, cmds);
            if small(ui, Icon::Prev, "Previous", false, true).clicked() {
                cmds.push(Cmd::PrevComment);
            }
        });
        column(ui, |ui| {
            if small(ui, Icon::Next, "Next", false, true).clicked() {
                cmds.push(Cmd::NextComment);
            }
            let r = small(ui, Icon::Comment, "Show Comments", false, true);
            if app.show_comments {
                ui.painter().rect_stroke(r.rect, 3.0, Stroke::new(1.0, pal().border()), StrokeKind::Inside);
            }
            if r.clicked() {
                cmds.push(Cmd::ToggleComments);
            }
        });
    });
    group(ui, "Tracking", |ui| {
        let on = app.doc.settings.track_revisions;
        let r = big(ui, Icon::TrackChanges, "Track\nChanges", true, true);
        if on {
            ui.painter().rect_stroke(r.rect, 4.0, Stroke::new(1.0, pal().border()), StrokeKind::Inside);
        }
        review_ui::track_menu(app, &r, cmds);
        column(ui, |ui| {
            let label = match app.markup {
                Markup::Simple => "Simple Markup",
                Markup::All => "All Markup",
                Markup::None => "No Markup",
                Markup::Original => "Original",
            };
            let r = small(ui, Icon::Generic, label, true, true);
            review_ui::markup_menu(app, &r, cmds);
            let r = small(ui, Icon::Generic, "Show Markup", true, true);
            review_ui::show_markup_menu(app, &r, cmds);
            if small(ui, Icon::Generic, "Reviewing Pane", false, true).clicked() {
                cmds.push(Cmd::ReviewingPane);
            }
        });
    });
    group(ui, "Changes", |ui| {
        let r = big(ui, Icon::Accept, "Accept", true, true);
        review_ui::accept_menu(&r, true, cmds);
        let r = big(ui, Icon::Reject, "Reject", true, true);
        review_ui::accept_menu(&r, false, cmds);
    });
    group(ui, "Compare", |ui| {
        let r = big(ui, Icon::Compare, "Compare", true, true);
        review_ui::compare_menu(&r, cmds);
    });
    group(ui, "Protect", |ui| {
        let r = big(ui, Icon::Protect, "Protect", true, true);
        if app.doc.settings.protection.is_some() {
            ui.painter().rect_stroke(r.rect, 4.0, Stroke::new(1.0, pal().border()), StrokeKind::Inside);
        }
        review_ui::protect_menu(app, &r, cmds);
    });
}

fn view(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    group(ui, "Views", |ui| super::views::views_group(app, ui, cmds));
    group(ui, "Dark Mode", |ui| {
        if big(ui, Icon::DarkMode, "Switch\nModes", false, true).on_hover_text(tr("Show the page in dark colours")).clicked() {
            cmds.push(Cmd::DarkPage);
        }
        let r = big(ui, Icon::Themes, "App\nTheme", true, true).on_hover_text(tr("Colours for the ribbon and menus (also under File ▸ Theme)"));
        egui::Popup::from_toggle_button_response(&r).show(|ui| {
            ui.set_min_width(220.0);
            egui::ScrollArea::vertical().max_height(480.0).show(ui, |ui| {
                for source in ["Word", "VS Code", "Zed"] {
                    ui.label(egui::RichText::new(source).small().color(pal().text_dim));
                    for (i, p) in theme::PALETTES.iter().enumerate().filter(|(_, p)| p.source == source) {
                        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width().max(200.0), 24.0), Sense::click());
                        let painter = ui.painter();
                        if resp.hovered() {
                            painter.rect_filled(rect, 3.0, pal().hover);
                        }
                        // Swatch: ribbon, canvas and accent of that theme.
                        let sw = Rect::from_min_size(pos2(rect.left() + 6.0, rect.center().y - 7.0), vec2(30.0, 14.0));
                        painter.rect_filled(sw, 2.0, p.ribbon);
                        painter.rect_filled(Rect::from_min_max(pos2(sw.left() + 12.0, sw.top()), sw.right_bottom()), 0.0, p.canvas);
                        painter.rect_filled(Rect::from_min_size(pos2(sw.right() - 8.0, sw.top() + 4.0), vec2(5.0, 6.0)), 1.0, p.accent);
                        painter.rect_stroke(sw, 2.0, Stroke::new(1.0, pal().sep), StrokeKind::Outside);
                        let on = i == theme::current();
                        painter.text(pos2(sw.right() + 10.0, rect.center().y), Align2::LEFT_CENTER, tr(p.name), theme::ui_font(13.0), if on { pal().accent_text } else { pal().text });
                        if on {
                            painter.text(pos2(rect.right() - 10.0, rect.center().y), Align2::RIGHT_CENTER, "✓", theme::ui_font(13.0), pal().accent_text);
                        }
                        if resp.clicked() {
                            app.change_settings(|s| s.choose_theme(i));
                        }
                    }
                    ui.add_space(4.0);
                }
            });
        });
    });
    group(ui, "Show", |ui| {
        column(ui, |ui| {
            let mut ruler = app.show_ruler;
            if ui.checkbox(&mut ruler, tr("Ruler")).changed() {
                cmds.push(Cmd::ToggleRuler);
            }
            let mut grid = app.gridlines;
            if ui.checkbox(&mut grid, tr("Gridlines")).changed() {
                cmds.push(Cmd::ToggleGridlines);
            }
            let mut nav = app.show_nav;
            if ui.checkbox(&mut nav, tr("Navigation Pane")).changed() {
                cmds.push(Cmd::ToggleNav);
            }
        });
    });
    group(ui, "Zoom", |ui| {
        let r = big(ui, Icon::Zoom, "Zoom", false, true);
        popup(&r, |ui| {
            for z in [0.5f32, 0.75, 1.0, 1.2, 1.5, 2.0, 3.0] {
                if ui.selectable_label((app.zoom - z).abs() < 0.01, format!("{}%", (z * 100.0) as i32)).clicked() {
                    cmds.push(Cmd::Zoom(z));
                }
            }
        });
        if big(ui, Icon::Zoom100, "100%", false, true).clicked() {
            cmds.push(Cmd::Zoom(1.0));
        }
        column(ui, |ui| {
            if small(ui, Icon::OnePage, "One Page", false, true).clicked() {
                cmds.push(Cmd::ZoomOnePage);
            }
            if small_c(ui, Icon::MultiPage, "Multiple Pages", false, true, app.multi_page).clicked() {
                cmds.push(Cmd::MultiPage);
            }
            if small(ui, Icon::PageWidth, "Page Width", false, true).clicked() {
                cmds.push(Cmd::ZoomPageWidth);
            }
        });
    });
    group(ui, "Window", |ui| super::views::window_group(app, ui, cmds));
}

fn help(ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    group(ui, "Help", |ui| {
        if big(ui, Icon::Help, "Help", false, true).on_hover_text(tr("Help and keyboard shortcuts (F1)")).clicked() {
            cmds.push(Cmd::HelpWindow);
        }
        if big(ui, Icon::Contact, "Contact\nSupport", false, true).on_hover_text(tr("Opens a new GitHub issue in your browser, with the app version and system filled in")).clicked() {
            cmds.push(Cmd::ContactSupport);
        }
        if big(ui, Icon::Training, "Show\nTraining", false, true).on_hover_text(tr("A guided tour of the ribbon")).clicked() {
            cmds.push(Cmd::StartTour);
        }
    });
}

// ---------------------------------------------------------------------------
// Insert → Page Number gallery

fn page_number_menu(app: &App, r: &Response, cmds: &mut Vec<Cmd>) {
    use rusty_document_writer::pagenum::{self, Group, Place};
    egui::Popup::from_toggle_button_response(r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        let id = Id::NULL.with("pagenum-place");
        let mut place: Place = ui.data(|d| d.get_temp(id)).unwrap_or(Place::Bottom);
        let width = 400.0;
        ui.set_width(width);
        ui.horizontal(|ui| {
            for (p, label) in [(Place::Bottom, "Bottom of Page"), (Place::Top, "Top of Page")] {
                if ui.selectable_label(place == p, tr(label)).clicked() {
                    place = p;
                }
            }
        });
        ui.data_mut(|d| d.insert_temp(id, place));
        ui.separator();
        egui::ScrollArea::vertical().max_height(440.0).show(ui, |ui| {
            let col_w = (width - 6.0) / 2.0;
            for group in Group::ALL {
                ui.label(egui::RichText::new(tr(group.label())).size(11.5).strong().color(pal().text_dim));
                let styles: Vec<_> = pagenum::STYLES.iter().filter(|s| s.group == group).collect();
                for pair in styles.chunks(2) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for st in pair {
                            let (rect, resp) = ui.allocate_exact_size(vec2(col_w, 62.0), Sense::click());
                            if resp.hovered() {
                                ui.painter().rect_filled(rect, 3.0, pal().hover);
                            }
                            let tile = Rect::from_min_size(rect.min + vec2(4.0, 4.0), vec2(rect.width() - 8.0, 38.0));
                            paint_page_number_preview(ui, tile, st, place);
                            let label = ui.painter().layout(tr(st.name).to_string(), theme::ui_font(11.5), pal().text, tile.width());
                            ui.painter().galley(pos2(tile.left(), tile.bottom() + 3.0), label, pal().text);
                            let resp = resp.on_hover_text(tr(st.name));
                            if resp.clicked() {
                                cmds.push(Cmd::PageNumber(st.id, place));
                                ui.close();
                            }
                        }
                    });
                }
                ui.add_space(4.0);
            }
        });
        ui.separator();
        // Ornament art around the number on this page only (a Styling Brush layer).
        ui.label(egui::RichText::new(tr("Template page number (this page)")).size(11.5).color(pal().text_dim));
        ui.horizontal_wrapped(|ui| {
            for (id, name, group) in rusty_document_writer::ornaments::KINDS {
                if *group == "Page number ornaments" && ui.button(tr(name)).clicked() {
                    cmds.push(Cmd::TemplatePageNumber(id));
                    ui.close();
                }
            }
        });
        ui.separator();
        ui.label(egui::RichText::new(tr("Number format")).size(11.5).color(pal().text_dim));
        let cur = app.doc.page_number_format();
        ui.horizontal_wrapped(|ui| {
            for (fmt, label) in pagenum::FORMATS {
                if ui.selectable_label(cur == *fmt, *label).clicked() {
                    cmds.push(Cmd::PageNumberFormat(fmt));
                }
            }
        });
        ui.separator();
        // Page numbering of the section holding the caret.
        ui.label(egui::RichText::new(tr("Page numbering")).size(11.5).color(pal().text_dim));
        let idx = app.caret.path.first().copied().unwrap_or(0);
        let start = app.doc.page_number_start(idx);
        if ui.radio(start.is_none(), tr("Continue from previous section")).clicked() && start.is_some() {
            cmds.push(Cmd::PageNumberStart(None));
        }
        ui.horizontal(|ui| {
            if ui.radio(start.is_some(), tr("Start at:")).clicked() && start.is_none() {
                cmds.push(Cmd::PageNumberStart(Some(1)));
            }
            let mut n = start.unwrap_or(1);
            if ui.add_enabled(start.is_some(), egui::DragValue::new(&mut n).range(0..=9999)).changed() {
                cmds.push(Cmd::PageNumberStart(Some(n)));
            }
        });
        ui.separator();
        let has = app.doc.has_page_numbers();
        if ui.add_enabled(has, egui::Button::new(tr("Remove Page Numbers")).frame(false).min_size(vec2(ui.min_rect().width().max(150.0), 24.0))).clicked() {
            cmds.push(Cmd::RemovePageNumbers);
            ui.close();
        }
    });
}

/// A miniature page edge showing where and how the number will appear. Styles in the outside
/// corner show a two-page spread (left page numbered on the left).
fn paint_page_number_preview(ui: &Ui, tile: Rect, st: &rusty_document_writer::pagenum::PnStyle, place: rusty_document_writer::pagenum::Place) {
    use rusty_document_writer::pagenum::Align as PA;
    if st.align == PA::Outside {
        let half = (tile.width() - 4.0) / 2.0;
        let l = Rect::from_min_size(tile.min, vec2(half, tile.height()));
        let r = Rect::from_min_size(tile.min + vec2(half + 4.0, 0.0), vec2(half, tile.height()));
        paint_page_number_page(ui, l, st, place, PA::Left, 8.0, "2");
        paint_page_number_page(ui, r, st, place, PA::Right, 8.0, "3");
    } else {
        paint_page_number_page(ui, tile, st, place, st.align, 16.0, "1");
    }
}

fn paint_page_number_page(ui: &Ui, tile: Rect, st: &rusty_document_writer::pagenum::PnStyle, place: rusty_document_writer::pagenum::Place, align: rusty_document_writer::pagenum::Align, margin: f32, n: &str) {
    use rusty_document_writer::pagenum::{Align as PA, Place};
    let p = ui.painter();
    p.rect_filled(tile, 2.0, Color32::WHITE);
    let inner = tile.shrink2(vec2(margin, 0.0));
    let accent = Color32::from_rgb(0x15, 0x60, 0x82);
    let rule = Color32::from_gray(0xA6);
    let ink = Color32::from_gray(0x20);
    let grey = Color32::from_gray(0x7F);
    // Body text hint on the side away from the number.
    let (num_y, text_y0) = match place {
        Place::Bottom => (tile.bottom() - 11.0, tile.top() + 6.0),
        Place::Top => (tile.top() + 11.0, tile.bottom() - 14.0),
    };
    for i in 0..2 {
        let y = text_y0 + i as f32 * 5.0;
        let w = if i == 1 { inner.width() * 0.6 } else { inner.width() };
        p.hline(inner.left()..=(inner.left() + w), y, Stroke::new(2.0, Color32::from_gray(0xE2)));
    }
    let f = theme::ui_font(9.5);
    let b = theme::bold_font(9.5);
    let white = Color32::WHITE;
    // (text, font, colour) pieces laid out side by side.
    let pieces: Vec<(String, egui::FontId, Color32)> = match st.id {
        "brackets" => vec![("[1]".into(), f.clone(), ink)],
        "dashes" => vec![("— 1 —".into(), f.clone(), ink)],
        "dots" => vec![("•  ".into(), f.clone(), grey), ("1".into(), f.clone(), ink), ("  •".into(), f.clone(), grey)],
        "pipes" => vec![("|  ".into(), f.clone(), grey), ("1".into(), f.clone(), ink), ("  |".into(), f.clone(), grey)],
        "thick_line" => vec![("1".into(), b.clone(), accent)],
        "page_x" => vec![(format!("{} 1", tr("Page")), f.clone(), ink)],
        "side_bar" => vec![(tr("Page").to_string(), f.clone(), grey), ("  |  ".into(), b.clone(), accent), ("1".into(), b.clone(), ink)],
        "running" => vec![(tr("Chapter title").to_string(), theme::ui_font(9.0), grey), ("  ·  1".into(), f.clone(), ink)],
        "x_of_y_bold" => vec![(format!("{} ", tr("Page")), f.clone(), ink), ("1".into(), b.clone(), ink), (format!(" {} ", tr("of")), f.clone(), ink), ("3".into(), b.clone(), ink)],
        "x_of_y_accent" => vec![(format!("{} 1 {} 3", tr("Page"), tr("of")), f.clone(), accent)],
        "x_slash_y" => vec![("1".into(), f.clone(), ink), (" / ".into(), f.clone(), grey), ("3".into(), f.clone(), ink)],
        "circle" | "rounded_tab" => vec![("1".into(), b.clone(), white)],
        "accent_block" => vec![("  1  ".into(), b.clone(), white)],
        "big_corner" => vec![(n.into(), theme::ui_font(17.0), accent)],
        "book" => vec![(n.into(), f.clone(), Color32::from_gray(0x40))],
        _ => vec![("1".into(), f.clone(), ink)],
    };
    let galleys: Vec<_> = pieces.into_iter().map(|(t, font, c)| p.layout_no_wrap(t, font, c)).collect();
    let text_w: f32 = galleys.iter().map(|g| g.size().x).sum();
    let text_h = galleys.iter().map(|g| g.size().y).fold(0.0, f32::max);
    // Flourishes: the pack's band halves either side, drawn as tapering strokes in its ink.
    let pack = st.pack();
    let band = if pack.is_some() { (inner.width() - text_w - 12.0).max(8.0) / 2.0 } else { 0.0 };
    let total = text_w + 2.0 * band + if pack.is_some() { 12.0 } else { 0.0 };
    let mut x = match align {
        PA::Left => inner.left(),
        PA::Center => inner.center().x - total / 2.0,
        _ => inner.right() - total,
    };
    let num_rect = Rect::from_min_size(pos2(x + band + if pack.is_some() { 6.0 } else { 0.0 }, num_y - text_h / 2.0), vec2(text_w, text_h));
    match st.id {
        "circle" => {
            p.circle_filled(num_rect.center(), 8.0, accent);
        }
        "rounded_tab" => {
            let r = Rect::from_center_size(num_rect.center(), vec2(22.0, 12.0));
            p.rect_filled(r, 4.0, accent);
        }
        "accent_block" => {
            p.rect_filled(num_rect.expand2(vec2(0.0, 1.0)), 0.0, accent);
        }
        _ => {}
    }
    if let Some(pk) = pack {
        let c = u32::from_str_radix(pk.ink, 16).unwrap_or(0);
        let ink = Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8);
        for (x0, x1, thin_at_x0) in [(x, x + band, true), (x + band + 12.0 + text_w, x + total, false)] {
            let n = 16;
            let pt = |i: usize, s: f32| {
                let t = i as f32 / n as f32;
                let w = if thin_at_x0 { t } else { 1.0 - t };
                pos2(x0 + (x1 - x0) * t, num_y + s * (0.3 + 1.2 * w))
            };
            let mut poly: Vec<egui::Pos2> = (0..=n).map(|i| pt(i, -1.0)).collect();
            poly.extend((0..=n).rev().map(|i| pt(i, 1.0)));
            p.add(egui::Shape::convex_polygon(poly, ink, Stroke::NONE));
            p.circle_filled(pos2(if thin_at_x0 { x1 - 2.0 } else { x0 + 2.0 }, num_y), 1.6, ink);
        }
        x += band + 6.0;
    }
    for g in galleys {
        let w = g.size().x;
        p.galley(pos2(x, num_y - g.size().y / 2.0), g, ink);
        x += w;
    }
    // Decorative rules on the side facing the body text.
    let toward_body = if place == Place::Bottom { -8.0 } else { 8.0 };
    match st.id {
        "thin_line" => {
            // Inset like the real rule (1" of 6.5" text width per side), swelling toward the middle.
            let inset = inner.width() * (1.0 / 6.5);
            let (x0, x1, y) = (inner.left() + inset, inner.right() - inset, num_y + toward_body);
            let n = 24;
            let pt = |i: usize, sign: f32| {
                let t = i as f32 / n as f32;
                let half = (0.3 + 1.1 * (std::f32::consts::PI * t).sin()) / 2.0;
                pos2(x0 + (x1 - x0) * t, y + sign * half)
            };
            let mut poly: Vec<egui::Pos2> = (0..=n).map(|i| pt(i, -1.0)).collect();
            poly.extend((0..=n).rev().map(|i| pt(i, 1.0)));
            p.add(egui::Shape::convex_polygon(poly, rule, Stroke::NONE));
        }
        "thick_line" => {
            p.hline(inner.x_range(), num_y + toward_body, Stroke::new(3.0, accent));
        }
        "x_of_y_accent" => {
            p.hline(inner.x_range(), num_y + toward_body, Stroke::new(2.0, accent));
        }
        "book" => {
            p.hline(inner.x_range(), num_y + toward_body, Stroke::new(0.7, Color32::from_gray(0xBF)));
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Status bar

pub fn status_bar(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    let full = ui.max_rect();
    let bar = Rect::from_min_max(pos2(full.left(), full.bottom() - STATUS_H), full.right_bottom());
    let p = ui.painter().clone();
    p.rect_filled(bar, 0.0, pal().bg);
    // Right-click anywhere on the bar to choose what it shows, as in Word.
    let bar_resp = ui.interact(bar, Id::NULL.with("status-bar"), Sense::click());
    bar_resp.context_menu(|ui| {
        let mut s = app.settings.clone();
        ui.label(egui::RichText::new(tr("Customize Status Bar")).small().color(pal().text_dim));
        ui.checkbox(&mut s.status_page, tr("Page Number"));
        ui.checkbox(&mut s.status_words, tr("Word Count"));
        ui.checkbox(&mut s.status_language, tr("Language"));
        ui.checkbox(&mut s.status_accessibility, tr("Accessibility Checker"));
        ui.checkbox(&mut s.status_view, tr("View Shortcuts"));
        ui.checkbox(&mut s.status_zoom, tr("Zoom Slider"));
        ui.separator();
        if ui.button(tr("Hide the status bar")).clicked() {
            s.show_status_bar = false;
            ui.close();
        }
        if s != app.settings {
            app.change_settings(|x| *x = s);
        }
    });
    let y = bar.center().y;
    let pages = app.layout.as_ref().map(|l| l.pages.len()).unwrap_or(1);
    let cur_page = app.locate(&app.caret).map(|(p, _)| p + 1).unwrap_or(1);
    let words = app.word_count();
    let mut x = bar.left() + 12.0;
    let st = &app.settings;
    let shown = [st.status_page, st.status_words, st.status_language, st.status_accessibility];
    let words_text = if words == 1 { tr("1 word").to_string() } else { tf("{} words", &[&words]) };
    let items = [tf("Page {} of {}", &[&cur_page, &pages]), words_text, tr("English (United States)").into(), tr("Accessibility: Good to go").into()];
    for (i, t) in items.iter().enumerate().filter(|(i, _)| shown[*i]) {
        let rect = Rect::from_min_size(pos2(x - 4.0, bar.top() + 2.0), vec2(text_width(ui, t, 12.0) + 8.0, STATUS_H - 4.0));
        let r = ui.interact(rect, Id::NULL.with(("status", i)), Sense::click());
        if r.hovered() {
            p.rect_filled(rect, 2.0, pal().hover);
        }
        if i == 1 && r.clicked() {
            cmds.push(Cmd::WordCount);
        }
        p.text(pos2(x, y), Align2::LEFT_CENTER, t, theme::ui_font(12.0), pal().text_dim);
        x += text_width(ui, t, 12.0) + 24.0;
    }
    // Right side: zoom.
    let (show_zoom, show_view) = (app.settings.status_zoom, app.settings.status_view);
    let mut rx = bar.right() - 12.0;
    if show_zoom {
        let pct = format!("{}%", (app.zoom * 100.0).round() as i32);
        p.text(pos2(rx, y), Align2::RIGHT_CENTER, &pct, theme::ui_font(12.0), pal().text_dim);
        rx -= 50.0;
        let plus = Rect::from_center_size(pos2(rx, y), vec2(16.0, 16.0));
        if ui.interact(plus, Id::NULL.with("zplus"), Sense::click()).clicked() {
            cmds.push(Cmd::Zoom(((app.zoom * 10.0).round() + 1.0) / 10.0));
        }
        p.text(plus.center(), Align2::CENTER_CENTER, "+", theme::ui_font(15.0), pal().text_dim);
        let slider = Rect::from_min_max(pos2(rx - 120.0, y - 6.0), pos2(rx - 12.0, y + 6.0));
        p.hline(slider.x_range(), y, Stroke::new(1.0, pal().text_dim));
        p.vline(slider.center().x, (y - 4.0)..=(y + 4.0), Stroke::new(1.0, pal().text_dim));
        // Map 10%..100% to the left half and 100%..500% to the right half.
        let t = if app.zoom <= 1.0 { (app.zoom - 0.1) / 0.9 * 0.5 } else { 0.5 + (app.zoom - 1.0) / 4.0 * 0.5 };
        let kx = slider.left() + t.clamp(0.0, 1.0) * slider.width();
        p.rect_filled(Rect::from_center_size(pos2(kx, y), vec2(4.0, 12.0)), 1.0, pal().text);
        let sr = ui.interact(slider.expand(4.0), Id::NULL.with("zslider"), Sense::click_and_drag());
        if let (true, Some(pos)) = (sr.dragged() || sr.clicked(), sr.interact_pointer_pos()) {
            let t = ((pos.x - slider.left()) / slider.width()).clamp(0.0, 1.0);
            let z = if t <= 0.5 { 0.1 + t / 0.5 * 0.9 } else { 1.0 + (t - 0.5) / 0.5 * 4.0 };
            cmds.push(Cmd::Zoom((z * 100.0).round() / 100.0));
        }
        let minus = Rect::from_center_size(pos2(slider.left() - 12.0, y), vec2(16.0, 16.0));
        if ui.interact(minus, Id::NULL.with("zminus"), Sense::click()).clicked() {
            cmds.push(Cmd::Zoom(((app.zoom * 10.0).round() - 1.0).max(1.0) / 10.0));
        }
        p.text(minus.center(), Align2::CENTER_CENTER, "–", theme::ui_font(15.0), pal().text_dim);
        rx = minus.left() - 14.0;
    }
    if !show_view {
        return;
    }
    // View buttons.
    use super::views::ViewMode;
    for (i, (ic, mode, tip)) in [(Icon::WebLayout, ViewMode::Web, "Web Layout"), (Icon::PrintLayout, ViewMode::Print, "Print Layout"), (Icon::ReadMode, ViewMode::Read, "Read Mode")].into_iter().enumerate() {
        let r = Rect::from_center_size(pos2(rx - 14.0, y), vec2(26.0, 20.0));
        let resp = ui.interact(r, Id::NULL.with(("status-view", i)), Sense::click()).on_hover_text(tr(tip));
        if app.view == mode {
            p.rect_filled(r, 2.0, pal().checked);
        } else if resp.hovered() {
            p.rect_filled(r, 2.0, pal().hover);
        }
        if resp.clicked() {
            cmds.push(Cmd::SetView(mode));
        }
        icons::paint(&p, ic, r.shrink2(vec2(6.0, 3.0)), pal().text_dim);
        rx -= 30.0;
    }
    let focus = tr("Focus");
    p.text(pos2(rx - 8.0, y), Align2::RIGHT_CENTER, focus, theme::ui_font(12.0), pal().text_dim);
    icons::paint(&p, Icon::Focus, Rect::from_center_size(pos2(rx - 18.0 - text_width(ui, focus, 12.0), y), vec2(14.0, 14.0)), pal().text_dim);
}
