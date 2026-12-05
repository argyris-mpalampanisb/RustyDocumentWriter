//! View tab: Read Mode, Print Layout, Web Layout, Outline and Draft, Multiple Pages,
//! Gridlines, and the Window group (New Window, Arrange All, Split, Switch Windows).

use super::icons::Icon;
use super::ribbon::{big_c, menu_item, small};
use super::theme::{self, *};
use super::{tf, tr, App, Cmd, Tab};
use egui::{pos2, vec2, Align2, Rect, Sense, Stroke, Ui};
use rusty_document_writer::edit::{self, Pos};
use rusty_document_writer::layout::{self, Story, ViewGeom};
use rusty_document_writer::xml::Element;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewMode {
    Read,
    #[default]
    Print,
    Web,
    Outline,
    Draft,
}

/// Read Mode settings: the first page of the screen shown, column width
/// (0 narrow, 1 default, 2 wide), page colour (0 none, 1 sepia, 2 inverse) and
/// whether the real pages are shown (Paper Layout) instead of reflowed columns.
#[derive(Clone, Debug, Default)]
pub struct ReadState {
    pub page: usize,
    pub width: u8,
    pub color: u8,
    pub paper: bool,
    /// Mouse wheel travel not turned into a page turn yet.
    pub wheel: f32,
}

impl App {
    /// The page geometry the current view lays the text out on (`None` = the document's own).
    pub fn view_geom(&self) -> Option<ViewGeom> {
        let k = self.zoom * 96.0 / 72.0;
        let snap = |v: f32| (v / 4.0).floor() * 4.0;
        match self.view {
            ViewMode::Print | ViewMode::Draft => None,
            ViewMode::Web | ViewMode::Outline => {
                let w = snap(((self.view_width - 2.0) / k).max(160.0));
                Some(ViewGeom { width: w, height: 1400.0, margins: (0.0, 18.0, 0.0, if self.view == ViewMode::Outline { 12.0 } else { 18.0 }) })
            }
            ViewMode::Read if self.read.paper => None,
            ViewMode::Read => {
                let col = [340.0, 470.0, 620.0][self.read.width.min(2) as usize];
                let avail = ((self.view_width - 120.0) / k).max(200.0);
                let w = snap((col + 72.0_f32).min(avail));
                let h = snap(((self.view_height - 52.0) / k).max(160.0));
                Some(ViewGeom { width: w, height: h, margins: (36.0, 36.0, 36.0, 36.0) })
            }
        }
    }

    /// Read Mode: how many pages one screen shows.
    pub fn read_per_screen(&self) -> usize {
        let k = self.zoom * 96.0 / 72.0;
        let Some(p) = self.layout.as_ref().and_then(|l| l.pages.first()) else { return 1 };
        (((self.view_width - 120.0 + 24.0) / (p.width * k + 24.0)).floor() as usize).clamp(1, 3)
    }

    pub fn set_view(&mut self, v: ViewMode) {
        if v == self.view {
            return;
        }
        if v == ViewMode::Read {
            // Start on the screen that shows the caret.
            self.read.page = self.locate(&self.caret).map(|(pi, _)| pi).unwrap_or(0);
            self.read.wheel = 0.0;
        }
        if self.view == ViewMode::Outline && self.tab == Tab::Outlining {
            self.tab = Tab::Home;
        }
        if v == ViewMode::Outline {
            self.tab = Tab::Outlining;
        }
        self.view = v;
        self.layout_dirty = true;
        self.textures.clear();
        self.scroll_to_caret = true;
    }

    /// Read Mode page turn by whole screens (`dir` = -1 / +1), or to the first/last screen.
    pub fn read_turn(&mut self, dir: i32) {
        let n = self.read_per_screen();
        let pages = self.layout.as_ref().map(|l| l.pages.len()).unwrap_or(1);
        let cur = self.read.page / n * n;
        self.read.page = match dir {
            i32::MIN => 0,
            i32::MAX => (pages.saturating_sub(1)) / n * n,
            d if d < 0 => cur.saturating_sub(n),
            _ => (cur + n).min(pages.saturating_sub(1) / n * n),
        };
    }

    /// The drawing grid from settings.xml (horizontal, vertical spacing in points).
    pub fn read_grid_spacing(&mut self) {
        let st = self.doc.aux_root("settings");
        let tw = |name: &str| st.child(name).and_then(|e| e.attr("w:val")).and_then(|v| v.parse::<f32>().ok()).map(|v| v / 20.0).filter(|v| *v >= 1.0);
        let every = |name: &str| st.child(name).and_then(|e| e.attr("w:val")).and_then(|v| v.parse::<f32>().ok()).filter(|v| *v >= 1.0).unwrap_or(1.0);
        let h = tw("w:drawingGridHorizontalSpacing").unwrap_or(9.0) * every("w:displayHorizontalDrawingGridEvery");
        let v = tw("w:drawingGridVerticalSpacing").unwrap_or(9.0) * every("w:displayVerticalDrawingGridEvery");
        self.grid_spacing = (h, v);
    }

    // ---------------------------------------------------------------- outline

    /// Outlining: set the outline level of the selected paragraphs (0 = Heading 1 … 8,
    /// 9 = body text) by giving them the matching Heading style.
    pub fn outline_set_level(&mut self, f: &dyn Fn(Option<u8>) -> Option<u8>) {
        let (a, b) = self.sel();
        if a.story != Story::Body {
            return;
        }
        self.checkpoint("para");
        let res_levels: Vec<(usize, Option<u8>)> = {
            let res = self.doc.resolver();
            (a.path[0]..=b.path[0]).filter_map(|i| self.doc.body.get(i).map(|blk| (i, layout::block_outline_level(&res, blk)))).collect()
        };
        let mut styles = Vec::new();
        for (i, cur) in res_levels {
            if !matches!(self.doc.body[i], rusty_document_writer::model::Block::Paragraph(_)) {
                continue;
            }
            let new = f(cur);
            if new == cur {
                continue;
            }
            let style = match new {
                Some(l) => format!("Heading{}", l + 1),
                None => "Normal".to_string(),
            };
            styles.push(style.clone());
            if let rusty_document_writer::model::Block::Paragraph(p) = &mut self.doc.body[i] {
                let ppr = p.ppr_mut();
                ppr.remove_child("w:outlineLvl");
                if style == "Normal" {
                    ppr.remove_child("w:pStyle");
                } else {
                    ppr.set_child(Element::new("w:pStyle").with_attr("w:val", &style), rusty_document_writer::props::PPR_ORDER);
                }
            }
        }
        let ids: Vec<&str> = styles.iter().map(String::as_str).filter(|s| *s != "Normal").collect();
        rusty_document_writer::references::ensure_styles(&mut self.doc, &ids);
        self.outline.collapsed.clear();
        self.invalidate();
        self.update_toolbar();
    }

    /// The body blocks a heading carries (itself and everything under it) when collapsed,
    /// else just the selected paragraphs: (first, last).
    fn outline_unit(&self) -> Option<(usize, usize)> {
        let (a, b) = self.sel();
        if a.story != Story::Body {
            return None;
        }
        let (s, mut e) = (a.path[0], b.path[0]);
        let res = self.doc.resolver();
        if s == e
            && self.outline.collapsed.contains(&s)
            && let Some(l) = self.doc.body.get(s).and_then(|blk| layout::block_outline_level(&res, blk))
        {
            while e + 1 < self.doc.body.len() && layout::block_outline_level(&res, &self.doc.body[e + 1]).is_none_or(|m| m > l) {
                e += 1;
            }
        }
        Some((s, e))
    }

    /// Outlining ▸ Move Up / Move Down: the selected paragraphs (or a collapsed heading
    /// with its text) jump over the visible block above or below (with whatever is
    /// collapsed under it).
    pub fn outline_move(&mut self, up: bool) {
        let Some((s, e)) = self.outline_unit() else { return };
        // Blocks shown in the outline right now.
        let mut visible: Vec<usize> = self.layout.as_ref().map(|l| l.pages.iter().flat_map(|p| p.lines.iter()).filter(|li| li.story == Story::Body).map(|li| li.path[0]).collect()).unwrap_or_default();
        visible.sort_unstable();
        visible.dedup();
        let len = self.doc.body.len();
        // The other unit: [t0, t1].
        let (t0, t1) = if up {
            let Some(&t0) = visible.iter().rev().find(|&&v| v < s) else { return };
            (t0, s - 1)
        } else {
            let Some(&t0) = visible.iter().find(|&&v| v > e) else { return };
            let t1 = visible.iter().find(|&&v| v > t0).map(|v| v - 1).unwrap_or(len - 1);
            (t0, t1)
        };
        self.checkpoint("move");
        let (a0, a1, b0, b1) = if up { (t0, t1, s, e) } else { (s, e, t0, t1) };
        // Swap the ranges [a0, a1] and [b0, b1] (adjacent: a1 + 1 == b0).
        let second: Vec<_> = self.doc.body.drain(b0..=b1).collect();
        let nb = second.len();
        for (k, blk) in second.into_iter().enumerate() {
            self.doc.body.insert(a0 + k, blk);
        }
        let na = a1 + 1 - a0;
        let map = |i: usize| -> usize {
            if i >= a0 && i <= a1 {
                i + nb
            } else if i >= b0 && i <= b1 {
                i - na
            } else {
                i
            }
        };
        let shift = |p: &Pos| -> Pos {
            let mut q = p.clone();
            if q.story == Story::Body && !q.path.is_empty() {
                q.path[0] = map(q.path[0]);
            }
            q
        };
        self.caret = shift(&self.caret);
        self.anchor = shift(&self.anchor);
        self.outline.collapsed = self.outline.collapsed.iter().map(|&c| map(c)).collect();
        self.invalidate();
    }

    /// Outlining ▸ Expand / Collapse the heading at the caret (one level at a time).
    pub fn outline_expand(&mut self, expand: bool) {
        let i = match self.caret.story {
            Story::Body => self.caret.path[0],
            _ => return,
        };
        let res = self.doc.resolver();
        // Body text collapses its heading.
        let mut h = i;
        while layout::block_outline_level(&res, &self.doc.body[h]).is_none() {
            if h == 0 {
                return;
            }
            h -= 1;
        }
        if expand {
            self.outline.collapsed.remove(&h);
        } else {
            self.outline.collapsed.insert(h);
            if h != i {
                self.set_caret(Pos::body(vec![h], 0), false);
            }
        }
        self.layout_dirty = true;
    }
}

// ---------------------------------------------------------------- ribbon: View tab

pub fn views_group(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    let v = app.view;
    if big_c(ui, Icon::ReadMode, "Read\nMode", false, true, v == ViewMode::Read).on_hover_text(tr("Read the document with the ribbon out of the way")).clicked() {
        cmds.push(Cmd::SetView(ViewMode::Read));
    }
    if big_c(ui, Icon::PrintLayout, "Print\nLayout", false, true, v == ViewMode::Print).clicked() {
        cmds.push(Cmd::SetView(ViewMode::Print));
    }
    if big_c(ui, Icon::WebLayout, "Web\nLayout", false, true, v == ViewMode::Web).on_hover_text(tr("See the document as a web page: the text wraps to the window")).clicked() {
        cmds.push(Cmd::SetView(ViewMode::Web));
    }
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(1.0, 1.0);
        ui.add_space(1.0);
        if super::ribbon::small_c(ui, Icon::Outline, "view\u{4}Outline", false, true, v == ViewMode::Outline).clicked() {
            cmds.push(Cmd::SetView(ViewMode::Outline));
        }
        if super::ribbon::small_c(ui, Icon::Draft, "Draft", false, true, v == ViewMode::Draft).on_hover_text(tr("Just the text: no headers, footers or margins")).clicked() {
            cmds.push(Cmd::SetView(ViewMode::Draft));
        }
    });
}

pub fn window_group(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(1.0, 1.0);
        ui.add_space(1.0);
        if small(ui, Icon::NewWindow, "New Window", false, true).on_hover_text(tr("Open a second window on this document")).clicked() {
            cmds.push(Cmd::NewWindow);
        }
        if small(ui, Icon::ArrangeAll, "Arrange All", false, true).on_hover_text(tr("Stack the open windows so you can see them all")).clicked() {
            cmds.push(Cmd::ArrangeAll);
        }
        let label = if app.split.is_some() { "Remove Split" } else { "Split" };
        if super::ribbon::small_c(ui, Icon::Split, label, false, true, app.split.is_some()).on_hover_text(tr("See two parts of the document at once")).clicked() {
            cmds.push(Cmd::Split);
        }
    });
    let r = big_c(ui, Icon::SwitchWindows, "Switch\nWindows", true, true, false);
    egui::Popup::from_toggle_button_response(&r).show(|ui| {
        ui.set_min_width(220.0);
        let title = app.doc.title();
        let all: Vec<usize> = std::iter::once(0).chain(app.windows.iter().map(|w| *w as usize)).collect();
        for (n, w) in all.iter().enumerate() {
            let name = if all.len() > 1 { format!("{} {}:{}", n + 1, title, n + 1) } else { format!("1 {title}") };
            if menu_item(ui, &name) {
                cmds.push(Cmd::FocusWindow(*w));
                ui.close();
            }
        }
    });
}

// ---------------------------------------------------------------- ribbon: Outlining tab

pub fn outlining_tab(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    let cur = {
        let res = app.doc.resolver();
        match app.caret.story {
            Story::Body => app.doc.body.get(app.caret.path[0]).and_then(|b| layout::block_outline_level(&res, b)),
            _ => None,
        }
    };
    super::ribbon::group_pub(ui, "Outline Tools", |ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(egui::RichText::new("«").size(15.0)).min_size(vec2(26.0, 22.0))).on_hover_text(tr("Promote to Heading 1")).clicked() {
                    cmds.push(Cmd::OutlineLevel(Some(0)));
                }
                if ui.add(egui::Button::new(egui::RichText::new("‹").size(15.0)).min_size(vec2(26.0, 22.0))).on_hover_text(tr("Promote")).clicked() {
                    cmds.push(Cmd::OutlinePromote(true));
                }
                let shown = match cur {
                    Some(l) => tf("Level {}", &[&(l + 1)]),
                    None => tr("Body Text").to_string(),
                };
                egui::ComboBox::from_id_salt("outline-level").width(110.0).selected_text(shown).show_ui(ui, |ui| {
                    for l in 0..9u8 {
                        if ui.selectable_label(cur == Some(l), tf("Level {}", &[&(l + 1)])).clicked() {
                            cmds.push(Cmd::OutlineLevel(Some(l)));
                        }
                    }
                    if ui.selectable_label(cur.is_none(), tr("Body Text")).clicked() {
                        cmds.push(Cmd::OutlineLevel(None));
                    }
                });
                if ui.add(egui::Button::new(egui::RichText::new("›").size(15.0)).min_size(vec2(26.0, 22.0))).on_hover_text(tr("Demote")).clicked() {
                    cmds.push(Cmd::OutlinePromote(false));
                }
                if ui.add(egui::Button::new(egui::RichText::new("»").size(15.0)).min_size(vec2(26.0, 22.0))).on_hover_text(tr("Demote to Body Text")).clicked() {
                    cmds.push(Cmd::OutlineLevel(None));
                }
            });
            ui.horizontal(|ui| {
                if ui.button(tr("▲ Move Up")).clicked() {
                    cmds.push(Cmd::OutlineMove(true));
                }
                if ui.button(tr("▼ Move Down")).clicked() {
                    cmds.push(Cmd::OutlineMove(false));
                }
                if ui.button(tr("＋ Expand")).clicked() {
                    cmds.push(Cmd::OutlineExpand(true));
                }
                if ui.button(tr("－ Collapse")).clicked() {
                    cmds.push(Cmd::OutlineExpand(false));
                }
            });
            ui.horizontal(|ui| {
                ui.label(tr("Show Level:"));
                let lvl = app.outline.level;
                let shown = if lvl == 0 { tr("All Levels").to_string() } else { tf("Level {}", &[&lvl]) };
                egui::ComboBox::from_id_salt("outline-show").width(110.0).selected_text(shown).show_ui(ui, |ui| {
                    for l in 1..=9u8 {
                        if ui.selectable_label(lvl == l, tf("Level {}", &[&l])).clicked() {
                            cmds.push(Cmd::OutlineShowLevel(l));
                        }
                    }
                    if ui.selectable_label(lvl == 0, tr("All Levels")).clicked() {
                        cmds.push(Cmd::OutlineShowLevel(0));
                    }
                });
                let mut first = app.outline.first_line_only;
                if ui.checkbox(&mut first, tr("Show First Line Only")).changed() {
                    app.outline.first_line_only = first;
                    app.layout_dirty = true;
                }
            });
        });
    });
    super::ribbon::group_pub(ui, "Close", |ui| {
        if big_c(ui, Icon::PrintLayout, "Close\nOutline View", false, true, false).clicked() {
            cmds.push(Cmd::SetView(ViewMode::Print));
        }
    });
}

// ---------------------------------------------------------------- Read Mode

pub const READ_BAR_H: f32 = 34.0;

/// Read Mode's own slim toolbar (instead of the ribbon).
pub fn read_bar(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    let full = ui.max_rect();
    let (bar, _) = ui.allocate_exact_size(vec2(full.width(), READ_BAR_H), Sense::hover());
    ui.painter().rect_filled(bar, 0.0, pal().ribbon);
    ui.painter().hline(bar.x_range(), bar.bottom() - 0.5, Stroke::new(1.0, pal().sep));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(bar.shrink2(vec2(12.0, 4.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let ui = &mut child;
    ui.menu_button(tr("Tools"), |ui| {
        if menu_item(ui, "Find") {
            cmds.push(Cmd::Find);
            ui.close();
        }
        if menu_item(ui, "Read Aloud") {
            cmds.push(Cmd::ReadAloud);
            ui.close();
        }
    });
    ui.menu_button(tr("View"), |ui| {
        if menu_item(ui, "Edit Document") {
            cmds.push(Cmd::SetView(ViewMode::Print));
            ui.close();
        }
        let mut nav = app.show_nav;
        if ui.checkbox(&mut nav, tr("Navigation Pane")).changed() {
            cmds.push(Cmd::ToggleNav);
        }
        ui.separator();
        ui.menu_button(tr("Column Width"), |ui| {
            for (i, l) in ["Narrow", "Default", "Wide"].iter().enumerate() {
                if ui.selectable_label(app.read.width == i as u8, tr(l)).clicked() {
                    app.read.width = i as u8;
                    app.layout_dirty = true;
                    ui.close();
                }
            }
        });
        ui.menu_button(tr("Page Color"), |ui| {
            for (i, l) in ["None", "Sepia", "Inverse"].iter().enumerate() {
                if ui.selectable_label(app.read.color == i as u8, tr(l)).clicked() {
                    app.read.color = i as u8;
                    app.textures.clear();
                    ui.close();
                }
            }
        });
        ui.menu_button(tr("Layout"), |ui| {
            if ui.selectable_label(!app.read.paper, tr("Column Layout")).clicked() {
                app.read.paper = false;
                app.layout_dirty = true;
                ui.close();
            }
            if ui.selectable_label(app.read.paper, tr("Paper Layout")).clicked() {
                app.read.paper = true;
                app.layout_dirty = true;
                ui.close();
            }
        });
    });
    ui.add_space(12.0);
    ui.label(egui::RichText::new(app.doc.title()).color(pal().text_dim));
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui.button(tr("✕ Exit Read Mode")).on_hover_text(tr("Esc")).clicked() {
            cmds.push(Cmd::SetView(ViewMode::Print));
        }
    });
}

pub fn read_keys(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    use egui::Key;
    let ctx = ui.ctx().clone();
    let pressed = |k: Key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
    if pressed(Key::Escape) {
        cmds.push(Cmd::SetView(ViewMode::Print));
    }
    if pressed(Key::ArrowRight) || pressed(Key::PageDown) || pressed(Key::Space) || pressed(Key::ArrowDown) {
        app.read_turn(1);
    }
    if pressed(Key::ArrowLeft) || pressed(Key::PageUp) || pressed(Key::ArrowUp) || pressed(Key::Backspace) {
        app.read_turn(-1);
    }
    if pressed(Key::Home) {
        app.read_turn(i32::MIN);
    }
    if pressed(Key::End) {
        app.read_turn(i32::MAX);
    }
}

/// Read Mode: page-turn arrows at the sides, the wheel turns pages, and the position below.
pub fn read_overlay(app: &mut App, ui: &mut Ui, painter: &egui::Painter, view: Rect, _cmds: &mut Vec<Cmd>) {
    let ctx = ui.ctx().clone();
    let pages = app.layout.as_ref().map(|l| l.pages.len()).unwrap_or(1).max(1);
    let n = app.read_per_screen();
    let screen = app.read.page.min(pages - 1) / n;
    let screens = pages.div_ceil(n);
    for (dir, x) in [(-1, view.left() + 34.0), (1, view.right() - 34.0)] {
        let enabled = if dir < 0 { screen > 0 } else { screen + 1 < screens };
        if !enabled {
            continue;
        }
        let r = Rect::from_center_size(pos2(x, view.center().y), vec2(40.0, 40.0));
        let resp = ui.interact(r, egui::Id::NULL.with(("read-turn", dir)), Sense::click());
        let fill = if resp.hovered() { pal().hover } else { pal().ribbon };
        painter.circle(r.center(), 19.0, fill, Stroke::new(1.0, pal().sep));
        let c = r.center();
        let d = dir as f32;
        painter.line(vec![pos2(c.x - 3.0 * d, c.y - 8.0), pos2(c.x + 4.0 * d, c.y), pos2(c.x - 3.0 * d, c.y + 8.0)], Stroke::new(2.0, pal().text));
        if resp.clicked() {
            app.read_turn(dir);
        }
    }
    // Wheel: one notch-ish of travel turns a page.
    if ui.rect_contains_pointer(view) {
        let d = ctx.input(|i| i.smooth_scroll_delta.y + i.smooth_scroll_delta.x);
        app.read.wheel += d;
        if app.read.wheel.abs() > 60.0 {
            app.read_turn(if app.read.wheel < 0.0 { 1 } else { -1 });
            app.read.wheel = 0.0;
        }
    }
    let label = tf("Screen {} of {}", &[&(screen + 1), &screens]);
    painter.text(pos2(view.center().x, view.bottom() - 6.0), Align2::CENTER_BOTTOM, label, theme::ui_font(12.0), pal().text_dim);
}

/// The caret's paragraph is hidden in the outline view (filtered or collapsed): find a
/// visible position to put it on.
pub fn outline_visible_caret(app: &mut App) {
    if app.view != ViewMode::Outline || app.caret.story != Story::Body {
        return;
    }
    if app.locate(&app.caret).is_some_and(|(_, l)| l.path == app.caret.path) {
        return;
    }
    let target = app.layout.as_ref().and_then(|l| {
        l.pages.iter().flat_map(|p| p.lines.iter()).rfind(|li| li.story == Story::Body && li.path <= app.caret.path).map(|li| li.path.clone())
    });
    if let Some(path) = target {
        let p = edit::clamp(&app.doc, &Pos::body(path, 0));
        app.caret = p.clone();
        app.anchor = p;
    }
}
