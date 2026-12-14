//! Design ▸ Styling Brush: paint areas of a page (layers), then give each layer an effect in the
//! Layers panel. The art lives behind the text and stays on its page (see `paint.rs`).
//! Left-drag paints (a new layer, or into the chosen one), right-drag erases, Esc goes back to
//! the pointer.

use super::theme::*;
use super::{tr, App, Cmd};
use egui::{pos2, vec2, Align2, Color32, Rect, Stroke};
use rusty_document_writer::pagestyle::{self, PageBox};
use rusty_document_writer::paint;
use std::collections::HashMap;

/// A stroke being drawn: page, erasing?, points (page coordinates).
pub type LiveStroke = (usize, bool, Vec<(f32, f32)>);

/// The brush while it's the tool in use.
pub struct BrushTool {
    /// Brush radius (points).
    pub size: f32,
    /// Paint into this layer of the panel's page (None = each stroke makes a new layer).
    pub layer: Option<usize>,
    /// The stroke being drawn.
    pub stroke: Option<LiveStroke>,
    /// The page the Layers panel shows.
    pub page: usize,
}

/// Highlight pictures per page: (texture, document generation it was made for, layer centres).
pub type OverlayCache = HashMap<usize, (egui::TextureHandle, u64, Vec<Option<(f32, f32)>>)>;

impl BrushTool {
    pub fn new(page: usize) -> BrushTool {
        BrushTool { size: 18.0, layer: None, stroke: None, page }
    }
}

/// An effect's display name (a serpent or a page look).
fn effect_name(id: &str) -> Option<&'static str> {
    rusty_document_writer::serpents::KINDS
        .iter()
        .find(|(k, _)| *k == id)
        .map(|(_, n)| *n)
        .or_else(|| rusty_document_writer::ornaments::name(id))
        .or_else(|| pagestyle::style(id).map(|s| s.name))
}

/// The yellow of marked areas.
const MARK: Color32 = Color32::from_rgb(0xF2, 0xC9, 0x3B);

/// The page's size and margins as the layout has them.
pub fn page_box(app: &App, page: usize) -> Option<PageBox> {
    let p = app.layout.as_ref()?.pages.get(page)?;
    Some(PageBox { w: p.width, h: p.height, margins: p.margins })
}

/// Draw the painted areas' highlights over the pages (marked areas without an effect always; all
/// areas while the brush is in use) with each layer's number.
pub fn draw_overlays(app: &mut App, ctx: &egui::Context, painter: &egui::Painter, rects: &[Rect], origin: egui::Pos2, viewport: Rect, kk: f32) {
    let paintings = app.doc.paintings();
    if paintings.is_empty() {
        return;
    }
    let active = app.brush.is_some();
    let doc_gen = app.doc_gen;
    for (page, layers) in paintings {
        let Some(r) = rects.get(page) else { continue };
        if !r.intersects(viewport) || (!active && layers.iter().all(|l| l.effect.is_some())) {
            continue;
        }
        let Some(pb) = page_box(app, page) else { continue };
        let cache = &mut app.overlay_cache;
        // Made again when the document or the brush mode changed.
        let stamp = doc_gen * 2 + active as u64;
        let fresh = cache.get(&page).is_some_and(|(_, g, _)| *g == stamp);
        if !fresh {
            let (img, centres) = overlay_image(&layers, &pb, active);
            let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], &img);
            let tex = ctx.load_texture(format!("paint-overlay-{page}"), ci, egui::TextureOptions::LINEAR);
            cache.insert(page, (tex, stamp, centres));
        }
        let (tex, _, centres) = &cache[&page];
        let sr = r.translate(origin.to_vec2());
        painter.image(tex.id(), sr, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        for (k, c) in centres.iter().enumerate() {
            let Some((x, y)) = c else { continue };
            let at = pos2(sr.left() + x * kk, sr.top() + y * kk);
            painter.circle_filled(at, 9.0, Color32::from_rgba_unmultiplied(0x5A, 0x45, 0x05, 200));
            painter.text(at, Align2::CENTER_CENTER, format!("{}", k + 1), ui_font(11.0), Color32::WHITE);
        }
    }
}

/// The highlight picture: marked areas in yellow, areas with an effect only faintly (and only while
/// the brush is in use).
fn overlay_image(layers: &[paint::Layer], pb: &PageBox, active: bool) -> (image::RgbaImage, Vec<Option<(f32, f32)>>) {
    let (mut img, centres) = paint::layer_overlay(layers, pb, 36.0);
    let (_, _, masks) = paint::layer_masks(layers, pb, 36.0);
    for p in img.pixels_mut() {
        p[3] = 0;
    }
    let w = img.width();
    for (k, m) in masks.iter().enumerate() {
        let strength = match (layers[k].effect.is_some(), active) {
            (false, _) => 0.38,
            (true, true) => 0.10,
            (true, false) => 0.0,
        };
        for (i, v) in m.iter().enumerate() {
            let a = (v * strength * 255.0).round() as u8;
            if a > 0 {
                let p = img.get_pixel_mut(i as u32 % w, i as u32 / w);
                if a > p[3] {
                    *p = image::Rgba([MARK.r(), MARK.g(), MARK.b(), a]);
                }
            }
        }
    }
    let centres = centres.into_iter().enumerate().map(|(k, c)| c.filter(|_| active || layers[k].effect.is_none())).collect();
    (img, centres)
}

/// The brush on the page: the round cursor, painting (left) and erasing (right), and the live
/// stroke. Takes over the pointer while the brush is the tool.
#[allow(clippy::too_many_arguments)]
pub fn canvas_input(app: &mut App, ctx: &egui::Context, resp: &egui::Response, rects: &[Rect], origin: egui::Pos2, kk: f32, painter: &egui::Painter, cmds: &mut Vec<Cmd>) {
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.brush = None;
        return;
    }
    let Some(brush) = app.brush.as_mut() else { return };
    let hover = ctx.pointer_latest_pos();
    let (p_down, s_down, p_press, s_press) = ctx.input(|i| (i.pointer.primary_down(), i.pointer.secondary_down(), i.pointer.primary_pressed(), i.pointer.secondary_pressed()));
    let page_at = |p: egui::Pos2| rects.iter().position(|r| r.translate(origin.to_vec2()).contains(p));
    let to_page = |page: usize, p: egui::Pos2| -> (f32, f32) {
        let sr = rects[page].translate(origin.to_vec2());
        let (w, h) = (sr.width() / kk, sr.height() / kk);
        (((p.x - sr.left()) / kk).clamp(0.0, w), ((p.y - sr.top()) / kk).clamp(0.0, h))
    };
    if let Some(p) = hover.filter(|_| resp.hovered() || brush.stroke.is_some()) {
        if (p_press || s_press) && brush.stroke.is_none() && resp.hovered()
            && let Some(page) = page_at(p)
        {
            brush.stroke = Some((page, s_press && !p_press, vec![to_page(page, p)]));
            brush.page = page;
        }
        if let Some((page, _, pts)) = brush.stroke.as_mut() {
            let q = to_page(*page, p);
            if pts.last().is_none_or(|l| (l.0 - q.0).hypot(l.1 - q.1) > 0.8) {
                pts.push(q);
            }
        }
        // The brush itself instead of the pointer.
        if resp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::None);
        }
        let r = brush.size * kk;
        let erasing = brush.stroke.as_ref().is_some_and(|s| s.1) || (s_down && !p_down);
        painter.circle_stroke(p, r, Stroke::new(2.5, Color32::from_white_alpha(220)));
        painter.circle_stroke(p, r, Stroke::new(1.0, if erasing { Color32::from_rgb(0xC0, 0x30, 0x30) } else { Color32::from_rgb(0x6A, 0x50, 0x08) }));
    }
    // The stroke so far.
    if let Some((page, erase, pts)) = &brush.stroke {
        let sr = rects[*page].translate(origin.to_vec2());
        let c = if *erase { Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 150) } else { Color32::from_rgba_unmultiplied(MARK.r(), MARK.g(), MARK.b(), 110) };
        let r = brush.size * kk;
        let pts_s: Vec<egui::Pos2> = pts.iter().map(|(x, y)| pos2(sr.left() + x * kk, sr.top() + y * kk)).collect();
        for w in pts_s.windows(2) {
            painter.line_segment([w[0], w[1]], Stroke::new(r * 2.0, c));
        }
        for p in &pts_s {
            painter.circle_filled(*p, r, c);
        }
        if !p_down && !s_down {
            let (page, erase, pts) = brush.stroke.take().expect("stroke");
            cmds.push(Cmd::BrushStroke { page, erase, pts, size: brush.size });
        }
        ctx.request_repaint();
    }
}

/// The Layers panel (while the brush is in use): brush size, where strokes go, and each layer of
/// the page with its effect.
pub fn panel(app: &mut App, ctx: &egui::Context, cmds: &mut Vec<Cmd>) {
    let Some(brush) = app.brush.as_ref() else { return };
    let page = brush.page;
    let layers = app.doc.page_layers(page);
    let mut size = brush.size;
    let mut target = brush.layer.filter(|k| *k < layers.len());
    let mut close = false;
    egui::Window::new(tr("Styling Brush"))
        .collapsible(true)
        .resizable(false)
        .default_pos([ctx.content_rect().right() - 330.0, 190.0])
        .default_width(300.0)
        .show(ctx, |ui| {
            ui.label(egui::RichText::new(tr("Left-drag marks an area, right-drag erases. Give each layer an effect below.")).small().color(pal().text_dim));
            ui.horizontal(|ui| {
                ui.label(tr("Brush size"));
                ui.add(egui::Slider::new(&mut size, 3.0..=90.0).show_value(false));
            });
            ui.horizontal(|ui| {
                ui.label(tr("Paint into"));
                let label = match target {
                    Some(k) => format!("{} {}", tr("Layer"), k + 1),
                    None => tr("A new layer").to_string(),
                };
                egui::ComboBox::from_id_salt("brush-target").selected_text(label).show_ui(ui, |ui| {
                    ui.selectable_value(&mut target, None, tr("A new layer"));
                    for k in 0..layers.len() {
                        ui.selectable_value(&mut target, Some(k), format!("{} {}", tr("Layer"), k + 1));
                    }
                });
            });
            ui.separator();
            ui.label(egui::RichText::new(format!("{} {}", tr("Page"), page + 1)).strong());
            if layers.is_empty() {
                ui.label(egui::RichText::new(tr("Nothing painted on this page yet.")).small().color(pal().text_dim));
            }
            for (k, l) in layers.iter().enumerate() {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(22.0, 22.0), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), 10.0, if l.effect.is_some() { pal().accent } else { MARK });
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, format!("{}", k + 1), ui_font(11.0), Color32::BLACK);
                    let current = l.effect.as_deref().and_then(effect_name).map(|n| tr(n).to_string()).unwrap_or_else(|| tr("No effect").to_string());
                    egui::ComboBox::from_id_salt(("layer-effect", page, k)).width(170.0).selected_text(current).show_ui(ui, |ui| {
                        if ui.selectable_label(l.effect.is_none(), tr("No effect")).clicked() {
                            cmds.push(Cmd::LayerEffect { page, layer: k, effect: None });
                        }
                        ui.label(egui::RichText::new(tr("Serpents")).small().strong().color(pal().text_dim));
                        for (id, name) in rusty_document_writer::serpents::KINDS {
                            if ui.selectable_label(l.effect.as_deref() == Some(*id), tr(name)).clicked() {
                                cmds.push(Cmd::LayerEffect { page, layer: k, effect: Some(id) });
                            }
                        }
                        for group in rusty_document_writer::ornaments::GROUPS {
                            ui.label(egui::RichText::new(tr(group)).small().strong().color(pal().text_dim));
                            for (id, name, _) in rusty_document_writer::ornaments::KINDS.iter().filter(|k| k.2 == group) {
                                if ui.selectable_label(l.effect.as_deref() == Some(*id), tr(name)).clicked() {
                                    cmds.push(Cmd::LayerEffect { page, layer: k, effect: Some(id) });
                                }
                            }
                        }
                        ui.label(egui::RichText::new(tr("Page looks")).small().strong().color(pal().text_dim));
                        for st in pagestyle::STYLES {
                            if ui.selectable_label(l.effect.as_deref() == Some(st.id), tr(st.name)).clicked() {
                                cmds.push(Cmd::LayerEffect { page, layer: k, effect: Some(st.id) });
                            }
                        }
                    });
                    if ui.small_button("🗑").on_hover_text(tr("Delete layer")).clicked() {
                        cmds.push(Cmd::RemoveLayer { page, layer: k });
                    }
                });
            }
            ui.separator();
            if ui.button(tr("Back to the pointer")).clicked() {
                close = true;
            }
        });
    if let Some(b) = app.brush.as_mut() {
        b.size = size;
        b.layer = target;
    }
    if close {
        app.brush = None;
    }
}
