//! Charts: read Word's chart parts (`c:chartSpace`) from their cached values, draw them
//! (column, bar, line, area, pie, doughnut) as page items, and write new ones.
//!
//! New charts keep their data as literals in the chart part (`c:strLit` / `c:numLit`),
//! which Word and LibreOffice display without an embedded workbook.

use crate::fonts::FontDb;
use crate::layout::{Item, TextFx};
use crate::props::{Color, ThemeCtx};
use crate::xml::Element;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChartKind {
    Column,
    Bar,
    Line,
    Area,
    Pie,
    Doughnut,
}

pub const KINDS: &[(ChartKind, &str)] = &[
    (ChartKind::Column, "Column"),
    (ChartKind::Bar, "Bar"),
    (ChartKind::Line, "Line"),
    (ChartKind::Area, "Area"),
    (ChartKind::Pie, "Pie"),
    (ChartKind::Doughnut, "Doughnut"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Series {
    pub name: String,
    pub values: Vec<f64>,
    pub color: Option<Color>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chart {
    pub kind: ChartKind,
    pub stacked: bool,
    pub title: String,
    pub categories: Vec<String>,
    pub series: Vec<Series>,
    pub legend: bool,
    /// Theme accent colours used for series without their own.
    pub palette: Vec<Color>,
}

impl Default for Chart {
    fn default() -> Self {
        Chart {
            kind: ChartKind::Column,
            stacked: false,
            title: "Chart Title".into(),
            categories: vec!["Category 1".into(), "Category 2".into(), "Category 3".into(), "Category 4".into()],
            series: vec![
                Series { name: "Series 1".into(), values: vec![4.3, 2.5, 3.5, 4.5], color: None },
                Series { name: "Series 2".into(), values: vec![2.4, 4.4, 1.8, 2.8], color: None },
                Series { name: "Series 3".into(), values: vec![2.0, 2.0, 3.0, 5.0], color: None },
            ],
            legend: true,
            palette: Vec::new(),
        }
    }
}

fn cache_strings(e: Option<&Element>) -> Vec<String> {
    let Some(e) = e else { return Vec::new() };
    let mut pts = Vec::new();
    e.find_all_local("pt", &mut pts);
    let mut v: Vec<(usize, String)> = pts.iter().map(|p| (p.attr("idx").and_then(|i| i.parse().ok()).unwrap_or(0), p.child_local("v").map(|v| v.text()).unwrap_or_default())).collect();
    v.sort_by_key(|x| x.0);
    let n = v.last().map(|x| x.0 + 1).unwrap_or(0);
    let mut out = vec![String::new(); n];
    for (i, s) in v {
        out[i] = s;
    }
    out
}

fn text_of(e: Option<&Element>) -> String {
    let Some(e) = e else { return String::new() };
    let mut ts = Vec::new();
    e.find_all_local("t", &mut ts);
    if ts.is_empty() {
        return cache_strings(Some(e)).join(" ");
    }
    ts.iter().map(|t| t.text()).collect::<Vec<_>>().join("")
}

impl Chart {
    /// Read a chart part (`c:chartSpace`) from its cached values.
    pub fn parse(root: &Element, tc: &ThemeCtx) -> Option<Chart> {
        let chart = root.child_local("chart")?;
        let plot = chart.child_local("plotArea")?;
        let (kind, group) = plot.elements().find_map(|e| {
            let k = match e.local() {
                "barChart" | "bar3DChart" => {
                    if e.child_local("barDir").and_then(|d| d.attr("val")) == Some("bar") {
                        ChartKind::Bar
                    } else {
                        ChartKind::Column
                    }
                }
                "lineChart" | "line3DChart" | "scatterChart" | "radarChart" | "stockChart" => ChartKind::Line,
                "areaChart" | "area3DChart" => ChartKind::Area,
                "pieChart" | "pie3DChart" | "ofPieChart" => ChartKind::Pie,
                "doughnutChart" => ChartKind::Doughnut,
                _ => return None,
            };
            Some((k, e))
        })?;
        let stacked = group.child_local("grouping").and_then(|g| g.attr("val")).is_some_and(|v| v.contains("tacked"));
        let mut categories = Vec::new();
        let mut series = Vec::new();
        for s in group.elements().filter(|e| e.local() == "ser") {
            let name = text_of(s.child_local("tx"));
            let vals = s.child_local("val").or_else(|| s.child_local("yVal"));
            let values: Vec<f64> = cache_strings(vals).iter().map(|v| v.parse().unwrap_or(0.0)).collect();
            if categories.is_empty() {
                categories = cache_strings(s.child_local("cat").or_else(|| s.child_local("xVal")));
            }
            let color = s.child_local("spPr").and_then(|sp| sp.child_local("solidFill").or_else(|| sp.child_local("ln").and_then(|l| l.child_local("solidFill")))).and_then(|f| crate::layout::dml_color(f, tc));
            series.push(Series { name, values, color });
        }
        let n = series.iter().map(|s| s.values.len()).max().unwrap_or(0);
        if categories.len() < n {
            for i in categories.len()..n {
                categories.push((i + 1).to_string());
            }
        }
        let title = if chart.child_local("autoTitleDeleted").and_then(|a| a.attr("val")).is_some_and(|v| v == "1") && chart.child_local("title").is_none() {
            String::new()
        } else {
            let t = text_of(chart.child_local("title"));
            if t.is_empty() && chart.child_local("title").is_some() && series.len() == 1 { series[0].name.clone() } else { t }
        };
        let palette = (1..=6).filter_map(|i| tc.theme_color(&format!("accent{i}"))).collect();
        Some(Chart { kind, stacked, title, categories, series, legend: chart.child_local("legend").is_some(), palette })
    }

    fn color(&self, i: usize, own: Option<Color>) -> Color {
        if let Some(c) = own {
            return c;
        }
        let base: Vec<Color> = if self.palette.is_empty() {
            vec![Color(0x15, 0x60, 0x82), Color(0xE9, 0x71, 0x32), Color(0x19, 0x6B, 0x24), Color(0x0F, 0x9E, 0xD5), Color(0xA0, 0x2B, 0x93), Color(0x4E, 0xA7, 0x2E)]
        } else {
            self.palette.clone()
        };
        let c = base[i % base.len()];
        // Later rounds of the palette get darker, as in Office.
        if i >= base.len() { c.shade(0.6) } else { c }
    }

    /// Draw the chart in a `w` x `h` box (items relative to its top-left).
    pub fn items(&self, fonts: &FontDb, w: f32, h: f32) -> Vec<Item> {
        let mut out = vec![Item::Rect { x: 0.0, y: 0.0, w, h, color: Color::WHITE }];
        let grey = Color(0x59, 0x59, 0x59);
        let mut top = 8.0;
        if !self.title.is_empty() {
            text(fonts, &mut out, &self.title, 14.0, grey, w / 2.0, top + 14.0, 0.5);
            top += 26.0;
        }
        let pie = matches!(self.kind, ChartKind::Pie | ChartKind::Doughnut);
        // Legend entries: series, or categories for pies.
        let entries: Vec<(String, Color)> = if pie {
            self.categories.iter().enumerate().map(|(i, c)| (c.clone(), self.color(i, None))).collect()
        } else {
            self.series.iter().enumerate().map(|(i, s)| (if s.name.is_empty() { format!("Series {}", i + 1) } else { s.name.clone() }, self.color(i, s.color))).collect()
        };
        let mut bottom = h - 6.0;
        if self.legend && !entries.is_empty() {
            let widths: Vec<f32> = entries.iter().map(|(n, _)| measure(fonts, n, 9.0) + 18.0).collect();
            let total: f32 = widths.iter().sum();
            let mut x = (w - total) / 2.0;
            let y = bottom - 6.0;
            for ((name, c), wd) in entries.iter().zip(&widths) {
                out.push(Item::Rect { x, y: y - 6.0, w: 7.0, h: 7.0, color: *c });
                text(fonts, &mut out, name, 9.0, grey, x + 10.0, y + 1.0, 0.0);
                x += wd;
            }
            bottom -= 20.0;
        }
        if pie {
            self.draw_pie(&mut out, w, top, bottom);
            return out;
        }
        // Value range and a "nice" step.
        let ncat = self.categories.len().max(1);
        let (mut lo, mut hi) = (0.0f64, 0.0f64);
        for c in 0..ncat {
            if self.stacked {
                let (p, n): (f64, f64) = self.series.iter().map(|s| s.values.get(c).copied().unwrap_or(0.0)).fold((0.0, 0.0), |(p, n), v| if v >= 0.0 { (p + v, n) } else { (p, n + v) });
                hi = hi.max(p);
                lo = lo.min(n);
            } else {
                for s in &self.series {
                    let v = s.values.get(c).copied().unwrap_or(0.0);
                    hi = hi.max(v);
                    lo = lo.min(v);
                }
            }
        }
        if hi <= lo {
            hi = lo + 1.0;
        }
        let raw = (hi - lo) / 6.0;
        let mag = 10f64.powf(raw.log10().floor());
        let step = [1.0, 2.0, 2.5, 5.0, 10.0].iter().map(|m| m * mag).find(|s| *s >= raw).unwrap_or(10.0 * mag);
        let hi = (hi / step).ceil() * step;
        let lo = (lo / step).floor() * step;
        let labels: Vec<String> = {
            let mut v = Vec::new();
            let mut t = lo;
            while t <= hi + step * 0.01 {
                v.push(fmt_num(t, step));
                t += step;
            }
            v
        };
        let horizontal = self.kind == ChartKind::Bar;
        let label_w = if horizontal { self.categories.iter().map(|c| measure(fonts, c, 9.0)).fold(0.0, f32::max) } else { labels.iter().map(|l| measure(fonts, l, 9.0)).fold(0.0, f32::max) };
        let (px0, px1) = (12.0 + label_w + 6.0, w - 14.0);
        let (py0, py1) = (top + 6.0, bottom - 16.0);
        if px1 - px0 < 10.0 || py1 - py0 < 10.0 {
            return out;
        }
        let grid = Color(0xD9, 0xD9, 0xD9);
        let span = (hi - lo) as f32;
        // Value → position along the value axis.
        let vpos = |v: f64| -> f32 {
            let t = ((v - lo) as f32) / span;
            if horizontal { px0 + t * (px1 - px0) } else { py1 - t * (py1 - py0) }
        };
        for (k, l) in labels.iter().enumerate() {
            let v = lo + step * k as f64;
            let p = vpos(v);
            if horizontal {
                out.push(Item::Rect { x: p - 0.25, y: py0, w: 0.5, h: py1 - py0, color: grid });
                text(fonts, &mut out, l, 9.0, grey, p, py1 + 12.0, 0.5);
            } else {
                out.push(Item::Rect { x: px0, y: p - 0.25, w: px1 - px0, h: 0.5, color: grid });
                text(fonts, &mut out, l, 9.0, grey, px0 - 5.0, p + 3.0, 1.0);
            }
        }
        // Category axis.
        let cat_len = if horizontal { py1 - py0 } else { px1 - px0 };
        let slot = cat_len / ncat as f32;
        let zero = vpos(0.0f64.clamp(lo, hi));
        if horizontal {
            out.push(Item::Rect { x: zero - 0.4, y: py0, w: 0.8, h: py1 - py0, color: Color(0xBF, 0xBF, 0xBF) });
        } else {
            out.push(Item::Rect { x: px0, y: zero - 0.4, w: px1 - px0, h: 0.8, color: Color(0xBF, 0xBF, 0xBF) });
        }
        for (i, c) in self.categories.iter().enumerate() {
            let mid = slot * (i as f32 + 0.5);
            if horizontal {
                // Bar charts list categories bottom-up.
                text(fonts, &mut out, c, 9.0, grey, px0 - 5.0, py1 - mid + 3.0, 1.0);
            } else {
                let label: String = if measure(fonts, c, 9.0) > slot { c.chars().take(((slot / 5.0) as usize).max(1)).collect() } else { c.clone() };
                text(fonts, &mut out, &label, 9.0, grey, px0 + mid, py1 + 12.0, 0.5);
            }
        }
        let ns = self.series.len().max(1);
        match self.kind {
            ChartKind::Column | ChartKind::Bar => {
                // Office defaults: gap width 219%, overlap -27% (clustered) or 100% (stacked).
                let group = slot / (1.0 + 2.19 / if self.stacked { 1.0 } else { ns as f32 * 0.9 });
                let bar = if self.stacked { group } else { group / (ns as f32 - 0.27 * (ns as f32 - 1.0)) };
                for c in 0..ncat {
                    let (mut pos, mut neg) = (0.0f64, 0.0f64);
                    for (si, s) in self.series.iter().enumerate() {
                        let v = s.values.get(c).copied().unwrap_or(0.0);
                        let (from, to) = if self.stacked {
                            if v >= 0.0 {
                                pos += v;
                                (pos - v, pos)
                            } else {
                                neg += v;
                                (neg - v, neg)
                            }
                        } else {
                            (0.0, v)
                        };
                        let (a, b) = (vpos(from), vpos(to));
                        let off = if self.stacked { (slot - bar) / 2.0 } else { (slot - group) / 2.0 + si as f32 * bar * 0.73 };
                        let col = self.color(si, s.color);
                        if horizontal {
                            let y = py1 - slot * (c as f32 + 1.0) + off;
                            out.push(Item::Rect { x: a.min(b), y, w: (b - a).abs(), h: bar, color: col });
                        } else {
                            let x = px0 + slot * c as f32 + off;
                            out.push(Item::Rect { x, y: a.min(b), w: bar, h: (b - a).abs(), color: col });
                        }
                    }
                }
            }
            ChartKind::Line | ChartKind::Area => {
                let mut base = vec![0.0f64; ncat];
                for (si, s) in self.series.iter().enumerate() {
                    let col = self.color(si, s.color);
                    let pts: Vec<(f32, f32)> = (0..ncat)
                        .map(|c| {
                            let v = s.values.get(c).copied().unwrap_or(0.0) + if self.stacked { base[c] } else { 0.0 };
                            (px0 + slot * (c as f32 + 0.5), vpos(v))
                        })
                        .collect();
                    if self.kind == ChartKind::Area {
                        let mut poly = pts.clone();
                        for c in (0..ncat).rev() {
                            poly.push((px0 + slot * (c as f32 + 0.5), vpos(if self.stacked { base[c] } else { 0.0 })));
                        }
                        out.push(Item::Path { pts: poly, closed: true, fill: Some(col), stroke: None });
                    } else {
                        out.push(Item::Path { pts: pts.clone(), closed: false, fill: None, stroke: Some((col, 2.25)) });
                        for p in &pts {
                            out.push(Item::Path { pts: circle(p.0, p.1, 2.5, 10), closed: true, fill: Some(col), stroke: None });
                        }
                    }
                    if self.stacked {
                        for (c, b) in base.iter_mut().enumerate().take(ncat) {
                            *b += s.values.get(c).copied().unwrap_or(0.0);
                        }
                    }
                }
            }
            _ => {}
        }
        out
    }

    fn draw_pie(&self, out: &mut Vec<Item>, w: f32, top: f32, bottom: f32) {
        let Some(s) = self.series.first() else { return };
        let total: f64 = s.values.iter().map(|v| v.max(0.0)).sum();
        if total <= 0.0 {
            return;
        }
        let r = ((bottom - top) / 2.0 - 6.0).min(w / 2.0 - 10.0).max(5.0);
        let (cx, cy) = (w / 2.0, (top + bottom) / 2.0);
        let mut a0 = -std::f32::consts::FRAC_PI_2;
        for (i, v) in s.values.iter().enumerate() {
            let frac = (v.max(0.0) / total) as f32;
            let a1 = a0 + frac * std::f32::consts::TAU;
            let steps = ((frac * 72.0).ceil() as usize).max(2);
            let mut pts = vec![(cx, cy)];
            for k in 0..=steps {
                let a = a0 + (a1 - a0) * k as f32 / steps as f32;
                pts.push((cx + r * a.cos(), cy + r * a.sin()));
            }
            out.push(Item::Path { pts, closed: true, fill: Some(self.color(i, None)), stroke: Some((Color::WHITE, 1.0)) });
            a0 = a1;
        }
        if self.kind == ChartKind::Doughnut {
            out.push(Item::Path { pts: circle(cx, cy, r * 0.5, 64), closed: true, fill: Some(Color::WHITE), stroke: None });
        }
    }

    /// The chart part XML (`word/charts/chartN.xml`).
    pub fn to_xml(&self) -> String {
        let esc = |t: &str| {
            let mut o = String::new();
            crate::xml::escape_text(t, &mut o);
            o
        };
        let pie = matches!(self.kind, ChartKind::Pie | ChartKind::Doughnut);
        let mut sers = String::new();
        for (i, s) in self.series.iter().enumerate() {
            let cat: String = self.categories.iter().enumerate().map(|(k, c)| format!(r#"<c:pt idx="{k}"><c:v>{}</c:v></c:pt>"#, esc(c))).collect();
            let val: String = s.values.iter().enumerate().map(|(k, v)| format!(r#"<c:pt idx="{k}"><c:v>{v}</c:v></c:pt>"#)).collect();
            let col = s.color.map(|c| c.to_hex()).unwrap_or_else(|| self.color(i, None).to_hex());
            let sppr = if pie {
                String::new()
            } else if self.kind == ChartKind::Line {
                format!(r#"<c:spPr><a:ln w="28575" cap="rnd"><a:solidFill><a:srgbClr val="{col}"/></a:solidFill><a:round/></a:ln></c:spPr><c:marker><c:symbol val="circle"/><c:size val="5"/></c:marker>"#)
            } else {
                format!(r#"<c:spPr><a:solidFill><a:srgbClr val="{col}"/></a:solidFill></c:spPr>"#)
            };
            let dpts: String = if pie {
                (0..self.categories.len()).map(|k| format!(r#"<c:dPt><c:idx val="{k}"/><c:bubble3D val="0"/><c:spPr><a:solidFill><a:srgbClr val="{}"/></a:solidFill><a:ln w="19050"><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></a:ln></c:spPr></c:dPt>"#, self.color(k, None).to_hex())).collect()
            } else {
                String::new()
            };
            let inv = if matches!(self.kind, ChartKind::Column | ChartKind::Bar) { r#"<c:invertIfNegative val="0"/>"# } else { "" };
            let smooth = if self.kind == ChartKind::Line { r#"<c:smooth val="0"/>"# } else { "" };
            sers.push_str(&format!(
                r#"<c:ser><c:idx val="{i}"/><c:order val="{i}"/><c:tx><c:v>{}</c:v></c:tx>{sppr}{inv}{dpts}<c:cat><c:strLit><c:ptCount val="{}"/>{cat}</c:strLit></c:cat><c:val><c:numLit><c:formatCode>General</c:formatCode><c:ptCount val="{}"/>{val}</c:numLit></c:val>{smooth}</c:ser>"#,
                esc(&s.name),
                self.categories.len(),
                s.values.len()
            ));
        }
        let grouping = |stacked_word: &'static str| if self.stacked { stacked_word } else { "clustered" };
        let axes_ids = r#"<c:axId val="500000001"/><c:axId val="500000002"/>"#;
        let plot = match self.kind {
            ChartKind::Column | ChartKind::Bar => format!(
                r#"<c:barChart><c:barDir val="{}"/><c:grouping val="{}"/><c:varyColors val="0"/>{sers}<c:gapWidth val="219"/><c:overlap val="{}"/>{axes_ids}</c:barChart>"#,
                if self.kind == ChartKind::Bar { "bar" } else { "col" },
                grouping("stacked"),
                if self.stacked { 100 } else { -27 }
            ),
            ChartKind::Line => format!(r#"<c:lineChart><c:grouping val="{}"/><c:varyColors val="0"/>{sers}<c:marker val="1"/>{axes_ids}</c:lineChart>"#, if self.stacked { "stacked" } else { "standard" }),
            ChartKind::Area => format!(r#"<c:areaChart><c:grouping val="{}"/><c:varyColors val="0"/>{sers}{axes_ids}</c:areaChart>"#, if self.stacked { "stacked" } else { "standard" }),
            ChartKind::Pie => format!(r#"<c:pieChart><c:varyColors val="1"/>{sers}<c:firstSliceAng val="0"/></c:pieChart>"#),
            ChartKind::Doughnut => format!(r#"<c:doughnutChart><c:varyColors val="1"/>{sers}<c:firstSliceAng val="0"/><c:holeSize val="50"/></c:doughnutChart>"#),
        };
        let axes = if pie {
            String::new()
        } else {
            let (cat_pos, val_pos) = if self.kind == ChartKind::Bar { ("l", "b") } else { ("b", "l") };
            format!(
                r#"<c:catAx><c:axId val="500000001"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="{cat_pos}"/><c:numFmt formatCode="General" sourceLinked="1"/><c:majorTickMark val="none"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/><c:crossAx val="500000002"/><c:crosses val="autoZero"/><c:auto val="1"/><c:lblAlgn val="ctr"/><c:lblOffset val="100"/><c:noMultiLvlLbl val="0"/></c:catAx><c:valAx><c:axId val="500000002"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="{val_pos}"/><c:majorGridlines><c:spPr><a:ln w="9525"><a:solidFill><a:srgbClr val="D9D9D9"/></a:solidFill></a:ln></c:spPr></c:majorGridlines><c:numFmt formatCode="General" sourceLinked="1"/><c:majorTickMark val="none"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/><c:crossAx val="500000001"/><c:crosses val="autoZero"/><c:crossBetween val="between"/></c:valAx>"#
            )
        };
        let title = if self.title.is_empty() {
            r#"<c:autoTitleDeleted val="1"/>"#.to_string()
        } else {
            format!(r#"<c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="1400"/></a:pPr><a:r><a:rPr lang="en-US"/><a:t>{}</a:t></a:r></a:p></c:rich></c:tx><c:overlay val="0"/></c:title><c:autoTitleDeleted val="0"/>"#, esc(&self.title))
        };
        let legend = if self.legend { r#"<c:legend><c:legendPos val="b"/><c:overlay val="0"/></c:legend>"# } else { "" };
        format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><c:date1904 val="0"/><c:roundedCorners val="0"/><c:chart>{title}<c:plotArea><c:layout/>{plot}{axes}</c:plotArea>{legend}<c:plotVisOnly val="1"/><c:dispBlanksAs val="gap"/></c:chart><c:spPr><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill><a:ln><a:noFill/></a:ln></c:spPr></c:chartSpace>"#
        )
    }
}

fn fmt_num(v: f64, step: f64) -> String {
    if step >= 1.0 && (v - v.round()).abs() < 1e-9 {
        format!("{}", v.round() as i64)
    } else {
        let d = (-step.log10().floor()).max(0.0) as usize + 1;
        format!("{:.*}", d.min(4), v).trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// A polygon approximating a circle.
pub fn circle(cx: f32, cy: f32, r: f32, n: usize) -> Vec<(f32, f32)> {
    (0..n).map(|k| {
        let a = k as f32 / n as f32 * std::f32::consts::TAU;
        (cx + r * a.cos(), cy + r * a.sin())
    }).collect()
}

/// Width of `s` in the chart font (Aptos/Calibri) at `size`.
pub fn measure(fonts: &FontDb, s: &str, size: f32) -> f32 {
    let f = fonts.resolve("Aptos", false, false);
    s.chars().map(|c| f.font.advance(c, size)).sum()
}

/// A text run with its baseline at `y`; `align` 0 = left at x, 0.5 = centred, 1 = right.
#[allow(clippy::too_many_arguments)]
pub fn text(fonts: &FontDb, out: &mut Vec<Item>, s: &str, size: f32, color: Color, x: f32, y: f32, align: f32) {
    if s.is_empty() {
        return;
    }
    let fm = fonts.resolve("Aptos", false, false);
    let w = measure(fonts, s, size);
    let mut gx = x - w * align;
    let mut glyphs = Vec::new();
    let mut chars = Vec::new();
    for c in s.chars() {
        let (g, adv) = fm.font.glyph(c);
        if c != ' ' {
            glyphs.push((g, gx));
            chars.push(c);
        }
        gx += adv * size / fm.font.upm;
    }
    if !glyphs.is_empty() {
        out.push(Item::Glyphs { font: fm.font.clone(), size, color, y, glyphs, chars, synth_bold: fm.synth_bold, synth_italic: fm.synth_italic, scale_x: 1.0, fx: TextFx::default() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chart_round_trips_through_xml() {
        let doc = crate::document::Document::new_blank();
        let tc = doc.theme_ctx();
        for (k, _) in KINDS {
            let c = Chart { kind: *k, palette: Vec::new(), ..Default::default() };
            let x = crate::xml::parse_str(&c.to_xml()).unwrap();
            let back = Chart::parse(&x.root, &tc).unwrap();
            assert_eq!(back.kind, *k);
            assert_eq!(back.categories, c.categories);
            assert_eq!(back.series.iter().map(|s| s.values.clone()).collect::<Vec<_>>(), c.series.iter().map(|s| s.values.clone()).collect::<Vec<_>>());
            assert_eq!(back.title, "Chart Title");
            let fonts = FontDb::load_system();
            assert!(back.items(&fonts, 400.0, 250.0).len() > 10);
        }
    }
}
