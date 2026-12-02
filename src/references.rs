//! References features: footnotes and endnotes, bookmarks, hyperlinks, captions,
//! cross-references, tables of contents / figures / authorities, the index, and the
//! field-update engine behind them (SEQ, REF, PAGEREF, NOTEREF results).
//!
//! Generated tables are ordinary Word fields with cached results, built the way Word
//! builds them (`TOC \o "1-3" \h \z \u` in a "Table of Contents" gallery block, entries
//! hyperlinked to `_Toc` bookmarks with `PAGEREF` page numbers, `INDEX` in its own
//! two-column section…), so Word and LibreOffice can update them too.

use crate::document::Document;
use crate::edit::{self, Pos};
use crate::fonts::FontDb;
use crate::layout::Story;
use crate::model::{self, Block, Inline, Paragraph, Run, RunItem};
use crate::opc;
use crate::props::{PPR_ORDER, SECTPR_ORDER, SETTINGS_ORDER};
use crate::xml::{self, Element, Node};
use std::collections::HashMap;

const W_NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;

fn parse(x: &str) -> Element {
    let mut e = xml::parse_str(x).unwrap_or_else(|e| panic!("built-in XML: {e:?}\n{x}")).root;
    e.remove_attr("xmlns:w");
    e.remove_attr("xmlns:r");
    e
}

fn esc(s: &str) -> String {
    let mut o = String::new();
    xml::escape_text(s, &mut o);
    o.replace('"', "&quot;")
}

// ---------------------------------------------------------------------------
// Built-in styles

/// Word's definitions of the built-in styles these features use.
fn builtin_style(id: &str) -> Option<String> {
    let para = |id: &str, name: &str, extra: &str, ppr: &str, rpr: &str| {
        format!(r#"<w:style w:type="paragraph" w:styleId="{id}"><w:name w:val="{name}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/>{extra}<w:pPr>{ppr}</w:pPr><w:rPr>{rpr}</w:rPr></w:style>"#)
    };
    let chr = |id: &str, name: &str, rpr: &str| {
        format!(r#"<w:style w:type="character" w:styleId="{id}"><w:name w:val="{name}"/><w:uiPriority w:val="99"/><w:semiHidden/><w:unhideWhenUsed/><w:rPr>{rpr}</w:rPr></w:style>"#)
    };
    let hidden = r#"<w:uiPriority w:val="99"/><w:semiHidden/><w:unhideWhenUsed/>"#;
    let toc = r#"<w:autoRedefine/><w:uiPriority w:val="39"/><w:unhideWhenUsed/>"#;
    let tight = r#"<w:spacing w:after="0" w:line="240" w:lineRule="auto"/>"#;
    Some(match id {
        "FootnoteText" => para(id, "footnote text", hidden, tight, r#"<w:sz w:val="20"/><w:szCs w:val="20"/>"#),
        "EndnoteText" => para(id, "endnote text", hidden, tight, r#"<w:sz w:val="20"/><w:szCs w:val="20"/>"#),
        "FootnoteReference" => chr(id, "footnote reference", r#"<w:vertAlign w:val="superscript"/>"#),
        "EndnoteReference" => chr(id, "endnote reference", r#"<w:vertAlign w:val="superscript"/>"#),
        "CommentReference" => chr(id, "annotation reference", r#"<w:sz w:val="16"/><w:szCs w:val="16"/>"#),
        "CommentText" => para(id, "annotation text", hidden, r#"<w:spacing w:line="240" w:lineRule="auto"/>"#, r#"<w:sz w:val="20"/><w:szCs w:val="20"/>"#),
        "Hyperlink" => chr(id, "Hyperlink", r#"<w:color w:val="467886" w:themeColor="hyperlink"/><w:u w:val="single"/>"#).replace("<w:semiHidden/>", ""),
        "Caption" => para(
            id,
            "caption",
            r#"<w:uiPriority w:val="35"/><w:unhideWhenUsed/><w:qFormat/>"#,
            r#"<w:spacing w:after="200" w:line="240" w:lineRule="auto"/>"#,
            r#"<w:i/><w:iCs/><w:color w:val="0E2841" w:themeColor="text2"/><w:sz w:val="18"/><w:szCs w:val="18"/>"#,
        ),
        "TOCHeading" => r#"<w:style w:type="paragraph" w:styleId="TOCHeading"><w:name w:val="TOC Heading"/><w:basedOn w:val="Heading1"/><w:next w:val="Normal"/><w:uiPriority w:val="39"/><w:unhideWhenUsed/><w:qFormat/><w:pPr><w:spacing w:before="240" w:after="0" w:line="259" w:lineRule="auto"/><w:outlineLvl w:val="9"/></w:pPr></w:style>"#.to_string(),
        "TOC1" => para(id, "toc 1", toc, r#"<w:spacing w:after="100"/>"#, ""),
        "TOC2" => para(id, "toc 2", toc, r#"<w:spacing w:after="100"/><w:ind w:left="220"/>"#, ""),
        "TOC3" => para(id, "toc 3", toc, r#"<w:spacing w:after="100"/><w:ind w:left="440"/>"#, ""),
        "TOC4" | "TOC5" | "TOC6" | "TOC7" | "TOC8" | "TOC9" => {
            let n: u32 = id[3..].parse().unwrap_or(4);
            para(id, &format!("toc {n}"), toc, &format!(r#"<w:spacing w:after="100"/><w:ind w:left="{}"/>"#, (n - 1) * 220), "")
        }
        "TableofFigures" => para(id, "table of figures", hidden, r#"<w:spacing w:after="0"/>"#, ""),
        "Index1" | "Index2" | "Index3" => {
            let n: u32 = id[5..].parse().unwrap_or(1);
            para(id, &format!("index {n}"), r#"<w:autoRedefine/><w:uiPriority w:val="99"/><w:semiHidden/><w:unhideWhenUsed/>"#, &format!(r#"<w:spacing w:after="0" w:line="240" w:lineRule="auto"/><w:ind w:left="{}" w:hanging="220"/>"#, n * 220), "")
        }
        "IndexHeading" => para(id, "index heading", hidden, "", r#"<w:rFonts w:asciiTheme="majorHAnsi" w:eastAsiaTheme="majorEastAsia" w:hAnsiTheme="majorHAnsi" w:cstheme="majorBidi"/><w:b/><w:bCs/>"#)
            .replace(r#"<w:next w:val="Normal"/>"#, r#"<w:next w:val="Index1"/>"#),
        "TableofAuthorities" => para(id, "table of authorities", hidden, r#"<w:spacing w:after="0"/><w:ind w:left="220" w:hanging="220"/>"#, ""),
        "TOAHeading" => para(id, "toa heading", hidden, r#"<w:spacing w:before="120"/>"#, r#"<w:rFonts w:asciiTheme="majorHAnsi" w:eastAsiaTheme="majorEastAsia" w:hAnsiTheme="majorHAnsi" w:cstheme="majorBidi"/><w:b/><w:bCs/><w:sz w:val="24"/><w:szCs w:val="24"/>"#),
        "Bibliography" => para(id, "Bibliography", r#"<w:uiPriority w:val="37"/><w:unhideWhenUsed/>"#, "", ""),
        _ => return None,
    })
}

/// Add any of `ids` the document's styles don't define yet.
pub fn ensure_styles(doc: &mut Document, ids: &[&str]) {
    let missing: Vec<&str> = ids.iter().copied().filter(|id| !doc.styles.map.contains_key(*id)).collect();
    if missing.is_empty() {
        return;
    }
    let mut root = doc.aux_root(opc::REL_STYLES);
    for id in missing {
        if let Some(x) = builtin_style(id) {
            root.children.push(Node::Element(parse(&format!(r#"<x {W_NS}>{x}</x>"#)).elements().next().cloned().expect("style")));
        }
    }
    doc.set_aux_root(opc::REL_STYLES, &root);
}

fn styled_run(style: &str, item: RunItem) -> Run {
    Run { rpr: Some(Element::new("w:rPr").with_child(Element::new("w:rStyle").with_attr("w:val", style))), items: vec![item], attrs: Vec::new() }
}

// ---------------------------------------------------------------------------
// Footnotes and endnotes

impl Document {
    fn ensure_notes_part(&mut self, endnote: bool) {
        let notes = if endnote { &self.endnotes } else { &self.footnotes };
        if notes.part.is_some() {
            return;
        }
        let (kind, rel, ct) = if endnote {
            ("endnote", opc::REL_ENDNOTES, "application/vnd.openxmlformats-officedocument.wordprocessingml.endnotes+xml")
        } else {
            ("footnote", opc::REL_FOOTNOTES, "application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml")
        };
        let sep = |t: &str, id: i32, inner: &str| format!(r#"<w:{kind} w:type="{t}" w:id="{id}"><w:p><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:r><w:{inner}/></w:r></w:p></w:{kind}>"#);
        let x = format!(r#"<w:{kind}s {W_NS}>{}{}</w:{kind}s>"#, sep("separator", -1, "separator"), sep("continuationSeparator", 0, "continuationSeparator"));
        let path = format!("word/{kind}s.xml");
        self.package.set(&path, x.clone().into_bytes());
        self.package.ensure_override_content_type(&path, ct);
        let main = self.main_part.clone();
        let rid = self.package.add_rel(&main, rel, &format!("{kind}s.xml"), false);
        self.rel_targets.insert((main, rid), (path.clone(), false));
        let parsed = crate::document::Document::notes_from(path, xml::parse_str(&x).expect("notes"));
        if endnote {
            self.endnotes = parsed;
        } else {
            self.footnotes = parsed;
        }
        // The settings point at the separators.
        let mut settings = self.aux_root(opc::REL_SETTINGS);
        let pr = Element::new(format!("w:{kind}Pr"))
            .with_child(Element::new(format!("w:{kind}")).with_attr("w:id", "-1"))
            .with_child(Element::new(format!("w:{kind}")).with_attr("w:id", "0"));
        if settings.child(&format!("w:{kind}Pr")).is_none() {
            settings.set_child(pr, SETTINGS_ORDER);
            self.set_aux_root(opc::REL_SETTINGS, &settings);
        }
        let ids: &[&str] = if endnote { &["EndnoteText", "EndnoteReference"] } else { &["FootnoteText", "FootnoteReference"] };
        ensure_styles(self, ids);
    }

    /// Insert a footnote (or endnote) reference at `pos`; returns where to type its text.
    pub fn insert_note(&mut self, pos: &Pos, endnote: bool) -> Pos {
        self.ensure_notes_part(endnote);
        let kind = if endnote { "endnote" } else { "footnote" };
        let (text_style, ref_style) = if endnote { ("EndnoteText", "EndnoteReference") } else { ("FootnoteText", "FootnoteReference") };
        let notes = if endnote { &mut self.endnotes } else { &mut self.footnotes };
        let id = notes.notes.iter().filter_map(|n| n.id.parse::<i64>().ok()).max().unwrap_or(0).max(0) + 1;
        let id = id.to_string();
        let mut p = Paragraph::with_style(text_style);
        p.inlines.push(Inline::Run(styled_run(ref_style, RunItem::Other(Element::new(format!("w:{kind}Ref"))))));
        p.inlines.push(Inline::Run(Run { rpr: None, items: vec![RunItem::Text(" ".into())], attrs: Vec::new() }));
        let shell = Element::new(format!("w:{kind}")).with_attr("w:id", id.as_str());
        notes.notes.push(crate::document::Note { id: id.clone(), blocks: vec![Block::Paragraph(p)], shell, special: false });
        notes.dirty = true;
        let r = styled_run(ref_style, RunItem::Other(Element::new(format!("w:{kind}Reference")).with_attr("w:id", id.as_str())));
        edit::insert_item(self, pos, r.items[0].clone(), r.rpr.clone());
        let story = if endnote { Story::Endnote(id) } else { Story::Footnote(id) };
        Pos { story, path: vec![0], off: 1 }
    }
}

/// Footnote and endnote references in the body: (position, endnote?, id), in order.
pub fn note_refs(doc: &Document) -> Vec<(Pos, bool, String)> {
    let mut out = Vec::new();
    for path in edit::para_paths(&doc.body) {
        let Some(p) = edit::para_in(&doc.body, &path) else { continue };
        let mut acc = 0;
        p.visit_runs(&mut |_, r, del| {
            if del {
                return;
            }
            for it in &r.items {
                if let RunItem::Other(e) = it
                    && matches!(e.name.as_str(), "w:footnoteReference" | "w:endnoteReference") {
                        out.push((Pos::body(path.clone(), acc), e.name == "w:endnoteReference", e.attr("w:id").unwrap_or("").to_string()));
                    }
                acc += model::item_len(it);
            }
        });
    }
    out
}

// ---------------------------------------------------------------------------
// Bookmarks

/// Bookmarks in the body: (name, start position). Hidden ones (`_Toc…`, `_Ref…`) only with `hidden`.
pub fn bookmarks(doc: &Document, hidden: bool) -> Vec<(String, Pos)> {
    let mut out = Vec::new();
    for path in edit::para_paths(&doc.body) {
        let Some(p) = edit::para_in(&doc.body, &path) else { continue };
        fn rec(items: &[Inline], acc: &mut usize, del: bool, f: &mut dyn FnMut(&Element, usize)) {
            for i in items {
                match i {
                    Inline::Other(e) => f(e, *acc),
                    Inline::Run(r) => {
                        if !del {
                            *acc += r.items.iter().map(model::item_len).sum::<usize>();
                        }
                    }
                    Inline::Container { shell, children } => rec(children, acc, del || shell.name == "w:del", f),
                }
            }
        }
        rec(&p.inlines, &mut 0, false, &mut |e, off| {
            if e.name == "w:bookmarkStart" {
                let name = e.attr("w:name").unwrap_or("").to_string();
                if hidden || !name.starts_with('_') {
                    out.push((name, Pos::body(path.clone(), off)));
                }
            }
        });
    }
    out
}

fn strip_bookmark(blocks: &mut [Block], name: &str) {
    let mut ids: Vec<String> = Vec::new();
    fn collect(items: &[Inline], name: &str, ids: &mut Vec<String>) {
        for i in items {
            match i {
                Inline::Other(e) if e.name == "w:bookmarkStart" && e.attr("w:name") == Some(name) => ids.push(e.attr("w:id").unwrap_or("").to_string()),
                Inline::Container { children, .. } => collect(children, name, ids),
                _ => {}
            }
        }
    }
    fn walk(blocks: &mut [Block], f: &mut dyn FnMut(&mut Vec<Inline>)) {
        for b in blocks {
            match b {
                Block::Paragraph(p) => f(&mut p.inlines),
                Block::Table(t) => {
                    for r in t.rows_mut() {
                        for c in r.cells_mut() {
                            walk(&mut c.blocks, f);
                        }
                    }
                }
                Block::Sdt { content, .. } => walk(content, f),
                Block::Other(_) => {}
            }
        }
    }
    walk(blocks, &mut |items| collect(items, name, &mut ids));
    fn remove(items: &mut Vec<Inline>, ids: &[String]) {
        items.retain_mut(|i| match i {
            Inline::Other(e) => !(matches!(e.name.as_str(), "w:bookmarkStart" | "w:bookmarkEnd") && e.attr("w:id").is_some_and(|id| ids.iter().any(|x| x == id))),
            Inline::Container { children, .. } => {
                remove(children, ids);
                true
            }
            _ => true,
        });
    }
    walk(blocks, &mut |items| remove(items, &ids));
}

impl Document {
    /// Bookmark the range `a`..`b` (one paragraph or across paragraphs), replacing a bookmark of that name.
    pub fn add_bookmark(&mut self, name: &str, a: &Pos, b: &Pos) {
        let (a, b) = if a.cmp_doc(b) == std::cmp::Ordering::Greater { (b.clone(), a.clone()) } else { (a.clone(), b.clone()) };
        if let Some(blocks) = edit::blocks_mut(self, &a.story) {
            strip_bookmark(blocks, name);
        }
        let id = self.new_id().to_string();
        if let Some(p) = edit::para_mut(self, &b.story, &b.path) {
            p.insert_inline(b.off, Inline::Other(Element::new("w:bookmarkEnd").with_attr("w:id", id.as_str())));
        }
        if let Some(p) = edit::para_mut(self, &a.story, &a.path) {
            p.insert_inline(a.off, Inline::Other(Element::new("w:bookmarkStart").with_attr("w:id", id.as_str()).with_attr("w:name", name)));
        }
    }

    pub fn delete_bookmark(&mut self, name: &str) {
        strip_bookmark(&mut self.body, name);
    }

    /// A hidden bookmark (`_Toc…`/`_Ref…`) over `a`..`b`, reusing one that already starts at `a`.
    pub fn hidden_bookmark(&mut self, prefix: &str, a: &Pos, b: &Pos) -> String {
        if let Some((name, _)) = bookmarks(self, true).into_iter().find(|(n, p)| n.starts_with(prefix) && p == a) {
            return name;
        }
        let name = format!("{prefix}{:09}", 100_000_000 + self.new_id());
        self.add_bookmark(&name, a, b);
        name
    }
}

// ---------------------------------------------------------------------------
// Hyperlinks

#[derive(Clone, Debug, PartialEq)]
pub enum LinkTarget {
    Url(String),
    /// A bookmark in this document.
    Anchor(String),
}

/// The hyperlink containing `pos`: (target, text, start, end).
pub fn hyperlink_at(doc: &Document, pos: &Pos) -> Option<(LinkTarget, String, usize, usize)> {
    let p = edit::para(doc, pos)?;
    let mut acc = 0usize;
    let mut found = None;
    for i in &p.inlines {
        let len = match i {
            Inline::Run(r) => r.items.iter().map(model::item_len).sum(),
            Inline::Container { shell, children } => {
                let n = model::children_len(children);
                if shell.name == "w:hyperlink" && pos.off >= acc && pos.off <= acc + n && n > 0 {
                    let target = if let Some(a) = shell.attr("w:anchor") {
                        LinkTarget::Anchor(a.to_string())
                    } else {
                        let rid = shell.attr("r:id").unwrap_or("");
                        let part = if pos.story == Story::Body { doc.main_part.clone() } else { String::new() };
                        LinkTarget::Url(doc.hyperlink_target(&part, rid).unwrap_or_default())
                    };
                    let text: String = p.plain_text().chars().skip(acc).take(n).collect();
                    found = Some((target, text, acc, acc + n));
                }
                n
            }
            Inline::Other(_) => 0,
        };
        acc += len;
    }
    found
}

impl Document {
    /// Insert a link showing `text` over the selection `a`..`b` (replaced), in one paragraph.
    pub fn insert_hyperlink(&mut self, a: &Pos, b: &Pos, text: &str, target: &LinkTarget) -> Pos {
        let (a, b) = if a.cmp_doc(b) == std::cmp::Ordering::Greater { (b.clone(), a.clone()) } else { (a.clone(), b.clone()) };
        let a = edit::delete_range(self, &a, &b);
        ensure_styles(self, &["Hyperlink"]);
        let mut shell = Element::new("w:hyperlink").with_attr("w:history", "1");
        match target {
            LinkTarget::Anchor(name) => shell.set_attr("w:anchor", name.as_str()),
            LinkTarget::Url(url) => {
                let main = self.main_part.clone();
                let rid = self.package.add_rel(&main, opc::REL_HYPERLINK, url, true);
                self.rel_targets.insert((main, rid.clone()), (url.clone(), true));
                if self.shell.attr("xmlns:r").is_none() {
                    self.shell.set_attr("xmlns:r", "http://schemas.openxmlformats.org/officeDocument/2006/relationships");
                }
                shell.set_attr("r:id", rid);
            }
        }
        let text = if text.is_empty() {
            match target {
                LinkTarget::Url(u) | LinkTarget::Anchor(u) => u.clone(),
            }
        } else {
            text.to_string()
        };
        let run = styled_run("Hyperlink", RunItem::Text(text.clone()));
        if let Some(p) = edit::para_mut(self, &a.story, &a.path) {
            p.insert_inline(a.off, Inline::Container { shell, children: vec![Inline::Run(run)] });
        }
        Pos { off: a.off + text.chars().count(), ..a }
    }

    /// Remove the link at `pos`, keeping its text.
    pub fn remove_hyperlink(&mut self, pos: &Pos) -> bool {
        let Some((_, _, start, _)) = hyperlink_at(self, pos) else { return false };
        let Some(p) = edit::para_mut(self, &pos.story, &pos.path) else { return false };
        let mut acc = 0;
        let mut out = Vec::new();
        let mut done = false;
        for i in std::mem::take(&mut p.inlines) {
            match i {
                Inline::Container { shell, children } if shell.name == "w:hyperlink" && acc == start && !done => {
                    acc += model::children_len(&children);
                    done = true;
                    for mut c in children {
                        if let Inline::Run(r) = &mut c
                            && let Some(rpr) = r.rpr.as_mut() {
                                if rpr.child("w:rStyle").and_then(|s| s.attr("w:val")) == Some("Hyperlink") {
                                    rpr.remove_child("w:rStyle");
                                }
                                if rpr.children.is_empty() {
                                    r.rpr = None;
                                }
                            }
                        out.push(c);
                    }
                }
                other => {
                    acc += match &other {
                        Inline::Run(r) => r.items.iter().map(model::item_len).sum(),
                        Inline::Container { children, .. } => model::children_len(children),
                        Inline::Other(_) => 0,
                    };
                    out.push(other);
                }
            }
        }
        p.inlines = out;
        p.cleanup();
        done
    }
}

// ---------------------------------------------------------------------------
// Fields

/// Runs of a complex field with a cached result, as XML.
pub fn field_xml(instr: &str, result: &str, rpr: &str) -> String {
    let rpr = if rpr.is_empty() { String::new() } else { format!("<w:rPr>{rpr}</w:rPr>") };
    format!(
        r#"<w:r>{rpr}<w:fldChar w:fldCharType="begin"/></w:r><w:r>{rpr}<w:instrText xml:space="preserve"> {} </w:instrText></w:r><w:r>{rpr}<w:fldChar w:fldCharType="separate"/></w:r><w:r>{rpr}<w:t xml:space="preserve">{}</w:t></w:r><w:r>{rpr}<w:fldChar w:fldCharType="end"/></w:r>"#,
        esc(instr),
        esc(result)
    )
}

/// The instructions of the complex and simple fields that start in a paragraph.
pub fn para_fields(p: &Paragraph) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack: Vec<String> = Vec::new();
    fn rec(items: &[Inline], stack: &mut Vec<String>, out: &mut Vec<String>) {
        for i in items {
            match i {
                Inline::Run(r) => {
                    for it in &r.items {
                        match it {
                            RunItem::FldChar { kind, .. } => match kind.as_str() {
                                "begin" => stack.push(String::new()),
                                "separate" => {
                                    if let Some(s) = stack.last_mut() {
                                        out.push(std::mem::take(s));
                                        s.push('\u{1}');
                                    }
                                }
                                "end" => {
                                    if let Some(s) = stack.pop()
                                        && !s.starts_with('\u{1}') {
                                            out.push(s);
                                        }
                                }
                                _ => {}
                            },
                            RunItem::InstrText(t) => {
                                if let Some(s) = stack.last_mut()
                                    && !s.starts_with('\u{1}') {
                                        s.push_str(t);
                                    }
                            }
                            _ => {}
                        }
                    }
                }
                Inline::Container { shell, children } => {
                    if shell.name == "w:fldSimple" {
                        out.push(shell.attr("w:instr").unwrap_or("").to_string());
                    }
                    rec(children, stack, out);
                }
                Inline::Other(_) => {}
            }
        }
    }
    rec(&p.inlines, &mut stack, &mut out);
    out.into_iter().map(|s| s.trim().to_string()).collect()
}

/// The first quoted or plain argument after the field keyword: `XE "a:b"` → `a:b`.
pub fn field_arg(instr: &str) -> String {
    let rest = instr.trim().split_once(char::is_whitespace).map(|x| x.1).unwrap_or("").trim();
    if let Some(r) = rest.strip_prefix('"') {
        r.split('"').next().unwrap_or("").to_string()
    } else {
        rest.split_whitespace().next().unwrap_or("").to_string()
    }
}

/// The quoted value of a field switch: `\c "Figure"` → `Figure`.
pub fn field_switch(instr: &str, sw: &str) -> Option<String> {
    let i = instr.find(sw)?;
    let rest = instr[i + sw.len()..].trim_start();
    if let Some(r) = rest.strip_prefix('"') {
        Some(r.split('"').next().unwrap_or("").to_string())
    } else {
        Some(rest.split_whitespace().next().unwrap_or("").to_string()).filter(|s| !s.starts_with('\\'))
    }
}

/// Rewrite the cached results of the fields in one paragraph: `f(instr)` returns the new
/// result (or `None` to leave it). Returns true if anything changed.
pub fn set_field_results(p: &mut Paragraph, f: &dyn Fn(&str) -> Option<String>) -> bool {
    let mut e = model::paragraph_to_xml(p);
    struct F {
        instr: String,
        result: bool,
        new: Option<String>,
        written: bool,
    }
    let mut stack: Vec<F> = Vec::new();
    let mut changed = false;
    fn walk(e: &mut Element, stack: &mut Vec<F>, changed: &mut bool, f: &dyn Fn(&str) -> Option<String>) {
        let mut i = 0;
        while i < e.children.len() {
            let Node::Element(c) = &mut e.children[i] else {
                i += 1;
                continue;
            };
            match c.name.as_str() {
                "w:fldChar" => match c.attr("w:fldCharType") {
                    Some("begin") => stack.push(F { instr: String::new(), result: false, new: None, written: false }),
                    Some("separate") => {
                        if let Some(top) = stack.last_mut() {
                            top.result = true;
                            top.new = f(top.instr.trim());
                        }
                    }
                    Some("end") => {
                        stack.pop();
                    }
                    _ => {}
                },
                "w:instrText" => {
                    if let Some(top) = stack.last_mut()
                        && !top.result {
                            top.instr.push_str(&c.text());
                        }
                }
                "w:t" if stack.last().is_some_and(|t| t.result && t.new.is_some()) => {
                    let top = stack.last_mut().unwrap();
                    let new = top.new.clone().unwrap();
                    if !top.written {
                        if c.text() != new {
                            *changed = true;
                        }
                        c.children = vec![Node::Text(new)];
                        c.set_attr("xml:space", "preserve");
                        top.written = true;
                    } else {
                        *changed = true;
                        e.children.remove(i);
                        continue;
                    }
                }
                _ => walk(c, stack, changed, f),
            }
            i += 1;
        }
    }
    walk(&mut e, &mut stack, &mut changed, f);
    if changed
        && let Block::Paragraph(np) = model::parse_block(&e) {
            *p = np;
        }
    changed
}

/// Page number (as shown) of each body paragraph's first line.
fn page_numbers(doc: &Document, fonts: &FontDb) -> HashMap<Vec<usize>, String> {
    let layout = crate::layout::layout_document(doc, fonts, &Default::default());
    let sections = doc.sections();
    let mut out = HashMap::new();
    for page in &layout.pages {
        let fmt = &sections[page.section.min(sections.len() - 1)].1.pg_num_fmt;
        let n = crate::props::format_number(page.number, fmt);
        for l in page.lines.iter().filter(|l| l.story == Story::Body) {
            out.entry(l.path.clone()).or_insert_with(|| n.clone());
        }
    }
    out
}

/// The text of a bookmarked range (within its start paragraph).
fn bookmark_text(doc: &Document, name: &str) -> Option<String> {
    let start = bookmarks(doc, true).into_iter().find(|(n, _)| n == name)?.1;
    let p = edit::para(doc, &start)?;
    // The end mark's offset in the same paragraph, else the paragraph end.
    let id = {
        let mut id = None;
        fn find<'a>(items: &'a [Inline], name: &str, id: &mut Option<&'a str>) {
            for i in items {
                match i {
                    Inline::Other(e) if e.name == "w:bookmarkStart" && e.attr("w:name") == Some(name) => *id = e.attr("w:id"),
                    Inline::Container { children, .. } => find(children, name, id),
                    _ => {}
                }
            }
        }
        find(&p.inlines, name, &mut id);
        id.map(str::to_string)
    };
    let mut acc = 0;
    let mut end = None;
    fn rec(items: &[Inline], acc: &mut usize, id: &Option<String>, end: &mut Option<usize>) {
        for i in items {
            match i {
                Inline::Other(e) if e.name == "w:bookmarkEnd" && e.attr("w:id") == id.as_deref() => *end = Some(*acc),
                Inline::Run(r) => *acc += r.items.iter().map(model::item_len).sum::<usize>(),
                Inline::Container { shell, children } if shell.name != "w:del" => rec(children, acc, id, end),
                _ => {}
            }
        }
    }
    rec(&p.inlines, &mut acc, &id, &mut end);
    let text: Vec<char> = p.plain_text().chars().collect();
    let e = end.unwrap_or(text.len()).min(text.len());
    Some(text[start.off.min(e)..e].iter().filter(|c| **c != '\u{FFFC}').collect::<String>().trim().to_string())
}

impl Document {
    /// Update the cached results of SEQ, REF, PAGEREF and NOTEREF fields in the body
    /// (page numbers come from a fresh layout).
    pub fn update_fields(&mut self, fonts: &FontDb) {
        // SEQ numbering in document order.
        let paths = edit::para_paths(&self.body);
        let mut counters: HashMap<String, u32> = HashMap::new();
        for path in &paths {
            if let Some(p) = edit::para_mut(self, &Story::Body, path) {
                let fields = para_fields(p);
                let mut seq_vals: Vec<(String, u32)> = Vec::new();
                for f in fields.iter().filter(|f| f.starts_with("SEQ ")) {
                    let id = field_arg(f);
                    let n = if let Some(r) = field_switch(f, "\\r") {
                        r.parse().unwrap_or(1)
                    } else if f.contains("\\c") {
                        *counters.get(&id).unwrap_or(&1)
                    } else {
                        counters.get(&id).copied().unwrap_or(0) + 1
                    };
                    counters.insert(id.clone(), n);
                    seq_vals.push((f.clone(), n));
                }
                if !seq_vals.is_empty() {
                    let vals = std::cell::RefCell::new(seq_vals.into_iter());
                    set_field_results(p, &|instr| if instr.starts_with("SEQ ") { vals.borrow_mut().next().map(|(_, n)| n.to_string()) } else { None });
                }
            }
        }
        // Note numbers by bookmark: NOTEREF shows the referenced note's number.
        let refs = note_refs(self);
        let marks = bookmarks(self, true);
        let note_no = |name: &str| -> Option<String> {
            let at = &marks.iter().find(|(n, _)| n == name)?.1;
            let (fn_i, en_i) = (refs.iter().filter(|r| !r.1).position(|r| r.0 == *at), refs.iter().filter(|r| r.1).position(|r| r.0 == *at));
            match (fn_i, en_i) {
                (Some(i), _) => Some(crate::props::format_number(i as i32 + 1, &self.settings.footnote_fmt)),
                (_, Some(i)) => Some(crate::props::format_number(i as i32 + 1, &self.settings.endnote_fmt)),
                _ => None,
            }
        };
        let texts: HashMap<String, String> = marks.iter().filter_map(|(n, _)| bookmark_text(self, n).map(|t| (n.clone(), t))).collect();
        let notes: HashMap<String, String> = marks.iter().filter_map(|(n, _)| note_no(n).map(|t| (n.clone(), t))).collect();
        // Two passes: results can move text to other pages.
        for _ in 0..2 {
            let pages = page_numbers(self, fonts);
            let mark_page: HashMap<String, String> = bookmarks(self, true).into_iter().filter_map(|(n, p)| pages.get(&p.path).map(|pg| (n, pg.clone()))).collect();
            let mark_path: HashMap<String, Vec<usize>> = bookmarks(self, true).into_iter().map(|(n, p)| (n, p.path)).collect();
            let mut changed = false;
            for path in &paths {
                let here = path.clone();
                if let Some(p) = edit::para_mut(self, &Story::Body, path) {
                    changed |= set_field_results(p, &|instr| {
                        let kw = instr.split_whitespace().next().unwrap_or("");
                        let name = field_arg(instr);
                        match kw {
                            "PAGEREF" => mark_page.get(&name).cloned(),
                            "NOTEREF" => notes.get(&name).cloned(),
                            "REF" if instr.contains("\\p") => {
                                let target = mark_path.get(&name)?;
                                Some(if *target < here { "above" } else { "below" }.to_string())
                            }
                            "REF" => notes.get(&name).filter(|_| instr.contains("\\f")).cloned().or_else(|| texts.get(&name).cloned()),
                            _ => None,
                        }
                    });
                }
            }
            if !changed {
                break;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Generated tables (TOC, table of figures, index, table of authorities)

/// The top-level body range `first..=last` of the field whose instruction starts with
/// `kw` (`TOC`, `INDEX`…) and whose instruction satisfies `matches`; a TOC inside a
/// gallery block is returned as that single block.
fn find_field_blocks(doc: &Document, kw: &str, matches: &dyn Fn(&str) -> bool) -> Option<(usize, usize)> {
    for (i, b) in doc.body.iter().enumerate() {
        match b {
            Block::Sdt { content, .. } => {
                let hit = content.iter().any(|c| matches!(c, Block::Paragraph(p) if para_fields(p).iter().any(|f| f.starts_with(kw) && matches(f))));
                if hit {
                    return Some((i, i));
                }
            }
            Block::Paragraph(p)
                if para_fields(p).iter().any(|f| f.split_whitespace().next() == Some(kw) && matches(f)) => {
                    // Find the paragraph with the field's end: count begin/end from here.
                    let mut depth = 0i32;
                    for (j, b2) in doc.body.iter().enumerate().skip(i) {
                        if let Block::Paragraph(p2) = b2 {
                            p2.visit_runs(&mut |_, r, _| {
                                for it in &r.items {
                                    if let RunItem::FldChar { kind, .. } = it {
                                        match kind.as_str() {
                                            "begin" => depth += 1,
                                            "end" => depth -= 1,
                                            _ => {}
                                        }
                                    }
                                }
                            });
                            if depth <= 0 {
                                return Some((i, j));
                            }
                        }
                    }
                    return Some((i, i));
                }
            _ => {}
        }
    }
    None
}

/// Entries for a contents-style table: (level 1-based, text, bookmark).
struct Entry {
    level: usize,
    text: String,
    mark: String,
}

/// Paragraphs of a TOC-like field: one entry per paragraph, field begin in the first and
/// end in the last. `tab` = right tab position in twips (None = no page numbers).
fn toc_paragraphs(instr: &str, entries: &[Entry], style: &dyn Fn(usize) -> String, tab: Option<(u32, &str)>, empty_text: &str) -> String {
    let mut out = String::new();
    let begin = format!(
        r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> {} </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
        esc(instr)
    );
    let end = r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#;
    let tabs = tab.map(|(pos, leader)| format!(r#"<w:tabs><w:tab w:val="right" w:leader="{leader}" w:pos="{pos}"/></w:tabs>"#)).unwrap_or_default();
    if entries.is_empty() {
        out.push_str(&format!(r#"<w:p><w:pPr><w:pStyle w:val="{}"/></w:pPr>{begin}<w:r><w:rPr><w:b/><w:bCs/><w:noProof/></w:rPr><w:t>{}</w:t></w:r>{end}</w:p>"#, style(1), esc(empty_text)));
        return out;
    }
    for (k, e) in entries.iter().enumerate() {
        let pg = if tab.is_some() {
            format!(r#"<w:r><w:rPr><w:noProof/><w:webHidden/></w:rPr><w:tab/></w:r>{}"#, field_xml(&format!("PAGEREF {} \\h", e.mark), "", "<w:noProof/><w:webHidden/>"))
        } else {
            String::new()
        };
        out.push_str(&format!(
            r#"<w:p><w:pPr><w:pStyle w:val="{}"/>{tabs}<w:rPr><w:noProof/></w:rPr></w:pPr>{}<w:hyperlink w:anchor="{}" w:history="1"><w:r><w:rPr><w:noProof/></w:rPr><w:t xml:space="preserve">{}</w:t></w:r>{pg}</w:hyperlink>{}</w:p>"#,
            style(e.level),
            if k == 0 { begin.as_str() } else { "" },
            esc(&e.mark),
            esc(&e.text),
            if k + 1 == entries.len() { end } else { "" },
        ));
    }
    out
}

/// Options of a table of contents.
#[derive(Clone, Debug, PartialEq)]
pub struct TocOptions {
    pub levels: usize,
    /// Heading paragraph ("Contents"); empty = none.
    pub title: String,
    pub page_numbers: bool,
    pub right_align: bool,
    /// dot, hyphen, underscore or none.
    pub leader: String,
}

impl Default for TocOptions {
    fn default() -> Self {
        TocOptions { levels: 3, title: "Contents".into(), page_numbers: true, right_align: true, leader: "dot".into() }
    }
}

impl Document {
    fn text_width_twips(&self, block: usize) -> u32 {
        let sections = self.sections();
        let s = &sections.iter().find(|(end, _)| *end >= block).unwrap_or(sections.last().unwrap()).1;
        ((s.page_w - s.margin_left - s.margin_right - s.gutter) * 20.0).round().max(720.0) as u32
    }

    /// Headings to list: (body path, level 1-based) of body paragraphs with an outline level.
    fn headings(&self, levels: usize) -> Vec<(Vec<usize>, usize)> {
        let res = self.resolver();
        let skip: Vec<usize> = self.body.iter().enumerate().filter(|(_, b)| is_gallery(b, "Table of Contents") || crate::design::is_cover_page(b)).map(|(i, _)| i).collect();
        edit::para_paths(&self.body)
            .into_iter()
            .filter(|p| p.len() == 1 || matches!(self.body.get(p[0]), Some(Block::Sdt { .. })))
            .filter(|p| !skip.contains(&p[0]))
            .filter_map(|path| {
                let p = edit::para_in(&self.body, &path)?;
                let lvl = res.para(p.ppr.as_ref(), None).outline_lvl? as usize;
                (lvl < levels && !p.plain_text().trim().is_empty()).then_some((path, lvl + 1))
            })
            .collect()
    }

    fn build_toc(&mut self, opts: &TocOptions, block: usize) -> Vec<Block> {
        let levels = opts.levels.clamp(1, 9);
        let mut entries = Vec::new();
        for (path, level) in self.headings(levels) {
            let len = edit::para_len(self, &Story::Body, &path);
            let text = edit::para_in(&self.body, &path).map(|p| p.plain_text().replace('\u{FFFC}', "")).unwrap_or_default();
            let mark = self.hidden_bookmark("_Toc", &Pos::body(path.clone(), 0), &Pos::body(path, len));
            entries.push(Entry { level, text: text.trim().to_string(), mark });
        }
        let mut styles: Vec<String> = (1..=levels).map(|l| format!("TOC{l}")).collect();
        styles.push("TOCHeading".into());
        let refs: Vec<&str> = styles.iter().map(String::as_str).collect();
        ensure_styles(self, &refs);
        let mut instr = format!("TOC \\o \"1-{levels}\" \\h \\z \\u");
        if !opts.page_numbers {
            instr.push_str(" \\n");
        }
        let tab = opts.page_numbers.then(|| (if opts.right_align { self.text_width_twips(block) } else { 3000 }, if opts.leader.is_empty() { "none" } else { opts.leader.as_str() }));
        let title = if opts.title.is_empty() { String::new() } else { format!(r#"<w:p><w:pPr><w:pStyle w:val="TOCHeading"/></w:pPr><w:r><w:t>{}</w:t></w:r></w:p>"#, esc(&opts.title)) };
        let body = toc_paragraphs(&instr, &entries, &|l| format!("TOC{l}"), tab, "No table of contents entries found.");
        let x = format!(
            r#"<w:sdt {W_NS}><w:sdtPr><w:id w:val="{}"/><w:docPartObj><w:docPartGallery w:val="Table of Contents"/><w:docPartUnique/></w:docPartObj></w:sdtPr><w:sdtContent>{title}{body}</w:sdtContent></w:sdt>"#,
            900_000_000 + self.new_id()
        );
        vec![model::parse_block(&parse(&x))]
    }

    /// Insert a table of contents before body block `block` (replacing an existing one).
    pub fn insert_toc(&mut self, block: usize, opts: &TocOptions, fonts: &FontDb) {
        let at = match find_field_blocks(self, "TOC", &|f| !f.contains("\\c ") && !f.contains("\\a ")) {
            Some((a, b)) => {
                self.body.drain(a..=b);
                a
            }
            None => block.min(self.body.len()),
        };
        let blocks = self.build_toc(opts, at);
        for (k, b) in blocks.into_iter().enumerate() {
            self.body.insert(at + k, b);
        }
        self.update_fields(fonts);
    }

    /// The options of the document's table of contents, if it has one.
    pub fn toc_options(&self) -> Option<TocOptions> {
        let (a, _) = find_field_blocks(self, "TOC", &|f| !f.contains("\\c ") && !f.contains("\\a "))?;
        let blocks: Vec<&Paragraph> = match &self.body[a] {
            Block::Sdt { content, .. } => content.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None }).collect(),
            Block::Paragraph(p) => vec![p],
            _ => return None,
        };
        let instr = blocks.iter().flat_map(|p| para_fields(p)).find(|f| f.starts_with("TOC"))?;
        let levels = field_switch(&instr, "\\o").and_then(|r| r.split('-').nth(1).and_then(|n| n.parse().ok())).unwrap_or(3);
        let title = blocks.first().filter(|p| p.style_id() == Some("TOCHeading")).map(|p| p.plain_text()).unwrap_or_default();
        Some(TocOptions { levels, title, page_numbers: !instr.contains("\\n"), ..Default::default() })
    }

    pub fn remove_toc(&mut self) -> bool {
        match find_field_blocks(self, "TOC", &|f| !f.contains("\\c ") && !f.contains("\\a ")) {
            Some((a, b)) => {
                self.body.drain(a..=b);
                self.ensure_nonempty();
                true
            }
            None => false,
        }
    }

    /// Rebuild the tables of contents, figures, authorities and the index, then refresh fields.
    pub fn update_tables(&mut self, fonts: &FontDb) {
        if let Some(opts) = self.toc_options() {
            self.insert_toc(0, &opts, fonts);
        }
        for label in self.figure_tables() {
            self.insert_table_of_figures(0, &label, fonts);
        }
        if find_field_blocks(self, "INDEX", &|_| true).is_some() {
            let cols = self.index_columns();
            self.insert_index(0, cols, fonts);
        }
        if find_field_blocks(self, "TOA", &|_| true).is_some() {
            self.insert_toa(0, None, fonts);
        }
        self.update_fields(fonts);
    }

    /// Set the outline level of the paragraphs in a selection ("Add Text"): 1–9, or 0 to leave them out of the TOC.
    pub fn set_outline_level(&mut self, a: &Pos, b: &Pos, level: usize) {
        edit::format_paras(self, a, b, &|ppr| {
            let v = if level == 0 { 9 } else { level - 1 };
            ppr.set_child(Element::new("w:outlineLvl").with_attr("w:val", v.to_string()), PPR_ORDER);
        });
    }
}

fn is_gallery(b: &Block, gallery: &str) -> bool {
    matches!(b, Block::Sdt { pr, .. } if pr.find_local("docPartGallery").is_some_and(|g| g.attr("w:val") == Some(gallery)))
}

// ---------------------------------------------------------------------------
// Captions and the table of figures

pub const CAPTION_LABELS: &[&str] = &["Figure", "Table", "Equation"];

/// Caption paragraphs: (body path, label, full caption text).
pub fn captions(doc: &Document) -> Vec<(Vec<usize>, String, String)> {
    edit::para_paths(&doc.body)
        .into_iter()
        .filter_map(|path| {
            let p = edit::para_in(&doc.body, &path)?;
            let label = para_fields(p).into_iter().find(|f| f.starts_with("SEQ "))?;
            Some((path, field_arg(&label), p.plain_text().replace('\u{FFFC}', "").trim().to_string()))
        })
        .collect()
}

impl Document {
    /// Insert a numbered caption ("Figure 1: text") in its own paragraph after (or before)
    /// the paragraph at `pos`. Returns the end of the new caption.
    pub fn insert_caption(&mut self, pos: &Pos, label: &str, text: &str, above: bool, exclude_label: bool, fonts: &FontDb) -> Pos {
        ensure_styles(self, &["Caption"]);
        // In a table: caption the whole table.
        let mut path = pos.path.clone();
        let mut container_idx = *path.last().unwrap();
        if pos.story == Story::Body && path.len() >= 4
            && let Some(Block::Table(_)) = self.body.get(path[0]) {
                path = vec![path[0]];
                container_idx = path[0];
            }
        let prefix = if exclude_label { String::new() } else { format!("{label} ") };
        let sep = if text.is_empty() || text.starts_with([':', '.', '-', '—']) { String::new() } else { ": ".to_string() };
        let x = format!(
            r#"<w:p {W_NS}><w:pPr><w:pStyle w:val="Caption"/>{}</w:pPr><w:r><w:t xml:space="preserve">{}</w:t></w:r>{}<w:r><w:t xml:space="preserve">{}</w:t></w:r></w:p>"#,
            if above { r#"<w:keepNext/>"# } else { "" },
            esc(&prefix),
            field_xml(&format!("SEQ {label} \\* ARABIC"), "1", ""),
            esc(&format!("{sep}{text}")),
        );
        let block = model::parse_block(&parse(&x));
        let at = if above { container_idx } else { container_idx + 1 };
        let mut new_path = path.clone();
        *new_path.last_mut().unwrap() = at;
        if let Some(c) = edit::blocks_mut(self, &pos.story).and_then(|b| container_for(b, &path)) {
            c.insert(at.min(c.len()), block);
        }
        self.update_fields(fonts);
        let len = edit::para_len(self, &pos.story, &new_path);
        Pos { story: pos.story.clone(), path: new_path, off: len }
    }

    /// Caption labels that have a table of figures in the document.
    fn figure_tables(&self) -> Vec<String> {
        let mut out = Vec::new();
        for b in &self.body {
            if let Block::Paragraph(p) = b {
                for f in para_fields(p).into_iter().filter(|f| f.starts_with("TOC") && f.contains("\\c ")) {
                    if let Some(l) = field_switch(&f, "\\c") {
                        out.push(l);
                    }
                }
            }
        }
        out
    }

    /// Insert (or rebuild) the table of figures for captions labelled `label`.
    pub fn insert_table_of_figures(&mut self, block: usize, label: &str, fonts: &FontDb) {
        let quoted = format!("\\c \"{label}\"");
        let at = match find_field_blocks(self, "TOC", &|f| f.contains(&quoted)) {
            Some((a, b)) => {
                self.body.drain(a..=b);
                a
            }
            None => block.min(self.body.len()),
        };
        let mut entries = Vec::new();
        for (path, l, text) in captions(self) {
            if l != label {
                continue;
            }
            let len = edit::para_len(self, &Story::Body, &path);
            let mark = self.hidden_bookmark("_Toc", &Pos::body(path.clone(), 0), &Pos::body(path, len));
            entries.push(Entry { level: 1, text, mark });
        }
        ensure_styles(self, &["TableofFigures"]);
        let tab = Some((self.text_width_twips(at), "dot"));
        let x = format!(r#"<x {W_NS}>{}</x>"#, toc_paragraphs(&format!("TOC \\h \\z {quoted}"), &entries, &|_| "TableofFigures".into(), tab, "No table of figures entries found."));
        let blocks = model::parse_blocks(&parse(&x));
        for (k, b) in blocks.into_iter().enumerate() {
            self.body.insert(at + k, b);
        }
        self.update_fields(fonts);
    }
}

fn container_for<'a>(blocks: &'a mut Vec<Block>, path: &[usize]) -> Option<&'a mut Vec<Block>> {
    if path.len() <= 1 {
        return Some(blocks);
    }
    match blocks.get_mut(path[0])? {
        Block::Table(t) if path.len() >= 4 => {
            let model::RowItem::Row(r) = t.rows.get_mut(path[1])? else { return None };
            let model::CellItem::Cell(c) = r.cells.get_mut(path[2])? else { return None };
            container_for(&mut c.blocks, &path[3..])
        }
        Block::Sdt { content, .. } => container_for(content, &path[1..]),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Cross-references

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XrefKind {
    Heading,
    Bookmark,
    Footnote,
    Endnote,
    /// A caption label (index into the captions' labels).
    Caption,
}

/// What a cross-reference shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XrefShow {
    /// Heading text, bookmark text, entire caption.
    Text,
    PageNumber,
    /// Note number, or "Figure 1" for captions.
    Number,
    /// "above" / "below".
    AboveBelow,
    /// Caption text only (without label and number).
    CaptionText,
}

/// Targets of a kind: (display text, key). Captions are filtered by `label`.
pub fn xref_targets(doc: &Document, kind: XrefKind, label: &str) -> Vec<(String, String)> {
    match kind {
        XrefKind::Heading => doc
            .headings(9)
            .into_iter()
            .map(|(path, lvl)| {
                let t = edit::para_in(&doc.body, &path).map(|p| p.plain_text()).unwrap_or_default();
                (format!("{}{}", "  ".repeat(lvl - 1), t.trim()), path.iter().map(|i| i.to_string()).collect::<Vec<_>>().join("."))
            })
            .collect(),
        XrefKind::Bookmark => bookmarks(doc, false).into_iter().map(|(n, _)| (n.clone(), n)).collect(),
        XrefKind::Footnote | XrefKind::Endnote => {
            let end = kind == XrefKind::Endnote;
            let refs: Vec<_> = note_refs(doc).into_iter().filter(|r| r.1 == end).collect();
            let notes = if end { &doc.endnotes } else { &doc.footnotes };
            let fmt = if end { &doc.settings.endnote_fmt } else { &doc.settings.footnote_fmt };
            refs.iter()
                .enumerate()
                .map(|(i, (_, _, id))| {
                    let t = notes.get(id).map(|n| n.blocks.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.plain_text()) } else { None }).collect::<String>()).unwrap_or_default();
                    (format!("{} {}", crate::props::format_number(i as i32 + 1, fmt), t.trim()), id.clone())
                })
                .collect()
        }
        XrefKind::Caption => captions(doc).into_iter().filter(|c| c.1 == label).map(|(path, _, t)| (t, path.iter().map(|i| i.to_string()).collect::<Vec<_>>().join("."))).collect(),
    }
}

impl Document {
    /// Insert a cross-reference at `pos` to the target `key` (from [`xref_targets`]).
    pub fn insert_cross_reference(&mut self, pos: &Pos, kind: XrefKind, key: &str, show: XrefShow, link: bool, fonts: &FontDb) -> Pos {
        let path_of = |k: &str| k.split('.').filter_map(|s| s.parse().ok()).collect::<Vec<usize>>();
        let mark = match kind {
            XrefKind::Bookmark => key.to_string(),
            XrefKind::Heading | XrefKind::Caption => {
                let path = path_of(key);
                let text: Vec<char> = edit::para_in(&self.body, &path).map(|p| p.plain_text()).unwrap_or_default().chars().collect();
                let (a, b) = if kind == XrefKind::Caption {
                    // "Figure 12: text" → label and number end after the digits.
                    let lab_end = text.iter().position(|c| c.is_ascii_digit()).map(|s| s + text[s..].iter().take_while(|c| c.is_ascii_digit()).count()).unwrap_or(0);
                    match show {
                        XrefShow::Number => (0, lab_end),
                        XrefShow::CaptionText => {
                            let s = lab_end + text[lab_end..].iter().take_while(|c| matches!(c, ':' | '.' | ' ' | '-' | '—')).count();
                            (s, text.len())
                        }
                        _ => (0, text.len()),
                    }
                } else {
                    (0, text.len())
                };
                let name = format!("_Ref{:09}", 100_000_000 + self.new_id());
                self.add_bookmark(&name, &Pos::body(path.clone(), a), &Pos::body(path, b));
                name
            }
            XrefKind::Footnote | XrefKind::Endnote => {
                let end = kind == XrefKind::Endnote;
                let Some((at, _, _)) = note_refs(self).into_iter().find(|r| r.1 == end && r.2 == key) else { return pos.clone() };
                let name = format!("_Ref{:09}", 100_000_000 + self.new_id());
                self.add_bookmark(&name, &at, &Pos { off: at.off + 1, ..at.clone() });
                name
            }
        };
        let h = if link { " \\h" } else { "" };
        let instr = match (kind, show) {
            (_, XrefShow::PageNumber) => format!("PAGEREF {mark}{h}"),
            (_, XrefShow::AboveBelow) => format!("REF {mark} \\p{h}"),
            (XrefKind::Footnote | XrefKind::Endnote, _) => format!("NOTEREF {mark}{h}"),
            _ => format!("REF {mark}{h}"),
        };
        let x = format!(r#"<w:p {W_NS}>{}</w:p>"#, field_xml(&instr, "?", ""));
        let Block::Paragraph(fp) = model::parse_block(&parse(&x)) else { return pos.clone() };
        let target = pos.clone();
        if let Some(p) = edit::para_mut(self, &target.story, &target.path) {
            p.insert_inlines(target.off, fp.inlines);
        }
        self.update_fields(fonts);
        let new_len = edit::para_len(self, &target.story, &target.path);
        let added = edit::para(self, &target).map(|p| field_result_len(p, &instr)).unwrap_or(0);
        Pos { off: (target.off + added).min(new_len), ..target }
    }
}

/// Visible length of the cached result of the field with instruction `instr` in `p`.
fn field_result_len(p: &Paragraph, instr: &str) -> usize {
    let x = model::paragraph_to_xml(p);
    let mut in_target = false;
    let mut result = false;
    let mut n = 0;
    let mut cur = String::new();
    let mut ts = Vec::new();
    x.find_all_local("r", &mut ts);
    for r in ts {
        for c in r.elements() {
            match c.local() {
                "fldChar" => match c.attr("w:fldCharType") {
                    Some("begin") => cur.clear(),
                    Some("separate") => {
                        in_target = cur.trim() == instr.trim();
                        result = true;
                    }
                    Some("end") => {
                        if in_target {
                            return n;
                        }
                        result = false;
                    }
                    _ => {}
                },
                "instrText" => cur.push_str(&c.text()),
                "t" if result && in_target => n += c.text().chars().count(),
                _ => {}
            }
        }
    }
    n
}

// ---------------------------------------------------------------------------
// Index

impl Document {
    /// Mark an index entry (`XE "main:sub"`) right after `pos`. With `all`, every
    /// occurrence of `text_to_find` in the body is marked.
    pub fn mark_index_entry(&mut self, pos: &Pos, main: &str, sub: &str, all: Option<&str>) -> usize {
        let entry = if sub.is_empty() { main.to_string() } else { format!("{main}:{sub}") };
        let xe = format!("XE \"{}\"", entry.replace('"', ""));
        let mut targets = vec![pos.clone()];
        if let Some(word) = all.filter(|w| !w.is_empty()) {
            targets.clear();
            for path in edit::para_paths(&self.body) {
                let text: Vec<char> = edit::para_in(&self.body, &path).map(|p| p.plain_text()).unwrap_or_default().chars().collect();
                let w: Vec<char> = word.chars().collect();
                let mut i = 0;
                while i + w.len() <= text.len() {
                    if text[i..i + w.len()] == w[..] {
                        targets.push(Pos::body(path.clone(), i + w.len()));
                        i += w.len();
                    } else {
                        i += 1;
                    }
                }
            }
        }
        // Later positions first so offsets stay valid.
        targets.sort_by(|a, b| b.cmp_doc(a));
        for t in &targets {
            let x = format!(r#"<w:p {W_NS}><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> {} </w:instrText></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#, esc(&xe));
            let Block::Paragraph(fp) = model::parse_block(&parse(&x)) else { continue };
            if let Some(p) = edit::para_mut(self, &t.story, &t.path) {
                p.insert_inlines(t.off, fp.inlines);
            }
        }
        targets.len()
    }

    fn index_columns(&self) -> usize {
        find_field_blocks(self, "INDEX", &|_| true)
            .and_then(|(a, _)| match &self.body[a] {
                Block::Paragraph(p) => para_fields(p).into_iter().find(|f| f.starts_with("INDEX")),
                _ => None,
            })
            .and_then(|f| field_switch(&f, "\\c"))
            .and_then(|c| c.parse().ok())
            .unwrap_or(2)
    }

    /// Insert (or rebuild) the index, in `columns` columns, before body block `block`.
    pub fn insert_index(&mut self, block: usize, columns: usize, fonts: &FontDb) {
        let columns = columns.clamp(1, 4);
        // Rebuilding keeps the existing index's place (and its section breaks).
        let existing = find_field_blocks(self, "INDEX", &|_| true);
        let at = match existing {
            Some((a, b)) => {
                // Keep a section break carried by the last index paragraph.
                let keep_sect = match &self.body[b] {
                    Block::Paragraph(p) => p.ppr.as_ref().and_then(|x| x.child("w:sectPr")).cloned(),
                    _ => None,
                };
                self.body.drain(a..=b);
                if let Some(mut sp) = keep_sect {
                    let cols = sp.ensure_child("w:cols", SECTPR_ORDER);
                    cols.set_attr("w:num", columns.to_string());
                    cols.set_attr("w:space", "720");
                    let mut p = Paragraph::new();
                    p.ppr_mut().set_child(sp, PPR_ORDER);
                    self.body.insert(a, Block::Paragraph(p));
                }
                a
            }
            None => block.min(self.body.len()),
        };
        // Entries with the pages they're on.
        let pages = page_numbers(self, fonts);
        let mut entries: Vec<(String, String, Vec<String>)> = Vec::new();
        for path in edit::para_paths(&self.body) {
            let Some(p) = edit::para_in(&self.body, &path) else { continue };
            for f in para_fields(p).into_iter().filter(|f| f.starts_with("XE ")) {
                let arg = field_arg(&f);
                let (main, sub) = arg.split_once(':').map(|(a, b)| (a.trim().to_string(), b.trim().to_string())).unwrap_or((arg.trim().to_string(), String::new()));
                let page = pages.get(&path).cloned().unwrap_or_default();
                match entries.iter_mut().find(|e| e.0 == main && e.1 == sub) {
                    Some(e) => {
                        if !e.2.contains(&page) {
                            e.2.push(page);
                        }
                    }
                    None => entries.push((main, sub, vec![page])),
                }
            }
        }
        entries.sort_by_key(|a| (a.0.to_lowercase(), a.1.to_lowercase()));
        ensure_styles(self, &["Index1", "Index2", "IndexHeading"]);
        let instr = format!("INDEX \\c \"{columns}\" \\z \"1033\"");
        let mut paras = String::new();
        let begin = format!(r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> {} </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>"#, esc(&instr));
        let mut lines: Vec<(usize, String)> = Vec::new();
        let mut last_main = String::new();
        for (main, sub, pages) in &entries {
            if sub.is_empty() {
                lines.push((1, format!("{main}, {}", pages.join(", "))));
            } else {
                if *main != last_main && !entries.iter().any(|e| e.0 == *main && e.1.is_empty()) {
                    lines.push((1, main.clone()));
                }
                lines.push((2, format!("{sub}, {}", pages.join(", "))));
            }
            last_main = main.clone();
        }
        if lines.is_empty() {
            lines.push((1, "No index entries found.".into()));
        }
        let n = lines.len();
        for (k, (lvl, text)) in lines.into_iter().enumerate() {
            paras.push_str(&format!(
                r#"<w:p><w:pPr><w:pStyle w:val="Index{lvl}"/><w:tabs><w:tab w:val="right" w:leader="dot" w:pos="4310"/></w:tabs></w:pPr>{}<w:r><w:rPr><w:noProof/></w:rPr><w:t xml:space="preserve">{}</w:t></w:r>{}</w:p>"#,
                if k == 0 { begin.as_str() } else { "" },
                esc(&text),
                if k + 1 == n { r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"# } else { "" }
            ));
        }
        let mut blocks = model::parse_blocks(&parse(&format!(r#"<x {W_NS}>{paras}</x>"#)));
        if existing.is_none() && columns > 1 {
            // Its own continuous section with columns; the text after continues on the same page.
            let governing = self.sectpr_for_block_mut(at).clone();
            let mut before = governing.clone();
            before.remove_child("w:headerReference");
            before.remove_child("w:footerReference");
            let mut idx_sect = governing.clone();
            idx_sect.set_child(Element::new("w:type").with_attr("w:val", "continuous"), SECTPR_ORDER);
            let cols = idx_sect.ensure_child("w:cols", SECTPR_ORDER);
            cols.set_attr("w:num", columns.to_string());
            cols.set_attr("w:space", "720");
            for n in ["w:headerReference", "w:footerReference"] {
                while idx_sect.child(n).is_some() {
                    idx_sect.remove_child(n);
                }
            }
            let mut first = Paragraph::new();
            first.ppr_mut().set_child(before, PPR_ORDER);
            blocks.insert(0, Block::Paragraph(first));
            if let Some(Block::Paragraph(last)) = blocks.last_mut() {
                last.ppr_mut().set_child(idx_sect, PPR_ORDER);
            }
            // The section after the index starts on the same page.
            let after = self.sectpr_for_block_mut(at);
            after.set_child(Element::new("w:type").with_attr("w:val", "continuous"), SECTPR_ORDER);
        } else if let Some(Block::Paragraph(sp)) = self.body.get(at).filter(|_| existing.is_some()) {
            // Rebuild: the kept section-break paragraph goes back to the end of the index.
            if sp.plain_text().is_empty() && sp.ppr.as_ref().is_some_and(|x| x.child("w:sectPr").is_some()) {
                let sect = sp.ppr.as_ref().and_then(|x| x.child("w:sectPr")).cloned().unwrap();
                self.body.remove(at);
                if let Some(Block::Paragraph(last)) = blocks.last_mut() {
                    last.ppr_mut().set_child(sect, PPR_ORDER);
                }
            }
        }
        for (k, b) in blocks.into_iter().enumerate() {
            self.body.insert(at + k, b);
        }
    }
}

// ---------------------------------------------------------------------------
// Table of authorities

pub const TOA_CATEGORIES: &[&str] = &["Cases", "Statutes", "Other Authorities", "Rules", "Treatises", "Regulations", "Constitutional Provisions"];

impl Document {
    /// Mark a citation (`TA \l "long" \s "short" \c n`) after `pos`.
    pub fn mark_citation(&mut self, pos: &Pos, long: &str, short: &str, category: usize) {
        let instr = format!("TA \\l \"{}\" \\s \"{}\" \\c {}", long.replace('"', ""), short.replace('"', ""), category.clamp(1, 16));
        let x = format!(r#"<w:p {W_NS}><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> {} </w:instrText></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#, esc(&instr));
        let Block::Paragraph(fp) = model::parse_block(&parse(&x)) else { return };
        if let Some(p) = edit::para_mut(self, &pos.story, &pos.path) {
            p.insert_inlines(pos.off, fp.inlines);
        }
    }

    /// Insert (or rebuild) the table of authorities: one category (1-based) or all.
    pub fn insert_toa(&mut self, block: usize, category: Option<usize>, fonts: &FontDb) {
        let mut at = block.min(self.body.len());
        while let Some((a, b)) = find_field_blocks(self, "TOA", &|_| true) {
            // Also drop the heading paragraph before it.
            let a = if a > 0 && matches!(&self.body[a - 1], Block::Paragraph(p) if p.style_id() == Some("TOAHeading")) { a - 1 } else { a };
            self.body.drain(a..=b);
            at = a;
        }
        let pages = page_numbers(self, fonts);
        let mut cites: Vec<(usize, String, Vec<String>)> = Vec::new();
        for path in edit::para_paths(&self.body) {
            let Some(p) = edit::para_in(&self.body, &path) else { continue };
            for f in para_fields(p).into_iter().filter(|f| f.starts_with("TA ")) {
                let long = field_switch(&f, "\\l").unwrap_or_default();
                let cat = field_switch(&f, "\\c").and_then(|c| c.parse().ok()).unwrap_or(1);
                if long.is_empty() {
                    continue;
                }
                let page = pages.get(&path).cloned().unwrap_or_default();
                match cites.iter_mut().find(|c| c.1 == long) {
                    Some(c) => {
                        if !c.2.contains(&page) {
                            c.2.push(page);
                        }
                    }
                    None => cites.push((cat, long, vec![page])),
                }
            }
        }
        cites.sort_by_key(|a| a.1.to_lowercase());
        ensure_styles(self, &["TableofAuthorities", "TOAHeading"]);
        let tab = self.text_width_twips(at);
        let cats: Vec<usize> = match category {
            Some(c) => vec![c],
            None => (1..=TOA_CATEGORIES.len()).filter(|c| cites.iter().any(|x| x.0 == *c)).collect(),
        };
        let mut x = String::new();
        for c in if cats.is_empty() { vec![1] } else { cats } {
            let name = TOA_CATEGORIES.get(c - 1).copied().unwrap_or("Other Authorities");
            x.push_str(&format!(r#"<w:p><w:pPr><w:pStyle w:val="TOAHeading"/></w:pPr><w:r><w:t>{}</w:t></w:r></w:p>"#, esc(name)));
            let entries: Vec<&(usize, String, Vec<String>)> = cites.iter().filter(|e| e.0 == c).collect();
            let instr = format!("TOA \\h \\c \"{c}\" \\p");
            let begin = format!(r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> {} </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>"#, esc(&instr));
            let lines: Vec<String> = if entries.is_empty() {
                vec!["No table of authorities entries found.".into()]
            } else {
                entries.iter().map(|e| format!("{}\t{}", e.1, if e.2.len() >= 5 { "passim".to_string() } else { e.2.join(", ") })).collect()
            };
            let n = lines.len();
            for (k, l) in lines.into_iter().enumerate() {
                let (text, pg) = l.split_once('\t').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((l.clone(), String::new()));
                x.push_str(&format!(
                    r#"<w:p><w:pPr><w:pStyle w:val="TableofAuthorities"/><w:tabs><w:tab w:val="right" w:leader="dot" w:pos="{tab}"/></w:tabs></w:pPr>{}<w:r><w:t xml:space="preserve">{}</w:t></w:r>{}{}</w:p>"#,
                    if k == 0 { begin.as_str() } else { "" },
                    esc(&text),
                    if pg.is_empty() { String::new() } else { format!(r#"<w:r><w:tab/></w:r><w:r><w:t>{}</w:t></w:r>"#, esc(&pg)) },
                    if k + 1 == n { r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"# } else { "" }
                ));
            }
        }
        let blocks = model::parse_blocks(&parse(&format!(r#"<x {W_NS}>{x}</x>"#)));
        for (k, b) in blocks.into_iter().enumerate() {
            self.body.insert(at + k, b);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fonts() -> FontDb {
        FontDb::load_system()
    }

    fn saved(d: &Document) -> Document {
        let pkg = d.to_package();
        let mut buf = std::io::Cursor::new(Vec::new());
        pkg.write(&mut buf).unwrap();
        Document::from_package(crate::opc::Package::from_bytes(buf.into_inner()).unwrap()).unwrap()
    }

    fn doc(lines: &[(&str, Option<&str>)]) -> Document {
        let mut d = Document::new_blank();
        let mut at = edit::start_of_doc(&d);
        for (i, (t, style)) in lines.iter().enumerate() {
            if i > 0 {
                at = edit::split_paragraph(&mut d, &at);
            }
            at = edit::insert_text(&mut d, &at, t, None);
            if let Some(s) = style {
                edit::format_paras(&mut d, &at, &at, &|ppr| edit::set_style(ppr, s));
            }
        }
        d
    }

    #[test]
    fn footnotes_and_endnotes() {
        let f = fonts();
        let mut d = doc(&[("Body text here.", None)]);
        let at = d.insert_note(&Pos::body(vec![0], 4), false);
        edit::insert_text(&mut d, &at, "A footnote.", None);
        let at = d.insert_note(&Pos::body(vec![0], 10), true);
        edit::insert_text(&mut d, &at, "An endnote.", None);
        let d = saved(&d);
        assert_eq!(d.footnotes.get("1").map(|n| n.blocks.len()), Some(1));
        let refs = note_refs(&d);
        assert_eq!(refs.iter().map(|r| r.1).collect::<Vec<_>>(), vec![false, true]);
        let l = crate::layout::layout_document(&d, &f, &Default::default());
        let lines: Vec<&crate::layout::LineInfo> = l.pages[0].lines.iter().collect();
        assert!(lines.iter().any(|l| matches!(&l.story, Story::Footnote(id) if id == "1")));
        assert!(lines.iter().any(|l| matches!(&l.story, Story::Endnote(id) if id == "1")));
        // Endnote numbers are roman, footnote numbers arabic.
        let glyph_text: String = l.pages[0].items.iter().filter_map(|i| if let crate::layout::Item::Glyphs { chars, .. } = i { Some(chars.iter().collect::<String>()) } else { None }).collect();
        assert!(glyph_text.contains("1Afootnote."), "{glyph_text}");
        assert!(glyph_text.contains("iAnendnote."), "{glyph_text}");
        assert!(glyph_text.contains('i'));
    }

    #[test]
    fn toc_lists_headings_with_pages() {
        let f = fonts();
        let mut d = doc(&[("Intro", Some("Heading1")), ("Text", None), ("Details", Some("Heading2")), ("More", None)]);
        edit::insert_item(&mut d, &Pos::body(vec![1], 4), RunItem::Break { kind: Some("page".into()), clear: None }, None);
        d.insert_toc(0, &TocOptions::default(), &f);
        let toc = &d.body[0];
        assert!(is_gallery(toc, "Table of Contents"));
        let Block::Sdt { content, .. } = toc else { panic!() };
        let texts: Vec<String> = content.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.plain_text()) } else { None }).collect();
        assert_eq!(texts[0], "Contents");
        assert!(texts[1].starts_with("Intro\t"), "{texts:?}");
        assert!(texts[2].starts_with("Details\t"), "{texts:?}");
        // Details is after a page break: a higher page number than Intro.
        let pg = |t: &str| t.rsplit('\t').next().unwrap().parse::<i32>().unwrap();
        assert!(pg(&texts[2]) > pg(&texts[1]), "{texts:?}");
        assert_eq!(d.toc_options().map(|o| o.levels), Some(3));
        // Updating after adding a heading picks it up.
        let n = d.body.len();
        let end = Pos::body(vec![n - 1], edit::para_len(&d, &Story::Body, &[n - 1]));
        let at = edit::split_paragraph(&mut d, &end);
        edit::insert_text(&mut d, &at, "Appendix", None);
        edit::format_paras(&mut d, &at, &at, &|ppr| edit::set_style(ppr, "Heading1"));
        d.update_tables(&f);
        let Block::Sdt { content, .. } = &d.body[0] else { panic!() };
        assert!(content.iter().any(|b| matches!(b, Block::Paragraph(p) if p.plain_text().starts_with("Appendix"))));
        assert!(d.remove_toc());
    }

    #[test]
    fn captions_number_and_cross_reference() {
        let f = fonts();
        let mut d = doc(&[("Picture one", None), ("Picture two", None), ("See it", None)]);
        d.insert_caption(&Pos::body(vec![0], 0), "Figure", "First", false, false, &f);
        d.insert_caption(&Pos::body(vec![2], 0), "Figure", "Second", false, false, &f);
        let caps = captions(&d);
        assert_eq!(caps.iter().map(|c| c.2.as_str()).collect::<Vec<_>>(), vec!["Figure 1: First", "Figure 2: Second"]);
        // A caption inserted before the others renumbers them.
        d.insert_caption(&Pos::body(vec![0], 0), "Figure", "Zero", true, false, &f);
        let caps = captions(&d);
        assert_eq!(caps.iter().map(|c| c.2.as_str()).collect::<Vec<_>>(), vec!["Figure 1: Zero", "Figure 2: First", "Figure 3: Second"]);
        let targets = xref_targets(&d, XrefKind::Caption, "Figure");
        let last = d.body.len() - 1;
        let end = edit::para_len(&d, &Story::Body, &[last]);
        d.insert_cross_reference(&Pos::body(vec![last], end), XrefKind::Caption, &targets[2].1, XrefShow::Number, true, &f);
        let Block::Paragraph(p) = &d.body[last] else { panic!() };
        assert_eq!(p.plain_text(), "See itFigure 3");
        d.insert_table_of_figures(0, "Figure", &f);
        assert!(d.body.iter().any(|b| matches!(b, Block::Paragraph(p) if p.plain_text().starts_with("Figure 2: First\t"))));
        let d2 = saved(&d);
        assert_eq!(captions(&d2).len(), 3);
    }

    #[test]
    fn index_and_authorities() {
        let f = fonts();
        let mut d = doc(&[("Apples are red.", None), ("Bananas are yellow.", None), ("Smith v. Jones decided it.", None)]);
        let n = d.mark_index_entry(&Pos::body(vec![0], 0), "Fruit", "Apple", Some("Apples"));
        assert_eq!(n, 1);
        d.mark_index_entry(&Pos::body(vec![1], 7), "Bananas", "", None);
        d.mark_citation(&Pos::body(vec![2], 14), "Smith v. Jones, 1 U.S. 1 (1999)", "Smith v. Jones", 1);
        let end = d.body.len();
        d.insert_index(end, 2, &f);
        let texts: Vec<String> = d.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.plain_text()) } else { None }).collect();
        assert!(texts.iter().any(|t| t == "Bananas, 1"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "Fruit"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "Apple, 1"), "{texts:?}");
        // Two-column index section.
        assert!(d.sections().iter().any(|s| s.1.cols == 2));
        d.insert_toa(0, None, &f);
        let texts: Vec<String> = d.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.plain_text()) } else { None }).collect();
        assert_eq!(texts[0], "Cases");
        assert!(texts[1].starts_with("Smith v. Jones, 1 U.S. 1 (1999)\t"), "{texts:?}");
        // Rebuilding doesn't duplicate.
        d.update_tables(&f);
        let count = d.body.iter().filter(|b| matches!(b, Block::Paragraph(p) if p.plain_text() == "Cases")).count();
        assert_eq!(count, 1);
    }

    #[test]
    fn bookmarks_and_links() {
        let mut d = doc(&[("Go to the target", None), ("Target here", None)]);
        d.add_bookmark("Target", &Pos::body(vec![1], 0), &Pos::body(vec![1], 6));
        assert_eq!(bookmarks(&d, false).iter().map(|b| b.0.as_str()).collect::<Vec<_>>(), vec!["Target"]);
        assert_eq!(bookmark_text(&d, "Target").as_deref(), Some("Target"));
        let end = d.insert_hyperlink(&Pos::body(vec![0], 10), &Pos::body(vec![0], 16), "target", &LinkTarget::Anchor("Target".into()));
        assert_eq!(end.off, 16);
        let (t, text, a, b) = hyperlink_at(&d, &Pos::body(vec![0], 12)).unwrap();
        assert_eq!((t, text.as_str(), a, b), (LinkTarget::Anchor("Target".into()), "target", 10, 16));
        d.insert_hyperlink(&Pos::body(vec![0], 0), &Pos::body(vec![0], 0), "Site", &LinkTarget::Url("https://example.com".into()));
        let d2 = saved(&d);
        let (t, _, _, _) = hyperlink_at(&d2, &Pos::body(vec![0], 1)).unwrap();
        assert_eq!(t, LinkTarget::Url("https://example.com".into()));
        let mut d3 = d2.clone();
        assert!(d3.remove_hyperlink(&Pos::body(vec![0], 1)));
        assert!(hyperlink_at(&d3, &Pos::body(vec![0], 1)).is_none());
        d3.delete_bookmark("Target");
        assert!(bookmarks(&d3, false).is_empty());
    }
}
