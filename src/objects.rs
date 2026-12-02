//! Arranging pictures and shapes (Layout ▸ Arrange): in line with text or floating,
//! text wrapping, position presets, moving, resizing, rotating and flipping, stacking
//! order, alignment, names and visibility (Selection Pane), grouping and deleting.
//!
//! Objects are addressed by their body paragraph path and caret offset. Edits change the
//! `wp:inline`/`wp:anchor` element the way Word writes it; for drawings stored in
//! `mc:AlternateContent` (WordArt) the VML fallback is regenerated (or dropped).

use crate::document::Document;
use crate::edit::{self, Pos};
use crate::layout::Story;
use crate::model::RunItem;
use crate::xml::{Element, Node};

const EMU: f32 = 12700.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrap {
    Inline,
    Square,
    Tight,
    Through,
    TopBottom,
    Behind,
    Front,
}

/// An object to group: (paragraph path, offset, its box on the page in points).
pub type GroupMember = (Vec<usize>, usize, (f32, f32, f32, f32));

pub const WRAPS: &[(Wrap, &str)] = &[
    (Wrap::Inline, "In Line with Text"),
    (Wrap::Square, "Square"),
    (Wrap::Tight, "Tight"),
    (Wrap::Through, "Through"),
    (Wrap::TopBottom, "Top and Bottom"),
    (Wrap::Behind, "Behind Text"),
    (Wrap::Front, "In Front of Text"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Forward,
    Backward,
    Front,
    Back,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignTo {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
}

/// What the Arrange commands need to know about an object.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjInfo {
    pub name: String,
    pub id: u32,
    pub kind: &'static str,
    pub wrap: Wrap,
    pub z: u32,
    pub rot: f32,
    pub flip: (bool, bool),
    pub w: f32,
    pub h: f32,
    pub hidden: bool,
}

fn emu(pt: f32) -> String {
    ((pt * EMU).round() as i64).to_string()
}

/// The `w:drawing` inside a run item (bare, or the Choice of an `mc:AlternateContent`).
fn drawing_of(it: &RunItem) -> Option<&Element> {
    match it {
        RunItem::Drawing(d) => Some(d),
        RunItem::Other(e) if e.name == "mc:AlternateContent" => crate::layout::alternate_drawing_pub(e),
        _ => None,
    }
}

fn container(d: &Element) -> Option<&Element> {
    d.elements().find(|e| matches!(e.local(), "inline" | "anchor"))
}

fn container_mut(d: &mut Element) -> Option<&mut Element> {
    d.elements_mut().find(|e| matches!(e.local(), "inline" | "anchor"))
}

/// Read an object's arrangement from its `w:drawing`.
pub fn info_of(d: &Element) -> Option<ObjInfo> {
    let c = container(d)?;
    let pr = c.child_local("docPr");
    let ext = c.child_local("extent");
    let pt = |v: Option<&str>| v.and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0) / EMU;
    let wrap = if c.local() == "inline" {
        Wrap::Inline
    } else {
        match c.elements().find(|e| e.local().starts_with("wrap")).map(|e| e.local()) {
            Some("wrapSquare") => Wrap::Square,
            Some("wrapTight") => Wrap::Tight,
            Some("wrapThrough") => Wrap::Through,
            Some("wrapTopAndBottom") => Wrap::TopBottom,
            _ if c.attr("behindDoc").is_some_and(|v| v == "1" || v == "true") => Wrap::Behind,
            _ => Wrap::Front,
        }
    };
    let xf = c.find_local("xfrm");
    let uri = c.find_local("graphicData").and_then(|g| g.attr("uri")).unwrap_or("");
    let kind = if uri.ends_with("picture") {
        "Picture"
    } else if uri.contains("chart") {
        "Chart"
    } else if uri.contains("diagram") {
        "SmartArt"
    } else if uri.contains("Group") || uri.contains("Canvas") {
        "Group"
    } else if c.find_local("txbx").is_some() {
        "Text Box"
    } else {
        "Shape"
    };
    Some(ObjInfo {
        name: pr.and_then(|p| p.attr("name")).unwrap_or("").to_string(),
        id: pr.and_then(|p| p.attr("id")).and_then(|v| v.parse().ok()).unwrap_or(0),
        kind,
        wrap,
        z: c.attr("relativeHeight").and_then(|v| v.parse().ok()).unwrap_or(0),
        rot: xf.and_then(|x| x.attr("rot")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0) / 60000.0,
        flip: (xf.is_some_and(|x| x.attr("flipH") == Some("1")), xf.is_some_and(|x| x.attr("flipV") == Some("1"))),
        w: pt(ext.and_then(|e| e.attr("cx"))),
        h: pt(ext.and_then(|e| e.attr("cy"))),
        hidden: pr.is_some_and(|p| p.attr("hidden").is_some_and(|v| v == "1" || v == "true")),
    })
}

/// Every drawing in the body: (paragraph path, offset, info).
pub fn all_objects(doc: &Document) -> Vec<(Vec<usize>, usize, ObjInfo)> {
    let mut out = Vec::new();
    for path in edit::para_paths(&doc.body) {
        let Some(p) = edit::para_in(&doc.body, &path) else { continue };
        let mut acc = 0usize;
        p.visit_runs(&mut |_, r, del| {
            if del {
                return;
            }
            for it in &r.items {
                if let Some(i) = drawing_of(it).and_then(info_of) {
                    out.push((path.clone(), acc, i));
                }
                acc += crate::model::item_len(it);
            }
        });
    }
    out
}

pub fn object_info(doc: &Document, path: &[usize], off: usize) -> Option<ObjInfo> {
    all_objects(doc).into_iter().find(|o| o.0 == path && o.1 == off).map(|o| o.2)
}

/// Graphic frame transform (`a:xfrm`) of the object's own shape or picture.
fn own_xfrm(c: &mut Element) -> Option<&mut Element> {
    fn find(e: &mut Element) -> Option<&mut Element> {
        if matches!(e.local(), "spPr" | "grpSpPr") {
            return e.elements_mut().find(|x| x.local() == "xfrm");
        }
        for ch in e.elements_mut() {
            if let Some(f) = find(ch) {
                return Some(f);
            }
        }
        None
    }
    find(c.elements_mut().find(|e| e.local() == "graphic")?)
}

fn wrap_element(w: Wrap) -> Element {
    let polygon = || {
        let mut p = Element::new("wp:wrapPolygon").with_attr("edited", "0");
        for (k, (x, y)) in [(0, 0), (0, 21600), (21600, 21600), (21600, 0), (0, 0)].iter().enumerate() {
            p.children.push(Node::Element(Element::new(if k == 0 { "wp:start" } else { "wp:lineTo" }).with_attr("x", x.to_string()).with_attr("y", y.to_string())));
        }
        p
    };
    match w {
        Wrap::Square => Element::new("wp:wrapSquare").with_attr("wrapText", "bothSides"),
        Wrap::Tight => Element::new("wp:wrapTight").with_attr("wrapText", "bothSides").with_child(polygon()),
        Wrap::Through => Element::new("wp:wrapThrough").with_attr("wrapText", "bothSides").with_child(polygon()),
        Wrap::TopBottom => Element::new("wp:wrapTopAndBottom"),
        _ => Element::new("wp:wrapNone"),
    }
}

/// Order of `wp:anchor` children.
const ANCHOR_ORDER: &[&str] = &[
    "wp:simplePos", "wp:positionH", "wp:positionV", "wp:extent", "wp:effectExtent", "wp:wrapNone", "wp:wrapSquare", "wp:wrapTight", "wp:wrapThrough", "wp:wrapTopAndBottom",
    "wp:docPr", "wp:cNvGraphicFramePr", "a:graphic", "wp14:sizeRelH", "wp14:sizeRelV",
];

fn sort_anchor(a: &mut Element) {
    let rank = |n: &Node| match n {
        Node::Element(c) => ANCHOR_ORDER.iter().position(|o| *o == c.name || o.split(':').nth(1) == Some(c.local())).unwrap_or(ANCHOR_ORDER.len()),
        _ => ANCHOR_ORDER.len(),
    };
    a.children.sort_by_key(rank);
}

fn pos_element(axis: &str, rel: &str, off: Option<f32>, align: Option<&str>) -> Element {
    let mut e = Element::new(format!("wp:position{axis}")).with_attr("relativeFrom", rel);
    match align {
        Some(a) => e.children.push(Node::Element(Element::new("wp:align").with_text(a))),
        None => e.children.push(Node::Element(Element::new("wp:posOffset").with_text(emu(off.unwrap_or(0.0))))),
    }
    e
}

/// The highest `relativeHeight` in the body (new floating objects go above it).
fn max_z(doc: &Document) -> u32 {
    all_objects(doc).iter().map(|o| o.2.z).max().unwrap_or(251_659_264)
}

impl Document {
    /// Apply `f` to an object's `w:drawing`; keeps the WordArt fallback in step.
    pub fn edit_object(&mut self, path: &[usize], off: usize, f: impl FnOnce(&mut Element)) -> bool {
        let Some(item) = edit::drawing_item_mut(self, &Story::Body, path, off) else { return false };
        match item {
            RunItem::Drawing(d) => {
                f(d);
                true
            }
            RunItem::Other(alt) => {
                let Some(choice) = alt.elements_mut().find(|e| e.local() == "Choice") else { return false };
                let Some(d) = choice.elements_mut().find(|e| e.name == "w:drawing") else { return false };
                f(d);
                let d = d.clone();
                // WordArt gets a fresh VML fallback; other fallbacks would be stale, so they go.
                if crate::wordart::read(&d).is_some() && d.child_local("anchor").is_some() {
                    let id = info_of(&d).map(|i| i.id).unwrap_or(1);
                    *alt = crate::wordart::with_fallback(&d, id);
                } else {
                    alt.children.retain(|n| !matches!(n, Node::Element(e) if e.local() == "Fallback"));
                }
                true
            }
            _ => false,
        }
    }

    /// Change text wrapping. Turning an inline object into a floating one keeps it where
    /// it is: `page_pos` is its current top-left on the page (points).
    pub fn set_wrap(&mut self, path: &[usize], off: usize, wrap: Wrap, page_pos: Option<(f32, f32)>) {
        let z = max_z(self) + 1024;
        self.edit_object(path, off, |d| {
            let Some(c) = container_mut(d) else { return };
            if wrap == Wrap::Inline {
                if c.local() == "inline" {
                    return;
                }
                let mut i = Element::new("wp:inline");
                for k in ["distT", "distB", "distL", "distR"] {
                    i.set_attr(k, "0");
                }
                for ch in c.elements().filter(|e| matches!(e.local(), "extent" | "effectExtent" | "docPr" | "cNvGraphicFramePr" | "graphic")) {
                    i.children.push(Node::Element(ch.clone()));
                }
                *c = i;
                return;
            }
            if c.local() == "inline" {
                let mut a = Element::new("wp:anchor")
                    .with_attr("distT", "0")
                    .with_attr("distB", "0")
                    .with_attr("distL", "114300")
                    .with_attr("distR", "114300")
                    .with_attr("simplePos", "0")
                    .with_attr("relativeHeight", z.to_string())
                    .with_attr("behindDoc", "0")
                    .with_attr("locked", "0")
                    .with_attr("layoutInCell", "1")
                    .with_attr("allowOverlap", "1");
                a.children.push(Node::Element(Element::new("wp:simplePos").with_attr("x", "0").with_attr("y", "0")));
                let (px, py) = page_pos.unwrap_or((72.0, 72.0));
                a.children.push(Node::Element(pos_element("H", "page", Some(px), None)));
                a.children.push(Node::Element(pos_element("V", "page", Some(py), None)));
                for ch in c.elements().filter(|e| matches!(e.local(), "extent" | "effectExtent" | "docPr" | "cNvGraphicFramePr" | "graphic")) {
                    a.children.push(Node::Element(ch.clone()));
                }
                *c = a;
            }
            c.children.retain(|n| !matches!(n, Node::Element(e) if e.local().starts_with("wrap")));
            c.children.push(Node::Element(wrap_element(wrap)));
            c.set_attr("behindDoc", if wrap == Wrap::Behind { "1" } else { "0" });
            sort_anchor(c);
        });
    }

    /// Layout ▸ Position: one of 9 places on the page's text area (row, column 0–2), with
    /// square wrapping.
    pub fn set_position_preset(&mut self, path: &[usize], off: usize, row: usize, col: usize) {
        let info = object_info(self, path, off);
        if info.as_ref().is_some_and(|i| i.wrap == Wrap::Inline) {
            self.set_wrap(path, off, Wrap::Square, None);
        }
        self.edit_object(path, off, |d| {
            let Some(c) = container_mut(d) else { return };
            let h = ["left", "center", "right"][col.min(2)];
            let v = ["top", "center", "bottom"][row.min(2)];
            c.children.retain(|n| !matches!(n, Node::Element(e) if matches!(e.local(), "positionH" | "positionV")));
            c.children.push(Node::Element(pos_element("H", "margin", None, Some(h))));
            c.children.push(Node::Element(pos_element("V", "margin", None, Some(v))));
            sort_anchor(c);
        });
    }

    /// Move a floating object so its top-left is at (`x`, `y`) on the page (points).
    pub fn move_object(&mut self, path: &[usize], off: usize, x: f32, y: f32) {
        self.edit_object(path, off, |d| {
            let Some(c) = container_mut(d) else { return };
            if c.local() != "anchor" {
                return;
            }
            c.children.retain(|n| !matches!(n, Node::Element(e) if matches!(e.local(), "positionH" | "positionV")));
            c.children.push(Node::Element(pos_element("H", "page", Some(x), None)));
            c.children.push(Node::Element(pos_element("V", "page", Some(y), None)));
            sort_anchor(c);
        });
    }

    /// Align a floating object to the text area's edge or middle (keeps the other axis).
    pub fn align_object(&mut self, path: &[usize], off: usize, to: AlignTo, relative_to_page: bool) {
        let rel = if relative_to_page { "page" } else { "margin" };
        self.edit_object(path, off, |d| {
            let Some(c) = container_mut(d) else { return };
            if c.local() != "anchor" {
                return;
            }
            let (axis, val) = match to {
                AlignTo::Left => ("H", "left"),
                AlignTo::Center => ("H", "center"),
                AlignTo::Right => ("H", "right"),
                AlignTo::Top => ("V", "top"),
                AlignTo::Middle => ("V", "center"),
                AlignTo::Bottom => ("V", "bottom"),
            };
            let name = format!("position{axis}");
            c.children.retain(|n| !matches!(n, Node::Element(e) if e.local() == name));
            c.children.push(Node::Element(pos_element(axis, rel, None, Some(val))));
            sort_anchor(c);
        });
    }

    /// Resize to `w` x `h` points (extent and the graphic's own transform).
    pub fn resize_object(&mut self, path: &[usize], off: usize, w: f32, h: f32) {
        let (w, h) = (w.max(2.0), h.max(2.0));
        self.edit_object(path, off, |d| {
            let Some(c) = container_mut(d) else { return };
            if let Some(e) = c.elements_mut().find(|e| e.local() == "extent") {
                e.set_attr("cx", emu(w));
                e.set_attr("cy", emu(h));
            }
            if let Some(x) = own_xfrm(c)
                && let Some(e) = x.elements_mut().find(|e| e.local() == "ext")
            {
                e.set_attr("cx", emu(w));
                e.set_attr("cy", emu(h));
            }
        });
    }

    /// Set the rotation (degrees, clockwise) and/or flips.
    pub fn transform_object(&mut self, path: &[usize], off: usize, rot: Option<f32>, flip_h: Option<bool>, flip_v: Option<bool>) {
        self.edit_object(path, off, |d| {
            let Some(c) = container_mut(d) else { return };
            let Some(x) = own_xfrm(c) else { return };
            if let Some(r) = rot {
                let r = r.rem_euclid(360.0);
                if r.abs() < 0.01 {
                    x.remove_attr("rot");
                } else {
                    x.set_attr("rot", ((r * 60000.0).round() as i64).to_string());
                }
            }
            for (k, v) in [("flipH", flip_h), ("flipV", flip_v)] {
                match v {
                    Some(true) => x.set_attr(k, "1"),
                    Some(false) => x.remove_attr(k),
                    None => {}
                }
            }
        });
    }

    /// Bring Forward / Send Backward / to the front or back (floating objects).
    pub fn reorder_object(&mut self, path: &[usize], off: usize, order: Order) {
        let all = all_objects(self);
        let Some(me) = all.iter().find(|o| o.0 == path && o.1 == off).map(|o| o.2.clone()) else { return };
        let mut zs: Vec<u32> = all.iter().filter(|o| o.2.wrap != Wrap::Inline).map(|o| o.2.z).collect();
        zs.sort_unstable();
        let new_z = match order {
            Order::Front => zs.last().copied().unwrap_or(me.z) + 1024,
            Order::Back => zs.first().copied().unwrap_or(me.z).saturating_sub(1024).max(1),
            Order::Forward => zs.iter().copied().find(|z| *z > me.z).map(|z| z + 1).unwrap_or(me.z),
            Order::Backward => zs.iter().rev().copied().find(|z| *z < me.z).map(|z| z.saturating_sub(1).max(1)).unwrap_or(me.z),
        };
        self.edit_object(path, off, |d| {
            if let Some(c) = container_mut(d)
                && c.local() == "anchor"
            {
                c.set_attr("relativeHeight", new_z.to_string());
            }
        });
    }

    pub fn rename_object(&mut self, path: &[usize], off: usize, name: &str) {
        self.edit_object(path, off, |d| {
            if let Some(pr) = container_mut(d).and_then(|c| c.elements_mut().find(|e| e.local() == "docPr")) {
                pr.set_attr("name", name);
            }
        });
    }

    pub fn set_object_hidden(&mut self, path: &[usize], off: usize, hidden: bool) {
        self.edit_object(path, off, |d| {
            if let Some(pr) = container_mut(d).and_then(|c| c.elements_mut().find(|e| e.local() == "docPr")) {
                if hidden {
                    pr.set_attr("hidden", "1");
                } else {
                    pr.remove_attr("hidden");
                }
            }
        });
    }

    pub fn delete_object(&mut self, path: &[usize], off: usize) {
        let a = Pos::body(path.to_vec(), off);
        edit::delete_range(self, &a, &Pos::body(path.to_vec(), off + 1));
    }

    /// Group floating objects (given with their page boxes) into one `wpg:wgp` drawing,
    /// anchored where the first one was. Returns the new group's position.
    pub fn group_objects(&mut self, members: &[GroupMember]) -> Option<Pos> {
        if members.len() < 2 {
            return None;
        }
        let (x0, y0) = members.iter().fold((f32::MAX, f32::MAX), |a, m| (a.0.min(m.2.0), a.1.min(m.2.1)));
        let (x1, y1) = members.iter().fold((f32::MIN, f32::MIN), |a, m| (a.0.max(m.2.0 + m.2.2), a.1.max(m.2.1 + m.2.3)));
        let mut children = String::new();
        let mut stacked: Vec<&GroupMember> = members.iter().collect();
        stacked.sort_by_key(|m| object_info(self, &m.0, m.1).map(|i| i.z).unwrap_or(0));
        for (path, off, (x, y, w, h)) in stacked {
            let Some(d) = edit::para_in(&self.body, path).and_then(|p| item_at(p, *off)).and_then(|it| drawing_of(&it).cloned()) else { continue };
            let gd = d.find_local("graphicData")?.clone();
            let mut inner = gd.elements().next()?.clone();
            // The member's place in the group.
            set_child_xfrm(&mut inner, x - x0, y - y0, *w, *h);
            if inner.local() == "pic" {
                inner.name = "pic:pic".into();
            }
            children.push_str(&inner.to_xml());
        }
        let first = members[0].clone();
        let id = self.next_drawing_id();
        let z = max_z(self) + 1024;
        let (w, h) = (x1 - x0, y1 - y0);
        let x = format!(
            r#"<w:drawing xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wpg="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><wp:anchor distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="{z}" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="page"><wp:posOffset>{}</wp:posOffset></wp:positionH><wp:positionV relativeFrom="page"><wp:posOffset>{}</wp:posOffset></wp:positionV><wp:extent cx="{cx}" cy="{cy}"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapNone/><wp:docPr id="{id}" name="Group {id}"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup"><wpg:wgp><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/><a:chOff x="0" y="0"/><a:chExt cx="{cx}" cy="{cy}"/></a:xfrm></wpg:grpSpPr>{children}</wpg:wgp></a:graphicData></a:graphic></wp:anchor></w:drawing>"#,
            emu(x0),
            emu(y0),
            cx = emu(w),
            cy = emu(h),
        );
        let mut d = crate::xml::parse_str(&x).ok()?.root;
        d.attrs.retain(|(k, _)| !k.starts_with("xmlns"));
        strip_ns(&mut d);
        // Remove the members (later positions first), then insert the group.
        let mut order: Vec<&GroupMember> = members.iter().collect();
        order.sort_by(|a, b| Pos::body(b.0.clone(), b.1).cmp_doc(&Pos::body(a.0.clone(), a.1)));
        for (path, off, _) in order {
            self.delete_object(path, *off);
        }
        let at = edit::clamp(self, &Pos::body(first.0.clone(), first.1));
        edit::insert_item(self, &at, RunItem::Drawing(d), None);
        Some(at)
    }

    /// Split a group back into separate floating objects at their places.
    pub fn ungroup_object(&mut self, path: &[usize], off: usize, page_xy: (f32, f32)) -> bool {
        let Some(d) = edit::para_in(&self.body, path).and_then(|p| item_at(p, off)).and_then(|it| drawing_of(&it).cloned()) else { return false };
        let Some(wgp) = d.find_local("wgp") else { return false };
        let c = container(&d).cloned();
        let gx = wgp.child_local("grpSpPr").and_then(|s| s.child_local("xfrm"));
        let num = |e: Option<&Element>, k: &str| e.and_then(|e| e.attr(k)).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0) / EMU;
        let (ext, choff, chext) = (gx.and_then(|x| x.child_local("ext")), gx.and_then(|x| x.child_local("chOff")), gx.and_then(|x| x.child_local("chExt")));
        let (kx, ky) = (num(ext, "cx") / num(chext, "cx").max(0.01), num(ext, "cy") / num(chext, "cy").max(0.01));
        let mut parts: Vec<String> = Vec::new();
        for m in wgp.elements().filter(|e| matches!(e.local(), "wsp" | "pic")) {
            let xf = m.find_local("xfrm");
            let (mx, my) = ((num(xf.and_then(|x| x.child_local("off")), "x") - num(choff, "x")) * kx, (num(xf.and_then(|x| x.child_local("off")), "y") - num(choff, "y")) * ky);
            let (mw, mh) = (num(xf.and_then(|x| x.child_local("ext")), "cx") * kx, num(xf.and_then(|x| x.child_local("ext")), "cy") * ky);
            let mut inner = m.clone();
            set_child_xfrm(&mut inner, 0.0, 0.0, mw, mh);
            let uri = if m.local() == "pic" { "http://schemas.openxmlformats.org/drawingml/2006/picture" } else { "http://schemas.microsoft.com/office/word/2010/wordprocessingShape" };
            if m.local() == "pic" {
                inner.name = "pic:pic".into();
            }
            let id = self.next_drawing_id() + parts.len() as u32;
            let z = c.as_ref().and_then(|c| c.attr("relativeHeight")).unwrap_or("251659264");
            parts.push(format!(
                r#"<w:drawing xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><wp:anchor distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="{z}" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="page"><wp:posOffset>{}</wp:posOffset></wp:positionH><wp:positionV relativeFrom="page"><wp:posOffset>{}</wp:posOffset></wp:positionV><wp:extent cx="{}" cy="{}"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapNone/><wp:docPr id="{id}" name="Shape {id}"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri="{uri}">{}</a:graphicData></a:graphic></wp:anchor></w:drawing>"#,
                emu(page_xy.0 + mx),
                emu(page_xy.1 + my),
                emu(mw),
                emu(mh),
                inner.to_xml()
            ));
        }
        if parts.is_empty() {
            return false;
        }
        self.delete_object(path, off);
        let at = edit::clamp(self, &Pos::body(path.to_vec(), off));
        for x in parts.into_iter().rev() {
            if let Ok(doc) = crate::xml::parse_str(&x) {
                let mut d = doc.root;
                d.attrs.retain(|(k, _)| !k.starts_with("xmlns"));
                strip_ns(&mut d);
                edit::insert_item(self, &at, RunItem::Drawing(d), None);
            }
        }
        true
    }
}

/// The run item at a caret offset.
fn item_at(p: &crate::model::Paragraph, off: usize) -> Option<RunItem> {
    let (rp, ii, _) = p.locate(off, false)?;
    let mut items = &p.inlines;
    let mut run = None;
    for (d, &i) in rp.iter().enumerate() {
        match items.get(i)? {
            crate::model::Inline::Run(r) if d + 1 == rp.len() => run = Some(r),
            crate::model::Inline::Container { children, .. } => items = children,
            _ => return None,
        }
    }
    run?.items.get(ii).cloned()
}

/// Put a member's offset/size into its own transform (in the group's child space).
fn set_child_xfrm(m: &mut Element, x: f32, y: f32, w: f32, h: f32) {
    let sp = m.elements_mut().find(|e| e.local() == "spPr");
    let Some(sp) = sp else { return };
    if sp.elements().all(|e| e.local() != "xfrm") {
        sp.children.insert(0, Node::Element(Element::new("a:xfrm").with_child(Element::new("a:off")).with_child(Element::new("a:ext"))));
    }
    let xf = sp.elements_mut().find(|e| e.local() == "xfrm").unwrap();
    if xf.elements().all(|e| e.local() != "off") {
        xf.children.insert(0, Node::Element(Element::new("a:off")));
    }
    if xf.elements().all(|e| e.local() != "ext") {
        xf.children.push(Node::Element(Element::new("a:ext")));
    }
    for e in xf.elements_mut() {
        match e.local() {
            "off" => {
                e.set_attr("x", emu(x));
                e.set_attr("y", emu(y));
            }
            "ext" => {
                e.set_attr("cx", emu(w));
                e.set_attr("cy", emu(h));
            }
            _ => {}
        }
    }
}

/// Drop namespace declarations left on inner elements (the document root declares them).
fn strip_ns(e: &mut Element) {
    e.attrs.retain(|(k, _)| !k.starts_with("xmlns"));
    for c in e.elements_mut() {
        strip_ns(c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc_with_picture() -> Document {
        let mut d = Document::new_blank();
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(20, 10, image::Rgba([200, 0, 0, 255])).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let rid = d.add_image(png.into_inner(), "png");
        let id = d.next_drawing_id();
        let at = edit::start_of_doc(&d);
        let at = edit::insert_text(&mut d, &at, "Text ", None);
        edit::insert_item(&mut d, &at, RunItem::Drawing(edit::image_drawing(&rid, 100.0, 50.0, id, "Picture 1")), None);
        d
    }

    #[test]
    fn wrap_position_and_transform() {
        let fonts = crate::fonts::FontDb::load_system();
        let mut d = doc_with_picture();
        let objs = all_objects(&d);
        assert_eq!(objs.len(), 1);
        let (path, off) = (objs[0].0.clone(), objs[0].1);
        assert_eq!(objs[0].2.wrap, Wrap::Inline);
        d.set_wrap(&path, off, Wrap::Square, Some((200.0, 300.0)));
        assert_eq!(object_info(&d, &path, off).unwrap().wrap, Wrap::Square);
        let l = crate::layout::layout_document(&d, &fonts, &Default::default());
        let o = &l.pages[0].objects[0];
        assert!(!o.inline && (o.x - 200.0).abs() < 0.5 && (o.y - 300.0).abs() < 0.5, "{} {}", o.x, o.y);
        d.set_position_preset(&path, off, 1, 2);
        let l = crate::layout::layout_document(&d, &fonts, &Default::default());
        let o = &l.pages[0].objects[0];
        assert!((o.x + o.w - (612.0 - 72.0)).abs() < 0.5, "right edge {}", o.x + o.w);
        d.transform_object(&path, off, Some(90.0), Some(true), None);
        d.resize_object(&path, off, 50.0, 25.0);
        let i = object_info(&d, &path, off).unwrap();
        assert_eq!((i.rot, i.flip, i.w, i.h), (90.0, (true, false), 50.0, 25.0));
        d.set_wrap(&path, off, Wrap::Behind, None);
        assert_eq!(object_info(&d, &path, off).unwrap().wrap, Wrap::Behind);
        d.set_wrap(&path, off, Wrap::Inline, None);
        assert_eq!(object_info(&d, &path, off).unwrap().wrap, Wrap::Inline);
        d.rename_object(&path, off, "Logo");
        d.set_object_hidden(&path, off, true);
        let i = object_info(&d, &path, off).unwrap();
        assert!(i.hidden && i.name == "Logo");
        // The saved file keeps it all.
        let pkg = d.to_package();
        let mut buf = std::io::Cursor::new(Vec::new());
        pkg.write(&mut buf).unwrap();
        let d2 = Document::from_package(crate::opc::Package::from_bytes(buf.into_inner()).unwrap()).unwrap();
        assert_eq!(all_objects(&d2)[0].2.name, "Logo");
    }

    #[test]
    fn group_and_ungroup() {
        let fonts = crate::fonts::FontDb::load_system();
        let mut d = doc_with_picture();
        let (path, off) = (all_objects(&d)[0].0.clone(), all_objects(&d)[0].1);
        // A second copy, both floating.
        let item = edit::para_in(&d.body, &path).and_then(|p| item_at(p, off)).unwrap();
        edit::insert_item(&mut d, &Pos::body(path.clone(), off + 1), item, None);
        d.set_wrap(&path, off, Wrap::Front, Some((100.0, 100.0)));
        d.set_wrap(&path, off + 1, Wrap::Front, Some((300.0, 200.0)));
        d.reorder_object(&path, off, Order::Front);
        assert!(object_info(&d, &path, off).unwrap().z > object_info(&d, &path, off + 1).unwrap().z);
        let at = d.group_objects(&[(path.clone(), off, (100.0, 100.0, 100.0, 50.0)), (path.clone(), off + 1, (300.0, 200.0, 100.0, 50.0))]).unwrap();
        let objs = all_objects(&d);
        assert_eq!(objs.len(), 1);
        assert_eq!(objs[0].2.kind, "Group");
        let l = crate::layout::layout_document(&d, &fonts, &Default::default());
        assert_eq!(l.pages[0].items.iter().filter(|i| matches!(i, crate::layout::Item::Image { .. })).count(), 2);
        assert!(d.ungroup_object(&at.path, at.off, (100.0, 100.0)));
        assert_eq!(all_objects(&d).len(), 2);
    }
}
