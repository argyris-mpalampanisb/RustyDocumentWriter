//! File ▸ Print: printer, copies, pages, sides, pages per sheet, and a preview.

use super::theme::{self, *};
use super::{files, tf, tr, App, Cmd, Dialog};
use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke, Ui};
use rusty_document_writer::layout::{self, Layout, LayoutOptions};
use rusty_document_writer::print::{self, PrintJob};
use std::collections::HashMap;

#[derive(Default)]
pub struct PrintState {
    /// The print preview drew page pictures this frame (keep them).
    pub preview_used: bool,
    /// Open File ▸ Print on the next frame (Ctrl+P).
    pub open: bool,
    pub job: PrintJob,
    /// (printers, default), looked up when the page is first shown.
    pub printers: Option<(Vec<String>, Option<String>)>,
    /// 0 = all pages, 1 = the current page, 2 = custom.
    pub which: u8,
    pub custom: String,
    pub page: usize,
    /// The pages as printed (the document's own geometry), for this layout version.
    layout: Option<(u64, Layout)>,
    tex: HashMap<usize, (egui::TextureHandle, u32, u64)>,
}


const SAVE_PDF: &str = "\u{1}pdf";

impl App {
    /// The document laid out as it prints (Print Layout, without the screen views' changes).
    fn print_layout(&mut self) -> &Layout {
        let v = self.layout_version;
        if self.print.layout.as_ref().is_none_or(|(lv, _)| *lv != v) {
            let opts = LayoutOptions { markup: self.markup, show_comments: false, ..Default::default() };
            let l = layout::layout_document(&self.doc, &self.fonts, &opts);
            self.print.layout = Some((v, l));
            self.print.tex.clear();
        }
        &self.print.layout.as_ref().unwrap().1
    }

    /// The pages chosen in Settings (indices).
    fn print_pages(&mut self) -> Result<Vec<usize>, String> {
        let total = self.print_layout().pages.len();
        match self.print.which {
            1 => {
                // The page with the caret, in print geometry.
                let caret = self.caret.clone();
                let l = self.print_layout();
                let pi = l
                    .pages
                    .iter()
                    .position(|p| p.lines.iter().any(|li| li.story == caret.story && li.path == caret.path && caret.off >= li.start && caret.off <= li.end))
                    .unwrap_or(0);
                Ok(vec![pi])
            }
            2 => print::parse_range(&self.print.custom, total),
            _ => Ok((0..total).collect()),
        }
    }

    /// File ▸ Print ▸ Print.
    pub fn print_now(&mut self) {
        if self.busy() {
            return;
        }
        if self.print.job.printer.as_deref() == Some(SAVE_PDF) {
            self.backstage = false;
            self.export();
            return;
        }
        let pages = match self.print_pages() {
            Ok(p) => p,
            Err(e) => {
                self.dialog = Dialog::Message(tr("Print").into(), e);
                return;
            }
        };
        let title = self.doc.title();
        let all = self.print_layout();
        let subset = Layout { pages: pages.iter().filter_map(|&i| all.pages.get(i).cloned()).collect(), outline: Vec::new() };
        let mut job = self.print.job.clone();
        job.title = title.clone();
        let label = tf("Printing “{}”…", &[&title]);
        self.start_job(label, move || {
            let tmp = std::env::temp_dir().join(format!("rdw-print-{}-{}.pdf", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)));
            let r = rusty_document_writer::pdf::export(&subset, &title, files::PDF_DPI, &tmp).and_then(|_| print::print_pdf(&tmp, &job));
            let _ = std::fs::remove_file(&tmp);
            files::Done::Printed(r)
        });
    }
}

/// The File ▸ Print page (inside the backstage content area).
pub fn page(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    if app.print.printers.is_none() {
        app.print.printers = Some(print::printers());
        if app.print.job.printer.is_none() {
            app.print.job.printer = app.print.printers.as_ref().and_then(|p| p.1.clone().or_else(|| p.0.first().cloned()));
        }
        if app.print.job.printer.is_none() {
            app.print.job.printer = Some(SAVE_PDF.into());
        }
    }
    let area = ui.max_rect();
    let left = Rect::from_min_max(area.min, pos2(area.left() + 320.0, area.bottom()));
    let right = Rect::from_min_max(pos2(left.right() + 30.0, area.top()), area.max);
    let mut lui = ui.new_child(egui::UiBuilder::new().max_rect(left));
    settings(app, &mut lui, cmds);
    if right.width() > 120.0 {
        preview(app, ui, right);
    }
}

fn settings(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    ui.label(egui::RichText::new(tr("Print")).size(26.0).color(pal().text));
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        let btn = egui::Button::new(egui::RichText::new(format!("🖶  {}", tr("Print"))).size(15.0)).min_size(vec2(110.0, 54.0));
        if ui.add(btn).clicked() {
            cmds.push(Cmd::Print);
        }
        ui.add_space(12.0);
        ui.vertical(|ui| {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(tr("Copies:"));
                ui.add(egui::DragValue::new(&mut app.print.job.copies).range(1..=999));
            });
        });
    });
    ui.add_space(16.0);
    ui.label(egui::RichText::new(tr("Printer")).strong());
    let (list, def) = app.print.printers.clone().unwrap_or_default();
    let name = |p: &str| -> String {
        if p == SAVE_PDF {
            tr("Save as PDF").to_string()
        } else if def.as_deref() == Some(p) {
            tf("{} (default)", &[&p])
        } else {
            p.to_string()
        }
    };
    let cur = app.print.job.printer.clone().unwrap_or_default();
    egui::ComboBox::from_id_salt("printer").width(300.0).selected_text(name(&cur)).show_ui(ui, |ui| {
        for p in list.iter().map(String::as_str).chain([SAVE_PDF]) {
            if ui.selectable_label(cur == p, name(p)).clicked() {
                app.print.job.printer = Some(p.to_string());
            }
        }
    });
    if list.is_empty() {
        ui.label(egui::RichText::new(tr("No printers found. Add one in your system's printer settings, or save as PDF.")).small().color(pal().text_dim));
    }
    if ui.small_button(tr("Refresh printers")).clicked() {
        app.print.printers = None;
    }
    let to_pdf = cur == SAVE_PDF;
    ui.add_space(16.0);
    ui.label(egui::RichText::new(tr("Settings")).strong());
    let which = ["Print All Pages", "Print Current Page", "Custom Print"];
    egui::ComboBox::from_id_salt("print-which").width(300.0).selected_text(tr(which[app.print.which as usize])).show_ui(ui, |ui| {
        for (i, w) in which.iter().enumerate() {
            ui.selectable_value(&mut app.print.which, i as u8, tr(w));
        }
    });
    ui.horizontal(|ui| {
        ui.label(tr("Pages:"));
        let r = ui.add(egui::TextEdit::singleline(&mut app.print.custom).desired_width(230.0).hint_text(tr("e.g. 1-3, 5")));
        if r.changed() && !app.print.custom.trim().is_empty() {
            app.print.which = 2;
        }
    });
    ui.add_enabled_ui(!to_pdf, |ui| {
        let sides = ["Print One Sided", "Print on Both Sides (flip on long edge)", "Print on Both Sides (flip on short edge)"];
        egui::ComboBox::from_id_salt("print-sides").width(300.0).selected_text(tr(sides[app.print.job.duplex as usize])).show_ui(ui, |ui| {
            for (i, w) in sides.iter().enumerate() {
                ui.selectable_value(&mut app.print.job.duplex, i as u8, tr(w));
            }
        });
        let col = if app.print.job.collate { "Collated" } else { "Uncollated" };
        egui::ComboBox::from_id_salt("print-collate").width(300.0).selected_text(tr(col)).show_ui(ui, |ui| {
            ui.selectable_value(&mut app.print.job.collate, true, tr("Collated"));
            ui.selectable_value(&mut app.print.job.collate, false, tr("Uncollated"));
        });
        let per = app.print.job.per_sheet;
        let label = |n: u32| if n == 1 { tr("1 Page Per Sheet").to_string() } else { tf("{} Pages Per Sheet", &[&n]) };
        egui::ComboBox::from_id_salt("print-per").width(300.0).selected_text(label(per)).show_ui(ui, |ui| {
            for n in [1, 2, 4, 6, 9, 16] {
                ui.selectable_value(&mut app.print.job.per_sheet, n, label(n));
            }
        });
    });
    // Paper size and orientation come from the document (Layout tab).
    let sect = app.doc.sections();
    if let Some((_, s)) = sect.first() {
        let (w, h) = (s.page_w / 72.0 * 25.4, s.page_h / 72.0 * 25.4);
        let orient = if s.page_w > s.page_h { tr("Landscape") } else { tr("Portrait") };
        ui.add_space(8.0);
        ui.label(egui::RichText::new(format!("{} · {:.0} × {:.0} mm", orient, w, h)).color(pal().text_dim));
        if ui.link(tr("Page Setup (Layout tab)")).clicked() {
            app.backstage = false;
            app.tab = super::Tab::Layout;
        }
    }
}

fn preview(app: &mut App, ui: &mut Ui, area: Rect) {
    let ctx = ui.ctx().clone();
    let total = app.print_layout().pages.len().max(1);
    app.print.page = app.print.page.min(total - 1);
    let pi = app.print.page;
    let (pw, ph) = {
        let p = &app.print_layout().pages[pi];
        (p.width, p.height)
    };
    // Fit the page above the page switcher.
    let avail = Rect::from_min_max(area.min, pos2(area.right() - 10.0, area.bottom() - 44.0));
    let s = (avail.width() / pw).min(avail.height() / ph);
    let size = vec2(pw * s, ph * s);
    let r = Rect::from_center_size(pos2(avail.center().x, avail.top() + size.y / 2.0), size);
    let painter = ui.painter().clone();
    painter.rect_filled(r.translate(vec2(0.0, 3.0)).expand(1.0), 0.0, Color32::from_black_alpha(70));
    let ppp = ctx.pixels_per_point();
    let key = (s * ppp * 1000.0) as u32;
    let ver = app.layout_version;
    let fresh = app.print.tex.get(&pi).is_some_and(|(_, k, v)| *k == key && *v == ver);
    if !fresh {
        let page = app.print_layout().pages[pi].clone();
        let raster = app.renderer.render(&page, s * ppp);
        let img = egui::ColorImage::from_rgba_unmultiplied([raster.width as usize, raster.height as usize], &raster.pixels);
        let t = ctx.load_texture(format!("print-{pi}"), img, egui::TextureOptions::LINEAR);
        app.print.tex.insert(pi, (t, key, ver));
    }
    if let Some((t, _, _)) = app.print.tex.get(&pi) {
        painter.image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    }
    app.print.preview_used = true;
    // Page switcher.
    let y = r.bottom() + 24.0;
    let cx = r.center().x;
    for (dir, x) in [(-1i32, cx - 70.0), (1, cx + 70.0)] {
        let b = Rect::from_center_size(pos2(x, y), vec2(26.0, 24.0));
        let resp = ui.interact(b, egui::Id::NULL.with(("print-page", dir)), Sense::click());
        let enabled = if dir < 0 { pi > 0 } else { pi + 1 < total };
        if resp.hovered() && enabled {
            painter.rect_filled(b, 3.0, pal().hover);
        }
        let c = if enabled { pal().text } else { pal().text_disabled };
        let d = dir as f32;
        painter.line(vec![pos2(b.center().x - 3.0 * d, y - 6.0), pos2(b.center().x + 3.0 * d, y), pos2(b.center().x - 3.0 * d, y + 6.0)], Stroke::new(1.5, c));
        if resp.clicked() && enabled {
            app.print.page = (pi as i32 + dir) as usize;
        }
    }
    painter.text(pos2(cx, y), Align2::CENTER_CENTER, tf("{} of {}", &[&(pi + 1), &total]), theme::ui_font(13.0), pal().text);
    // The wheel turns pages too.
    if ui.rect_contains_pointer(area) {
        let d = ctx.input(|i| i.smooth_scroll_delta.y);
        if d < -20.0 && pi + 1 < total {
            app.print.page += 1;
        } else if d > 20.0 && pi > 0 {
            app.print.page -= 1;
        }
    }
    // Keep only this page's picture.
    app.print.tex.retain(|k, _| *k == pi);
}
