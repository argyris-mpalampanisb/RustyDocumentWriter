//! Paste from other programs: the HTML a browser, Word or LibreOffice puts on the clipboard,
//! turned into document blocks (`clipboard::Fragment::from_html`).
//!
//! Headings, paragraphs, bold/italic/underline/strike, super/subscript, colour, size, font,
//! highlight, links, bullet and numbered lists, tables, and pictures whose data is in the
//! HTML (`data:` URIs). Nothing is ever fetched: a picture that only links to the web is left
//! out, and only http(s)/mailto links are kept.

use crate::model::{Block, Inline, Paragraph, Run, RunItem};
use crate::props::{PPR_ORDER, RPR_ORDER};
use crate::xml::{Element, Node};

/// Placeholder list ids (`w:numId`), resolved to real lists when pasted.
pub const BULLET_LIST: &str = "rdw-html-bullet";
pub const NUMBER_LIST: &str = "rdw-html-number";

/// The converted HTML. Relationship ids in `blocks` are placeholders listed in `images` and
/// `links`; the paste gives them real ones.
#[derive(Debug, Default)]
pub struct HtmlContent {
    pub blocks: Vec<Block>,
    /// (placeholder relationship id, bytes, file extension)
    pub images: Vec<(String, Vec<u8>, String)>,
    /// (placeholder relationship id, URL)
    pub links: Vec<(String, String)>,
}

// ---------------------------------------------------------------------------
// Tokens

#[derive(Debug, PartialEq)]
enum Tok {
    Open(String, Vec<(String, String)>, bool),
    Close(String),
    Text(String),
}

/// Elements whose content is not shown.
const SKIP_CONTENT: &[&str] = &["style", "script", "head", "title", "template", "noscript", "xml"];
const VOID: &[&str] = &["br", "img", "hr", "meta", "link", "input", "col", "wbr", "area", "base", "source"];

fn tokenize(html: &str) -> Vec<Tok> {
    let c: Vec<char> = html.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let mut text = String::new();
    let flush = |text: &mut String, out: &mut Vec<Tok>| {
        if !text.is_empty() {
            out.push(Tok::Text(decode_entities(text)));
            text.clear();
        }
    };
    let starts = |i: usize, s: &str| s.chars().enumerate().all(|(k, ch)| c.get(i + k).is_some_and(|x| x.eq_ignore_ascii_case(&ch)));
    while i < c.len() {
        if c[i] != '<' {
            text.push(c[i]);
            i += 1;
            continue;
        }
        if starts(i, "<!--") {
            flush(&mut text, &mut out);
            let mut j = i + 4;
            while j < c.len() && !starts(j, "-->") {
                j += 1;
            }
            i = j + 3;
            continue;
        }
        let next = c.get(i + 1).copied().unwrap_or(' ');
        if next == '!' || next == '?' {
            // <!DOCTYPE ...>, <![if ...]>, <?xml ...?>
            flush(&mut text, &mut out);
            while i < c.len() && c[i] != '>' {
                i += 1;
            }
            i += 1;
            continue;
        }
        if !(next.is_ascii_alphabetic() || next == '/') {
            text.push('<');
            i += 1;
            continue;
        }
        flush(&mut text, &mut out);
        let closing = next == '/';
        let mut j = i + if closing { 2 } else { 1 };
        let name_start = j;
        while j < c.len() && !c[j].is_whitespace() && c[j] != '>' && c[j] != '/' {
            j += 1;
        }
        // Prefixed names (Word's o:p, v:shape...) stay as they are: unknown inline elements.
        let name: String = c[name_start..j].iter().collect::<String>().to_ascii_lowercase();
        let mut attrs = Vec::new();
        let mut self_closing = false;
        loop {
            while j < c.len() && c[j].is_whitespace() {
                j += 1;
            }
            if j >= c.len() {
                break;
            }
            if c[j] == '>' {
                j += 1;
                break;
            }
            if c[j] == '/' {
                self_closing = true;
                j += 1;
                continue;
            }
            let a0 = j;
            while j < c.len() && !c[j].is_whitespace() && c[j] != '=' && c[j] != '>' && c[j] != '/' {
                j += 1;
            }
            let an: String = c[a0..j].iter().collect::<String>().to_ascii_lowercase();
            let mut val = String::new();
            while j < c.len() && c[j].is_whitespace() {
                j += 1;
            }
            if j < c.len() && c[j] == '=' {
                j += 1;
                while j < c.len() && c[j].is_whitespace() {
                    j += 1;
                }
                if j < c.len() && (c[j] == '"' || c[j] == '\'') {
                    let q = c[j];
                    j += 1;
                    let v0 = j;
                    while j < c.len() && c[j] != q {
                        j += 1;
                    }
                    val = c[v0..j.min(c.len())].iter().collect();
                    j += 1;
                } else {
                    let v0 = j;
                    while j < c.len() && !c[j].is_whitespace() && c[j] != '>' {
                        j += 1;
                    }
                    val = c[v0..j].iter().collect();
                }
            }
            if !an.is_empty() {
                attrs.push((an, decode_entities(&val)));
            }
        }
        i = j;
        if closing {
            out.push(Tok::Close(name));
        } else if SKIP_CONTENT.contains(&name.as_str()) && !self_closing {
            // Skip to the matching close tag.
            let close = format!("</{name}");
            while i < c.len() && !starts(i, &close) {
                i += 1;
            }
            while i < c.len() && c[i] != '>' {
                i += 1;
            }
            i += 1;
        } else {
            out.push(Tok::Open(name, attrs, self_closing));
        }
    }
    flush(&mut text, &mut out);
    out
}

fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(k) = rest.find('&') {
        out.push_str(&rest[..k]);
        rest = &rest[k..];
        let end = rest.find(';').filter(|e| *e <= 10);
        let Some(e) = end else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..e];
        let ch = if let Some(num) = name.strip_prefix('#') {
            let v = if let Some(h) = num.strip_prefix(['x', 'X']) { u32::from_str_radix(h, 16).ok() } else { num.parse::<u32>().ok() };
            v.and_then(char::from_u32)
        } else {
            match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some('\u{a0}'),
                "copy" => Some('©'),
                "reg" => Some('®'),
                "trade" => Some('™'),
                "hellip" => Some('…'),
                "mdash" => Some('—'),
                "ndash" => Some('–'),
                "lsquo" => Some('‘'),
                "rsquo" => Some('’'),
                "ldquo" => Some('“'),
                "rdquo" => Some('”'),
                "bull" => Some('•'),
                "middot" => Some('·'),
                "euro" => Some('€'),
                "deg" => Some('°'),
                "times" => Some('×'),
                _ => None,
            }
        };
        match ch {
            Some(ch) => {
                out.push(ch);
                rest = &rest[e + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

// ---------------------------------------------------------------------------
// Formatting

#[derive(Clone, Debug, Default, PartialEq)]
struct Fmt {
    b: bool,
    i: bool,
    u: bool,
    s: bool,
    sup: bool,
    sub: bool,
    color: Option<String>,
    size: Option<f32>,
    font: Option<String>,
    shade: Option<String>,
    link: Option<String>,
    mono: bool,
}

fn hex_color(v: &str) -> Option<String> {
    let v = v.trim().to_ascii_lowercase();
    if let Some(h) = v.strip_prefix('#') {
        let h: String = match h.len() {
            3 => h.chars().flat_map(|c| [c, c]).collect(),
            6 => h.to_string(),
            8 => h[..6].to_string(),
            _ => return None,
        };
        return h.chars().all(|c| c.is_ascii_hexdigit()).then(|| h.to_ascii_uppercase());
    }
    if let Some(inner) = v.strip_prefix("rgba(").or_else(|| v.strip_prefix("rgb(")) {
        let parts: Vec<&str> = inner.trim_end_matches(')').split(',').map(str::trim).collect();
        if parts.len() == 4 && parts[3].parse::<f32>().is_ok_and(|a| a < 0.05) {
            return None; // transparent
        }
        let n: Vec<u8> = parts.iter().take(3).filter_map(|p| p.parse::<f32>().ok()).map(|x| x.clamp(0.0, 255.0) as u8).collect();
        return (n.len() == 3).then(|| format!("{:02X}{:02X}{:02X}", n[0], n[1], n[2]));
    }
    let named = match v.as_str() {
        "black" => "000000",
        "white" => "FFFFFF",
        "red" => "FF0000",
        "green" => "008000",
        "blue" => "0000FF",
        "yellow" => "FFFF00",
        "orange" => "FFA500",
        "purple" => "800080",
        "gray" | "grey" => "808080",
        "silver" => "C0C0C0",
        "maroon" => "800000",
        "navy" => "000080",
        "teal" => "008080",
        "olive" => "808000",
        "lime" => "00FF00",
        "aqua" | "cyan" => "00FFFF",
        "fuchsia" | "magenta" => "FF00FF",
        _ => return None,
    };
    Some(named.to_string())
}

fn css_length_pt(v: &str) -> Option<f32> {
    let v = v.trim().to_ascii_lowercase();
    let num = |s: &str| s.trim().parse::<f32>().ok();
    if let Some(n) = v.strip_suffix("pt") {
        num(n)
    } else if let Some(n) = v.strip_suffix("px") {
        num(n).map(|x| x * 0.75)
    } else {
        None
    }
}

impl Fmt {
    /// Apply an element's own meaning and its `style` attribute.
    fn apply(&mut self, tag: &str, attrs: &[(String, String)], links: &mut Vec<(String, String)>) {
        match tag {
            "b" | "strong" => self.b = true,
            "i" | "em" | "cite" | "dfn" | "var" => self.i = true,
            "u" | "ins" => self.u = true,
            "s" | "strike" | "del" => self.s = true,
            "sup" => self.sup = true,
            "sub" => self.sub = true,
            "code" | "kbd" | "samp" | "tt" | "pre" => self.mono = true,
            "th" => self.b = true,
            "a" => {
                let href = attrs.iter().find(|(k, _)| k == "href").map(|(_, v)| v.trim().to_string()).unwrap_or_default();
                let lower = href.to_ascii_lowercase();
                if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:") {
                    let rid = match links.iter().find(|(_, u)| *u == href) {
                        Some((r, _)) => r.clone(),
                        None => {
                            let r = format!("rIdHtmlLink{}", links.len() + 1);
                            links.push((r.clone(), href));
                            r
                        }
                    };
                    self.link = Some(rid);
                }
            }
            "font" => {
                if let Some(c) = attrs.iter().find(|(k, _)| k == "color").and_then(|(_, v)| hex_color(v)) {
                    self.color = Some(c);
                }
                if let Some((_, f)) = attrs.iter().find(|(k, _)| k == "face") {
                    self.font = first_family(f);
                }
            }
            _ => {}
        }
        if let Some((_, style)) = attrs.iter().find(|(k, _)| k == "style") {
            for decl in style.split(';') {
                let Some((p, v)) = decl.split_once(':') else { continue };
                let (p, v) = (p.trim().to_ascii_lowercase(), v.trim().trim_end_matches("!important").trim());
                let vl = v.to_ascii_lowercase();
                match p.as_str() {
                    "font-weight" => self.b = vl == "bold" || vl == "bolder" || vl.parse::<u32>().is_ok_and(|w| w >= 600),
                    "font-style" => self.i = vl == "italic" || vl == "oblique",
                    "text-decoration" | "text-decoration-line" => {
                        if vl.contains("underline") {
                            self.u = true;
                        }
                        if vl.contains("line-through") {
                            self.s = true;
                        }
                        if vl == "none" {
                            self.u = false;
                            self.s = false;
                        }
                    }
                    "vertical-align" => {
                        self.sup = vl == "super";
                        self.sub = vl == "sub";
                    }
                    "color" => self.color = hex_color(v),
                    "background-color" | "background" | "mso-highlight" => self.shade = hex_color(v.split_whitespace().next().unwrap_or("")),
                    "font-size" => {
                        if let Some(pt) = css_length_pt(v) {
                            self.size = Some(pt.clamp(1.0, 400.0));
                        }
                    }
                    "font-family" => self.font = first_family(v),
                    _ => {}
                }
            }
        }
    }

    fn rpr(&self) -> Option<Element> {
        let mut r = Element::new("w:rPr");
        if self.link.is_some() {
            r.set_child(Element::new("w:rStyle").with_attr("w:val", "Hyperlink"), RPR_ORDER);
        }
        if self.b {
            crate::edit::set_toggle(&mut r, "w:b", true);
        }
        if self.i {
            crate::edit::set_toggle(&mut r, "w:i", true);
        }
        if self.u {
            crate::edit::set_underline(&mut r, true);
        }
        if self.s {
            crate::edit::set_effect(&mut r, "w:strike", true);
        }
        if self.sup || self.sub {
            crate::edit::set_vert_align(&mut r, Some(if self.sup { "superscript" } else { "subscript" }));
        }
        // Black text and white backgrounds are what pages already are: leave them to the document.
        if let Some(c) = self.color.as_deref().filter(|c| *c != "000000") {
            crate::edit::set_color(&mut r, Some(c));
        }
        if let Some(s) = self.shade.as_deref().filter(|c| *c != "FFFFFF") {
            r.set_child(Element::new("w:shd").with_attr("w:val", "clear").with_attr("w:color", "auto").with_attr("w:fill", s), RPR_ORDER);
        }
        if let Some(sz) = self.size {
            crate::edit::set_size(&mut r, (sz * 2.0).round() / 2.0);
        }
        let font = if self.mono && self.font.is_none() { Some("Courier New".to_string()) } else { self.font.clone() };
        if let Some(f) = font {
            crate::edit::set_font(&mut r, &f);
        }
        (!r.children.is_empty()).then_some(r)
    }
}

/// The first family of a CSS font-family list (generic families are left to the document).
fn first_family(v: &str) -> Option<String> {
    let f = v.split(',').next()?.trim().trim_matches(['"', '\'']).trim();
    let generic = ["serif", "sans-serif", "monospace", "cursive", "fantasy", "system-ui", "inherit", "initial", "-apple-system"];
    (!f.is_empty() && !generic.contains(&f.to_ascii_lowercase().as_str())).then(|| f.to_string())
}

// ---------------------------------------------------------------------------
// Building blocks

struct Cell {
    blocks: Vec<Block>,
    span: usize,
}

struct TableB {
    rows: Vec<Vec<Cell>>,
    /// The blocks of the cell being filled.
    cell: Option<(Vec<Block>, usize)>,
    /// The paragraph style context outside the table.
    outer_blocks: Vec<Block>,
}

struct Builder {
    out: Vec<Block>,
    para: Option<Paragraph>,
    /// Open block elements (innermost last), for paragraph styles.
    ctx: Vec<String>,
    /// Open lists: true = bullets.
    lists: Vec<bool>,
    fmt: Vec<(String, Fmt)>,
    tables: Vec<TableB>,
    pre: usize,
    /// The last character added to this paragraph was a space (whitespace collapsing).
    space: bool,
    content: HtmlContent,
}

const BLOCKS: &[&str] = &[
    "p", "div", "h1", "h2", "h3", "h4", "h5", "h6", "li", "blockquote", "pre", "section", "article", "header", "footer", "main", "nav", "aside",
    "figure", "figcaption", "address", "dt", "dd", "center", "body", "html", "form", "fieldset", "caption",
];

impl Builder {
    fn cur(&self) -> Fmt {
        self.fmt.last().map(|f| f.1.clone()).unwrap_or_default()
    }

    fn para_props(&self) -> Option<Element> {
        let mut ppr = Element::new("w:pPr");
        let mut set = false;
        for tag in self.ctx.iter().rev() {
            let style = match tag.as_str() {
                "h1" => Some("Heading1"),
                "h2" => Some("Heading2"),
                "h3" => Some("Heading3"),
                "h4" => Some("Heading4"),
                "h5" => Some("Heading5"),
                "h6" => Some("Heading6"),
                "blockquote" => Some("Quote"),
                _ => None,
            };
            if let Some(s) = style {
                crate::edit::set_style(&mut ppr, s);
                set = true;
                break;
            }
            if tag == "li" {
                let bullet = self.lists.last().copied().unwrap_or(true);
                crate::edit::set_style(&mut ppr, "ListParagraph");
                crate::edit::set_numbering(&mut ppr, Some(if bullet { BULLET_LIST } else { NUMBER_LIST }), self.lists.len().saturating_sub(1).min(8));
                set = true;
                break;
            }
            if tag == "center" {
                crate::edit::set_jc(&mut ppr, "center");
                set = true;
            }
        }
        set.then_some(ppr)
    }

    fn ensure_para(&mut self) -> &mut Paragraph {
        if self.para.is_none() {
            let ppr = self.para_props();
            self.para = Some(Paragraph { ppr, ..Default::default() });
            self.space = true;
        }
        self.para.as_mut().unwrap()
    }

    fn container(&mut self) -> &mut Vec<Block> {
        match self.tables.last_mut() {
            Some(TableB { cell: Some((blocks, _)), .. }) => blocks,
            _ => &mut self.out,
        }
    }

    fn flush(&mut self) {
        if let Some(mut p) = self.para.take() {
            // Trailing spaces of a paragraph aren't shown in HTML.
            if let Some(Inline::Run(r)) = p.inlines.last_mut()
                && let Some(RunItem::Text(t)) = r.items.last_mut()
            {
                let trimmed = t.trim_end_matches(' ').len();
                t.truncate(trimmed);
            }
            if p.char_len() > 0 || p.ppr.is_some() {
                self.container().push(Block::Paragraph(p));
            }
        }
    }

    fn push_item(&mut self, item: RunItem) {
        let f = self.cur();
        let rpr = f.rpr();
        let link = f.link.clone();
        let p = self.ensure_para();
        let run = Inline::Run(Run { rpr, items: vec![item], attrs: Vec::new() });
        match link {
            Some(rid) => {
                // Neighbouring runs of the same link share one w:hyperlink.
                if let Some(Inline::Container { shell, children }) = p.inlines.last_mut()
                    && shell.name == "w:hyperlink"
                    && shell.attr("r:id") == Some(rid.as_str())
                {
                    children.push(run);
                } else {
                    let shell = Element::new("w:hyperlink").with_attr("r:id", rid.as_str()).with_attr("w:history", "1");
                    p.inlines.push(Inline::Container { shell, children: vec![run] });
                }
            }
            None => p.inlines.push(run),
        }
    }

    fn text(&mut self, t: &str) {
        if self.pre > 0 {
            let mut first = true;
            for line in t.split('\n') {
                if !first {
                    self.push_item(RunItem::Break { kind: None, clear: None });
                }
                first = false;
                let line = line.trim_end_matches('\r');
                for (k, seg) in line.split('\t').enumerate() {
                    if k > 0 {
                        self.push_item(RunItem::Tab);
                    }
                    if !seg.is_empty() {
                        self.push_item(RunItem::Text(seg.to_string()));
                    }
                }
            }
            return;
        }
        // Collapse whitespace as HTML does; no leading space in a paragraph.
        let mut s = String::new();
        let mut space = if self.para.is_some() { self.space } else { true };
        for ch in t.chars() {
            if ch.is_whitespace() && ch != '\u{a0}' {
                if !space {
                    s.push(' ');
                    space = true;
                }
            } else {
                s.push(if ch == '\u{a0}' { ' ' } else { ch });
                space = false;
            }
        }
        if s.is_empty() {
            return;
        }
        self.ensure_para();
        self.space = space;
        self.push_item(RunItem::Text(s));
    }

    fn image(&mut self, attrs: &[(String, String)]) {
        let get = |k: &str| attrs.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str());
        let Some(src) = get("src") else { return };
        // Only pictures that come with the HTML: never fetched from the web or the disk.
        let Some(rest) = src.trim().strip_prefix("data:") else { return };
        let Some((meta, data)) = rest.split_once(',') else { return };
        if !meta.ends_with(";base64") {
            return;
        }
        let ext = match meta.trim_end_matches(";base64").to_ascii_lowercase().as_str() {
            "image/png" => "png",
            "image/jpeg" | "image/jpg" => "jpg",
            "image/gif" => "gif",
            "image/bmp" => "bmp",
            _ => return,
        };
        use base64::Engine;
        let clean: String = data.chars().filter(|c| !c.is_whitespace()).collect();
        let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(clean) else { return };
        let px = |k: &str| get(k).and_then(|v| v.trim().trim_end_matches("px").parse::<f32>().ok());
        let (mut w, mut h) = match (px("width"), px("height")) {
            (Some(w), Some(h)) => (w * 0.75, h * 0.75),
            _ => match image::load_from_memory(&bytes) {
                Ok(img) => {
                    let (iw, ih) = (img.width() as f32 * 0.75, img.height() as f32 * 0.75);
                    match (px("width"), px("height")) {
                        (Some(w), None) => (w * 0.75, w * 0.75 * ih / iw.max(1.0)),
                        (None, Some(h)) => (h * 0.75 * iw / ih.max(1.0), h * 0.75),
                        _ => (iw, ih),
                    }
                }
                Err(_) => return,
            },
        };
        // No wider than a page's text.
        if w > 450.0 {
            h *= 450.0 / w;
            w = 450.0;
        }
        let rid = format!("rIdHtmlImg{}", self.content.images.len() + 1);
        let alt = get("alt").unwrap_or("Picture");
        let d = crate::edit::image_drawing(&rid, w.max(1.0), h.max(1.0), 1, alt);
        self.content.images.push((rid, bytes, ext.to_string()));
        self.push_item(RunItem::Drawing(d));
    }

    fn open(&mut self, tag: &str, attrs: &[(String, String)], self_closing: bool) {
        match tag {
            "br" => {
                self.ensure_para();
                self.push_item(RunItem::Break { kind: None, clear: None });
                self.space = true;
                return;
            }
            "img" => return self.image(attrs),
            "hr" => {
                self.flush();
                return;
            }
            "table" => {
                self.flush();
                let outer = std::mem::take(self.container());
                self.tables.push(TableB { rows: Vec::new(), cell: None, outer_blocks: outer });
            }
            "tr" => {
                self.close_cell();
                if let Some(t) = self.tables.last_mut() {
                    t.rows.push(Vec::new());
                }
            }
            "td" | "th" => {
                self.close_cell();
                let span = attrs.iter().find(|(k, _)| k == "colspan").and_then(|(_, v)| v.trim().parse::<usize>().ok()).unwrap_or(1).clamp(1, 63);
                if let Some(t) = self.tables.last_mut() {
                    if t.rows.is_empty() {
                        t.rows.push(Vec::new());
                    }
                    t.cell = Some((Vec::new(), span));
                }
            }
            "ul" | "ol" => {
                self.flush();
                self.lists.push(tag == "ul");
            }
            _ => {}
        }
        if VOID.contains(&tag) || self_closing {
            return;
        }
        if BLOCKS.contains(&tag) {
            self.flush();
            self.ctx.push(tag.to_string());
        }
        if tag == "pre" {
            self.pre += 1;
        }
        let mut f = self.cur();
        f.apply(tag, attrs, &mut self.content.links);
        self.fmt.push((tag.to_string(), f));
    }

    fn close_cell(&mut self) {
        self.flush();
        if let Some(t) = self.tables.last_mut()
            && let Some((blocks, span)) = t.cell.take()
        {
            if t.rows.is_empty() {
                t.rows.push(Vec::new());
            }
            t.rows.last_mut().unwrap().push(Cell { blocks, span });
        }
    }

    fn close(&mut self, tag: &str) {
        match tag {
            "td" | "th" => {
                self.pop_fmt(tag);
                self.close_cell();
                return;
            }
            "table" => {
                self.close_cell();
                if let Some(t) = self.tables.pop() {
                    let mut blocks = t.outer_blocks;
                    if let Some(tbl) = build_table(t.rows) {
                        blocks.push(tbl);
                    }
                    *self.container() = blocks;
                }
                self.pop_fmt(tag);
                return;
            }
            "ul" | "ol" => {
                self.flush();
                self.lists.pop();
            }
            _ => {}
        }
        if BLOCKS.contains(&tag) {
            self.flush();
            if let Some(k) = self.ctx.iter().rposition(|t| t == tag) {
                self.ctx.truncate(k);
            }
        }
        if tag == "pre" {
            self.pre = self.pre.saturating_sub(1);
        }
        self.pop_fmt(tag);
    }

    fn pop_fmt(&mut self, tag: &str) {
        if let Some(k) = self.fmt.iter().rposition(|(t, _)| t == tag) {
            self.fmt.truncate(k);
        }
    }
}

/// A table with plain single borders, its columns sharing a page's text width.
fn build_table(rows: Vec<Vec<Cell>>) -> Option<Block> {
    let rows: Vec<Vec<Cell>> = rows.into_iter().filter(|r| !r.is_empty()).collect();
    let cols = rows.iter().map(|r| r.iter().map(|c| c.span).sum::<usize>()).max()?;
    if cols == 0 {
        return None;
    }
    let total = 9000i32;
    let cw = total / cols as i32;
    let mut tbl = Element::new("w:tbl");
    let mut pr = Element::new("w:tblPr").with_child(Element::new("w:tblW").with_attr("w:w", total.to_string()).with_attr("w:type", "dxa"));
    let mut borders = Element::new("w:tblBorders");
    for side in ["w:top", "w:left", "w:bottom", "w:right", "w:insideH", "w:insideV"] {
        borders = borders.with_child(Element::new(side).with_attr("w:val", "single").with_attr("w:sz", "4").with_attr("w:space", "0").with_attr("w:color", "auto"));
    }
    pr = pr.with_child(borders);
    tbl = tbl.with_child(pr);
    let mut grid = Element::new("w:tblGrid");
    for _ in 0..cols {
        grid = grid.with_child(Element::new("w:gridCol").with_attr("w:w", cw.to_string()));
    }
    tbl = tbl.with_child(grid);
    for row in rows {
        let mut tr = Element::new("w:tr");
        let used: usize = row.iter().map(|c| c.span).sum();
        let mut cells = row;
        // Short rows get empty cells, as browsers draw them.
        for _ in used..cols {
            cells.push(Cell { blocks: Vec::new(), span: 1 });
        }
        for c in cells {
            let mut tcpr = Element::new("w:tcPr").with_child(Element::new("w:tcW").with_attr("w:w", (cw * c.span as i32).to_string()).with_attr("w:type", "dxa"));
            if c.span > 1 {
                tcpr = tcpr.with_child(Element::new("w:gridSpan").with_attr("w:val", c.span.to_string()));
            }
            let mut tc = Element::new("w:tc").with_child(tcpr);
            let mut blocks = c.blocks;
            // A cell must end with a paragraph.
            if !matches!(blocks.last(), Some(Block::Paragraph(_))) {
                blocks.push(Block::Paragraph(Paragraph::new()));
            }
            for b in &blocks {
                tc.children.push(Node::Element(crate::model::block_to_xml(b)));
            }
            tr = tr.with_child(tc);
        }
        tbl = tbl.with_child(tr);
    }
    Some(crate::model::parse_block(&tbl))
}

/// Convert clipboard HTML. Windows' clipboard format (a `Version:` header and
/// `<!--StartFragment-->` markers) is understood too.
pub fn convert(html: &str) -> HtmlContent {
    let mut html = html;
    if let (Some(a), Some(b)) = (html.find("<!--StartFragment-->"), html.find("<!--EndFragment-->"))
        && a < b
    {
        html = &html[a + "<!--StartFragment-->".len()..b];
    } else if let Some(k) = html.find('<') {
        html = &html[k..];
    }
    let mut b = Builder { out: Vec::new(), para: None, ctx: Vec::new(), lists: Vec::new(), fmt: Vec::new(), tables: Vec::new(), pre: 0, space: true, content: HtmlContent::default() };
    for t in tokenize(html) {
        match t {
            Tok::Open(name, attrs, sc) => b.open(&name, &attrs, sc),
            Tok::Close(name) => b.close(&name),
            Tok::Text(s) => b.text(&s),
        }
    }
    // Unclosed tables (cut-off fragments).
    while !b.tables.is_empty() {
        b.close("table");
    }
    b.flush();
    // Empty paragraphs at the ends are only layout of the source page.
    let empty = |bl: &Block| matches!(bl, Block::Paragraph(p) if p.char_len() == 0 && p.ppr.as_ref().is_none_or(|x| x.child("w:numPr").is_none()));
    while b.out.first().is_some_and(empty) {
        b.out.remove(0);
    }
    while b.out.last().is_some_and(empty) {
        b.out.pop();
    }
    let _ = PPR_ORDER;
    b.content.blocks = b.out;
    b.content
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xml(c: &HtmlContent) -> String {
        c.blocks.iter().map(|b| crate::model::block_to_xml(b).to_xml()).collect::<Vec<_>>().join("\n")
    }

    fn texts(c: &HtmlContent) -> Vec<String> {
        c.blocks.iter().map(|b| if let Block::Paragraph(p) = b { p.plain_text() } else { "<table>".into() }).collect()
    }

    #[test]
    fn paragraphs_headings_and_inline_formatting() {
        let c = convert("<html><head><style>p{color:red}</style></head><body><h1>Title</h1><p>Plain <b>bold</b> <i>it</i> <span style=\"color:#c00000;font-size:16pt\">red</span> x&lt;y&nbsp;&amp;</p><p>  a\n   b  </p></body></html>");
        assert_eq!(texts(&c), vec!["Title", "Plain bold it red x<y &", "a b"]);
        let x = xml(&c);
        assert!(x.contains("Heading1"), "{x}");
        assert!(x.contains("<w:b/>") && x.contains("<w:i/>"), "{x}");
        assert!(x.contains("C00000") && x.contains("w:sz w:val=\"32\""), "{x}");
        assert!(!x.contains("color{"), "style sheet text left out");
    }

    #[test]
    fn lists_links_and_breaks() {
        let c = convert("<ul><li>one</li><li>two<ol><li>inner</li></ol></li></ul><p>see <a href=\"https://example.invalid/x\">site</a> or <a href=\"javascript:alert(1)\">this</a><br>next</p>");
        let x = xml(&c);
        assert_eq!(x.matches(BULLET_LIST).count(), 2, "{x}");
        assert_eq!(x.matches(NUMBER_LIST).count(), 1);
        assert!(x.contains("w:ilvl w:val=\"1\""), "nested level: {x}");
        assert_eq!(c.links, vec![("rIdHtmlLink1".to_string(), "https://example.invalid/x".to_string())]);
        assert_eq!(x.matches("w:hyperlink").count(), 2, "one link (open + close tag): {x}");
        assert!(x.contains("<w:br/>"));
    }

    #[test]
    fn tables_and_pictures() {
        // A 1x1 PNG.
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
        let html = format!("<table><tr><th>A</th><th>B</th></tr><tr><td colspan=2>wide <img src=\"data:image/png;base64,{png}\" width=20 height=10></td></tr></table><p><img src=\"https://example.invalid/tracker.png\">after</p>");
        let c = convert(&html);
        assert!(matches!(c.blocks.first(), Some(Block::Table(_))), "{:?}", texts(&c));
        let x = xml(&c);
        assert!(x.contains("w:gridSpan w:val=\"2\""), "{x}");
        assert_eq!(c.images.len(), 1, "only the embedded picture");
        assert_eq!(c.images[0].2, "png");
        assert!(x.contains("rIdHtmlImg1"));
        assert_eq!(texts(&c).last().unwrap(), "after");
    }

    #[test]
    fn windows_fragment_and_word_markup() {
        let c = convert("Version:0.9\r\nStartHTML:0001\r\n<html><body><!--StartFragment--><p class=MsoNormal><o:p>Hello</o:p> <![if !supportLists]>world<![endif]></p><!--EndFragment--></body></html>");
        assert_eq!(texts(&c), vec!["Hello world"]);
    }
}
