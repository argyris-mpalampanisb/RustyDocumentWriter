//! Citations and bibliography, stored the way Word stores them: the document's sources
//! in a custom XML part (`b:Sources`, the bibliography schema), citations as `CITATION`
//! fields inside citation content controls, and the bibliography as a `BIBLIOGRAPHY`
//! field in a "Bibliographies" gallery block. Five styles: APA, Chicago, Harvard, IEEE, MLA.

use crate::document::Document;
use crate::edit::{self, Pos};
use crate::model::{self, Block, Paragraph};
use crate::xml::{self, Element};

const B_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/bibliography";
const REL_CUSTOM_XML: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXml";
const REL_CUSTOM_XML_PROPS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXmlProps";
const W_NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;

/// Citation styles: (name shown, StyleName, SelectedStyle, Version).
pub const STYLES: &[(&str, &str, &str, &str)] = &[
    ("APA", "APA", "\\APASixthEditionOfficeOnline.xsl", "6"),
    ("Chicago", "Chicago", "\\Chicago.XSL", "16"),
    ("Harvard", "Harvard - Anglia", "\\HarvardAnglia2008OfficeOnline.xsl", "2008"),
    ("IEEE", "IEEE", "\\IEEE2006OfficeOnline.xsl", "2006"),
    ("MLA", "MLA", "\\MLASeventhEditionOfficeOnline.xsl", "7"),
];

/// Source types offered in the source dialog: (SourceType, name shown).
pub const SOURCE_TYPES: &[(&str, &str)] = &[
    ("Book", "Book"),
    ("JournalArticle", "Journal Article"),
    ("ArticleInAPeriodical", "Article in a Periodical"),
    ("ConferenceProceedings", "Conference Proceedings"),
    ("Report", "Report"),
    ("InternetSite", "Web site"),
    ("DocumentFromInternetSite", "Document From Web site"),
    ("Misc", "Miscellaneous"),
];

/// Simple text fields of a source, in dialog order: (element, label).
pub const FIELDS: &[(&str, &str)] = &[
    ("Title", "Title"),
    ("Year", "Year"),
    ("City", "City"),
    ("Publisher", "Publisher"),
    ("JournalName", "Journal Name"),
    ("PeriodicalTitle", "Periodical Title"),
    ("InternetSiteTitle", "Name of Web Page"),
    ("Volume", "Volume"),
    ("Issue", "Issue"),
    ("Pages", "Pages"),
    ("Institution", "Institution"),
    ("URL", "URL"),
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Source {
    pub tag: String,
    pub kind: String,
    /// (last, first) names of the authors; a corporate author is a single (name, "").
    pub authors: Vec<(String, String)>,
    pub fields: Vec<(String, String)>,
}

impl Source {
    pub fn get(&self, k: &str) -> &str {
        self.fields.iter().find(|f| f.0 == k).map(|f| f.1.as_str()).unwrap_or("")
    }

    pub fn set(&mut self, k: &str, v: &str) {
        match self.fields.iter_mut().find(|f| f.0 == k) {
            Some(f) => f.1 = v.to_string(),
            None => self.fields.push((k.to_string(), v.to_string())),
        }
        self.fields.retain(|f| !f.1.is_empty());
    }

    /// A tag like Word's: first author's last name (3 letters) + 2-digit year.
    pub fn make_tag(&self, taken: &[String]) -> String {
        let base: String = self.authors.first().map(|a| a.0.chars().filter(|c| c.is_alphanumeric()).take(3).collect()).unwrap_or_else(|| "Src".into());
        let yy: String = self.get("Year").chars().rev().take(2).collect::<Vec<_>>().into_iter().rev().collect();
        let stem = format!("{base}{yy}");
        let mut tag = stem.clone();
        let mut n = 1;
        while taken.contains(&tag) {
            tag = format!("{stem}{n}");
            n += 1;
        }
        tag
    }

    /// "Smith, John — Title (2020)" for lists.
    pub fn label(&self) -> String {
        let who = self.authors.iter().map(|(l, f)| if f.is_empty() { l.clone() } else { format!("{l}, {f}") }).collect::<Vec<_>>().join("; ");
        let year = self.get("Year");
        format!("{}{}{}", if who.is_empty() { String::new() } else { format!("{who} — ") }, self.get("Title"), if year.is_empty() { String::new() } else { format!(" ({year})") })
    }

    fn parse(e: &Element) -> Source {
        let mut s = Source::default();
        for c in e.elements() {
            match c.local() {
                "Tag" => s.tag = c.text(),
                "SourceType" => s.kind = c.text(),
                "Author" => {
                    // b:Author/b:Author/b:NameList/b:Person or b:Author/b:Author/b:Corporate.
                    if let Some(main) = c.elements().find(|x| x.local() == "Author") {
                        if let Some(corp) = main.child_local("Corporate") {
                            s.authors.push((corp.text(), String::new()));
                        }
                        let mut people = Vec::new();
                        main.find_all_local("Person", &mut people);
                        for p in people {
                            s.authors.push((p.child_local("Last").map(|x| x.text()).unwrap_or_default(), p.child_local("First").map(|x| x.text()).unwrap_or_default()));
                        }
                    }
                }
                "Guid" | "RefOrder" | "LCID" => {}
                other if c.elements().next().is_none() => s.fields.push((other.to_string(), c.text())),
                _ => {}
            }
        }
        s
    }

    fn to_xml(&self, order: Option<usize>) -> String {
        let mut x = format!("<b:Source><b:Tag>{}</b:Tag><b:SourceType>{}</b:SourceType>", esc(&self.tag), esc(&self.kind));
        if !self.authors.is_empty() {
            x.push_str("<b:Author><b:Author>");
            if self.authors.len() == 1 && self.authors[0].1.is_empty() {
                x.push_str(&format!("<b:Corporate>{}</b:Corporate>", esc(&self.authors[0].0)));
            } else {
                x.push_str("<b:NameList>");
                for (l, f) in &self.authors {
                    x.push_str(&format!("<b:Person><b:Last>{}</b:Last>{}</b:Person>", esc(l), if f.is_empty() { String::new() } else { format!("<b:First>{}</b:First>", esc(f)) }));
                }
                x.push_str("</b:NameList>");
            }
            x.push_str("</b:Author></b:Author>");
        }
        for (k, v) in &self.fields {
            x.push_str(&format!("<b:{k}>{}</b:{k}>", esc(v)));
        }
        if let Some(o) = order {
            x.push_str(&format!("<b:RefOrder>{o}</b:RefOrder>"));
        }
        x.push_str("</b:Source>");
        x
    }
}

fn esc(s: &str) -> String {
    let mut o = String::new();
    xml::escape_text(s, &mut o);
    o
}

/// The custom XML part holding the sources, if the document has one.
fn sources_part(doc: &Document) -> Option<String> {
    doc.package.parts.iter().filter(|p| p.name.starts_with("customXml/item") && !p.name.contains("Props") && p.name.ends_with(".xml")).map(|p| p.name.clone()).find(|n| {
        doc.package.get_xml(n).is_some_and(|x| x.root.local() == "Sources")
    })
}

/// The document's sources and its citation style index.
pub fn sources(doc: &Document) -> (Vec<Source>, usize) {
    let Some(x) = sources_part(doc).and_then(|p| doc.package.get_xml(&p)) else { return (Vec::new(), 0) };
    let style = x.root.attr("StyleName").and_then(|n| STYLES.iter().position(|s| s.1 == n || n.starts_with(s.0))).unwrap_or(0);
    (x.root.elements().filter(|e| e.local() == "Source").map(Source::parse).collect(), style)
}

fn guid(n: u32) -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0) as u64;
    let h = t ^ (n as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    format!("{{{:08X}-{:04X}-4{:03X}-A{:03X}-{:012X}}}", (h >> 32) as u32, (h >> 16) as u16, (h & 0xFFF) as u16, ((h >> 12) & 0xFFF) as u16, h & 0xFFFF_FFFF_FFFF)
}

impl Document {
    /// Store the sources list and style (creating the custom XML part when needed).
    pub fn set_sources(&mut self, list: &[Source], style: usize) {
        let (_, sname, sel, ver) = STYLES[style.min(STYLES.len() - 1)];
        let order = cited_order(self);
        let body: String = list.iter().map(|s| s.to_xml(order.iter().position(|t| *t == s.tag).map(|i| i + 1))).collect();
        let x = format!(r#"<?xml version="1.0" standalone="yes"?>
<b:Sources SelectedStyle="{}" StyleName="{}" Version="{}" xmlns:b="{B_NS}" xmlns="{B_NS}">{body}</b:Sources>"#, esc(sel), esc(sname), ver);
        let path = match sources_part(self) {
            Some(p) => p,
            None => {
                let n = (1..).find(|n| self.package.get(&format!("customXml/item{n}.xml")).is_none()).unwrap();
                let path = format!("customXml/item{n}.xml");
                let props = format!("customXml/itemProps{n}.xml");
                self.package.set(
                    &props,
                    format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<ds:datastoreItem ds:itemID="{}" xmlns:ds="http://schemas.openxmlformats.org/officeDocument/2006/customXml"><ds:schemaRefs><ds:schemaRef ds:uri="{B_NS}"/></ds:schemaRefs></ds:datastoreItem>"#, guid(n))
                    .into_bytes(),
                );
                self.package.ensure_override_content_type(&props, "application/vnd.openxmlformats-officedocument.customXmlProperties+xml");
                self.package.add_rel(&path, REL_CUSTOM_XML_PROPS, &format!("itemProps{n}.xml"), false);
                let main = self.main_part.clone();
                self.package.add_rel(&main, REL_CUSTOM_XML, &format!("../customXml/item{n}.xml"), false);
                path
            }
        };
        self.package.set(&path, x.into_bytes());
    }

    /// Add or replace (by tag) a source.
    pub fn save_source(&mut self, src: &Source) {
        let (mut list, style) = sources(self);
        match list.iter_mut().find(|s| s.tag == src.tag) {
            Some(s) => *s = src.clone(),
            None => list.push(src.clone()),
        }
        self.set_sources(&list, style);
        self.update_citations();
    }

    pub fn delete_source(&mut self, tag: &str) {
        let (mut list, style) = sources(self);
        list.retain(|s| s.tag != tag);
        self.set_sources(&list, style);
    }

    /// Change the citation style and refresh citations and the bibliography.
    pub fn set_citation_style(&mut self, style: usize) {
        let (list, _) = sources(self);
        self.set_sources(&list, style);
        self.update_citations();
    }

    /// Insert a citation of `tag` at `pos`; returns the position after it.
    pub fn insert_citation(&mut self, pos: &Pos, tag: &str) -> Pos {
        let id = 1_500_000_000u32.wrapping_add(self.new_id());
        let x = format!(
            r#"<w:p {W_NS}><w:sdt><w:sdtPr><w:id w:val="{id}"/><w:citation/></w:sdtPr><w:sdtContent>{}</w:sdtContent></w:sdt></w:p>"#,
            crate::references::field_xml(&format!("CITATION {tag} \\l 1033"), "?", "")
        );
        let mut e = xml::parse_str(&x).expect("citation").root;
        e.remove_attr("xmlns:w");
        let Block::Paragraph(fp) = model::parse_block(&e) else { return pos.clone() };
        if let Some(p) = edit::para_mut(self, &pos.story, &pos.path) {
            p.insert_inlines(pos.off, fp.inlines);
        }
        // Keep the sources' reference order (IEEE numbers) current.
        let (list, style) = sources(self);
        self.set_sources(&list, style);
        self.update_citations();
        let len = edit::para_len(self, &pos.story, &pos.path);
        let shown: usize = citation_text(self, tag).chars().count();
        Pos { off: (pos.off + shown).min(len), ..pos.clone() }
    }

    /// Refresh every citation's text and the bibliography.
    pub fn update_citations(&mut self) {
        let doc = self.clone();
        for path in edit::para_paths(&self.body) {
            if let Some(p) = edit::para_mut(self, &crate::layout::Story::Body, &path)
                && crate::references::para_fields(p).iter().any(|f| f.starts_with("CITATION")) {
                    set_citation_results(p, &doc);
                }
        }
        if let Some(i) = self.body.iter().position(is_bibliography) {
            let heading = bibliography_heading(&self.body[i]);
            let b = self.bibliography_block(heading.as_deref());
            self.body[i] = b;
        }
    }

    /// Insert a bibliography with an optional heading ("References", "Works Cited"…) before body block `block`.
    pub fn insert_bibliography(&mut self, block: usize, heading: Option<&str>) {
        self.body.retain(|b| !is_bibliography(b));
        let at = block.min(self.body.len());
        let b = self.bibliography_block(heading);
        self.body.insert(at, b);
    }

    fn bibliography_block(&mut self, heading: Option<&str>) -> Block {
        crate::references::ensure_styles(self, &["Bibliography"]);
        let (list, style) = sources(self);
        let order = cited_order(self);
        let mut entries: Vec<(String, &Source)> = list.iter().map(|s| (sort_key(s), s)).collect();
        if STYLES[style].0 == "IEEE" {
            entries.sort_by_key(|(_, s)| order.iter().position(|t| *t == s.tag).unwrap_or(usize::MAX));
        } else {
            entries.sort_by(|a, b| a.0.cmp(&b.0));
        }
        let mut paras = String::new();
        if let Some(h) = heading {
            paras.push_str(&format!(r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>{}</w:t></w:r></w:p>"#, esc(h)));
        }
        let begin = r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> BIBLIOGRAPHY </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>"#;
        let end = r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#;
        let lines: Vec<Vec<(String, bool)>> = if entries.is_empty() {
            vec![vec![("There are no sources in the current document.".to_string(), false)]]
        } else {
            entries.iter().map(|(_, s)| bib_entry(s, style, order.iter().position(|t| *t == s.tag).map(|i| i + 1).unwrap_or(0))).collect()
        };
        let n = lines.len();
        let ind = r#"<w:ind w:left="720" w:hanging="720"/>"#;
        for (k, parts) in lines.into_iter().enumerate() {
            let runs: String = parts
                .iter()
                .map(|(t, italic)| format!(r#"<w:r><w:rPr>{}<w:noProof/></w:rPr><w:t xml:space="preserve">{}</w:t></w:r>"#, if *italic { "<w:i/><w:iCs/>" } else { "" }, esc(t)))
                .collect();
            paras.push_str(&format!(
                r#"<w:p><w:pPr><w:pStyle w:val="Bibliography"/>{ind}</w:pPr>{}{runs}{}</w:p>"#,
                if k == 0 { begin } else { "" },
                if k + 1 == n { end } else { "" }
            ));
        }
        let id = 1_600_000_000u32.wrapping_add(self.new_id());
        let x = format!(
            r#"<w:sdt {W_NS}><w:sdtPr><w:id w:val="{id}"/><w:docPartObj><w:docPartGallery w:val="Bibliographies"/></w:docPartObj></w:sdtPr><w:sdtContent>{paras}</w:sdtContent></w:sdt>"#
        );
        let mut e = xml::parse_str(&x).expect("bibliography").root;
        e.remove_attr("xmlns:w");
        model::parse_block(&e)
    }
}

fn is_bibliography(b: &Block) -> bool {
    matches!(b, Block::Sdt { pr, .. } if pr.find_local("docPartGallery").is_some_and(|g| g.attr("w:val") == Some("Bibliographies")) || pr.child_local("bibliography").is_some())
}

fn bibliography_heading(b: &Block) -> Option<String> {
    let Block::Sdt { content, .. } = b else { return None };
    match content.first() {
        Some(Block::Paragraph(p)) if crate::references::para_fields(p).is_empty() => Some(p.plain_text()),
        _ => None,
    }
}

/// Source tags in order of first citation (IEEE numbering).
fn cited_order(doc: &Document) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for path in edit::para_paths(&doc.body) {
        let Some(p) = edit::para_in(&doc.body, &path) else { continue };
        for f in crate::references::para_fields(p).into_iter().filter(|f| f.starts_with("CITATION")) {
            for t in citation_tags(&f) {
                if !out.contains(&t) {
                    out.push(t);
                }
            }
        }
    }
    out
}

/// `CITATION A \l 1033 \m B` → [A, B].
fn citation_tags(instr: &str) -> Vec<String> {
    let mut out = vec![crate::references::field_arg(instr)];
    let mut rest = instr;
    while let Some(i) = rest.find("\\m ") {
        rest = &rest[i + 3..];
        if let Some(t) = rest.split_whitespace().next() {
            out.push(t.to_string());
        }
    }
    out.retain(|t| !t.is_empty());
    out
}

fn sort_key(s: &Source) -> String {
    format!("{} {}", s.authors.first().map(|a| a.0.to_lowercase()).unwrap_or_else(|| s.get("Title").to_lowercase()), s.get("Year"))
}

fn initials(first: &str) -> String {
    first.split_whitespace().filter_map(|w| w.chars().next()).map(|c| format!("{c}.")).collect::<Vec<_>>().join(" ")
}

/// In-text citation of one or more sources.
pub fn citation_text(doc: &Document, instr_or_tag: &str) -> String {
    let (list, style) = sources(doc);
    let tags = if instr_or_tag.starts_with("CITATION") { citation_tags(instr_or_tag) } else { vec![instr_or_tag.to_string()] };
    let order = cited_order(doc);
    let name = STYLES[style.min(STYLES.len() - 1)].0;
    let parts: Vec<String> = tags
        .iter()
        .map(|t| {
            let Some(s) = list.iter().find(|s| s.tag == *t) else { return format!("Invalid source specified: {t}") };
            let year = s.get("Year");
            let lasts: Vec<&str> = s.authors.iter().map(|a| a.0.as_str()).collect();
            let who = match (name, lasts.len()) {
                (_, 0) => s.get("Title").to_string(),
                (_, 1) => lasts[0].to_string(),
                ("APA" | "Harvard", 2) => format!("{} & {}", lasts[0], lasts[1]),
                (_, 2) => format!("{} and {}", lasts[0], lasts[1]),
                _ => format!("{} et al.", lasts[0]),
            };
            match name {
                "IEEE" => format!("{}", order.iter().position(|x| x == t).map(|i| i + 1).unwrap_or(0)),
                "MLA" => who,
                "Chicago" => format!("{who} {year}").trim().to_string(),
                _ => format!("{who}, {year}").trim_end_matches(", ").to_string(),
            }
        })
        .collect();
    match name {
        "IEEE" => format!("[{}]", parts.join(", ")),
        _ => format!("({})", parts.join("; ")),
    }
}

fn set_citation_results(p: &mut Paragraph, doc: &Document) {
    // Reuse the field-result writer through a temporary paragraph swap.
    let mut tmp = p.clone();
    let f = |instr: &str| instr.starts_with("CITATION").then(|| citation_text(doc, instr));
    crate::references::set_field_results(&mut tmp, &f);
    *p = tmp;
}

/// A bibliography entry as (text, italic) pieces.
fn bib_entry(s: &Source, style: usize, number: usize) -> Vec<(String, bool)> {
    let name = STYLES[style.min(STYLES.len() - 1)].0;
    let year = s.get("Year");
    let title = s.get("Title");
    let journal = [s.get("JournalName"), s.get("PeriodicalTitle"), s.get("InternetSiteTitle")].into_iter().find(|x| !x.is_empty()).unwrap_or("");
    let place = match (s.get("City"), s.get("Publisher")) {
        ("", "") => String::new(),
        ("", p) => p.to_string(),
        (c, "") => c.to_string(),
        (c, p) => format!("{c}: {p}"),
    };
    let url = s.get("URL");
    let vol = s.get("Volume");
    let issue = s.get("Issue");
    let pages = s.get("Pages");
    let corp = |a: &(String, String)| a.1.is_empty();
    let authors_apa = || {
        let names: Vec<String> = s.authors.iter().map(|a| if corp(a) { a.0.clone() } else { format!("{}, {}", a.0, initials(&a.1)) }).collect();
        match names.len() {
            0 => String::new(),
            1 => names[0].clone(),
            n => format!("{}, & {}", names[..n - 1].join(", "), names[n - 1]),
        }
    };
    let authors_full = || {
        let names: Vec<String> = s
            .authors
            .iter()
            .enumerate()
            .map(|(i, a)| if corp(a) { a.0.clone() } else if i == 0 { format!("{}, {}", a.0, a.1) } else { format!("{} {}", a.1, a.0) })
            .collect();
        match names.len() {
            0 => String::new(),
            1 => names[0].clone(),
            2 => format!("{} and {}", names[0], names[1]),
            n => format!("{}, and {}", names[..n - 1].join(", "), names[n - 1]),
        }
    };
    let is_article = !journal.is_empty();
    let mut v: Vec<(String, bool)> = Vec::new();
    let mut t = |x: &str, i: bool| {
        if !x.is_empty() {
            v.push((x.to_string(), i));
        }
    };
    match name {
        "MLA" => {
            let a = authors_full();
            if !a.is_empty() {
                t(&format!("{}. ", a.trim_end_matches('.')), false);
            }
            if is_article {
                t(&format!("\u{201C}{title}.\u{201D} "), false);
                t(journal, true);
                let vi = [vol, issue].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(".");
                t(&format!(" {vi} ({year}): {pages}.").replace(" ()", "").replace(": .", "."), false);
            } else {
                t(title, true);
                t(&format!(". {place}, {year}.").replace(", .", ".").replace(". , ", ". "), false);
            }
            if !url.is_empty() {
                t(&format!(" <{url}>."), false);
            }
        }
        "Chicago" => {
            let a = authors_full();
            if !a.is_empty() {
                t(&format!("{}. ", a.trim_end_matches('.')), false);
            }
            if !year.is_empty() {
                t(&format!("{year}. "), false);
            }
            if is_article {
                t(&format!("\u{201C}{title}.\u{201D} "), false);
                t(journal, true);
                t(&format!(" {vol}{}{}.", if issue.is_empty() { String::new() } else { format!(" ({issue})") }, if pages.is_empty() { String::new() } else { format!(": {pages}") }), false);
            } else {
                t(title, true);
                t(&format!(". {place}."), false);
            }
            if !url.is_empty() {
                t(&format!(" {url}."), false);
            }
        }
        "IEEE" => {
            t(&format!("[{number}]\t"), false);
            let names: Vec<String> = s.authors.iter().map(|a| if corp(a) { a.0.clone() } else { format!("{} {}", initials(&a.1), a.0).trim().to_string() }).collect();
            let a = match names.len() {
                0 => String::new(),
                1 => names[0].clone(),
                n => format!("{} and {}", names[..n - 1].join(", "), names[n - 1]),
            };
            if !a.is_empty() {
                t(&format!("{a}, "), false);
            }
            if is_article {
                t(&format!("\u{201C}{title},\u{201D} "), false);
                t(journal, true);
                t(&format!("{}{}{}, {year}.", if vol.is_empty() { String::new() } else { format!(", vol. {vol}") }, if issue.is_empty() { String::new() } else { format!(", no. {issue}") }, if pages.is_empty() { String::new() } else { format!(", pp. {pages}") }), false);
            } else {
                t(title, true);
                t(&format!(", {place}, {year}.").replace(", , ", ", "), false);
            }
            if !url.is_empty() {
                t(&format!(" [Online]. Available: {url}"), false);
            }
        }
        // APA and Harvard.
        _ => {
            let a = authors_apa();
            let harvard = name == "Harvard";
            if !a.is_empty() {
                t(&format!("{} ", a), false);
            }
            t(&if harvard { format!("{year}. ") } else { format!("({year}). ") }, false);
            if is_article {
                t(&format!("{title}. "), false);
                t(journal, true);
                t(&format!("{}{}{}.", if vol.is_empty() { String::new() } else { format!(", {vol}") }, if issue.is_empty() { String::new() } else { format!("({issue})") }, if pages.is_empty() { String::new() } else { format!(", {pages}") }), false);
            } else {
                t(title, true);
                t(&format!(". {place}."), false);
            }
            if !url.is_empty() {
                t(&format!(" Retrieved from {url}"), false);
            }
        }
    }
    // Tidy doubled punctuation from empty fields.
    for p in v.iter_mut() {
        for (a, b) in [(" .", "."), ("..", "."), (". .", "."), (", .", ".")] {
            while p.0.contains(a) {
                p.0 = p.0.replace(a, b);
            }
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book(last: &str, first: &str, title: &str, year: &str) -> Source {
        let mut s = Source { kind: "Book".into(), authors: vec![(last.into(), first.into())], ..Default::default() };
        s.set("Title", title);
        s.set("Year", year);
        s.set("City", "London");
        s.set("Publisher", "Penguin");
        s.tag = s.make_tag(&[]);
        s
    }

    #[test]
    fn citations_and_bibliography() {
        let mut d = Document::new_blank();
        let at = edit::start_of_doc(&d);
        let end = edit::insert_text(&mut d, &at, "As shown ", None);
        let a = book("Smith", "John Paul", "Big Ideas", "2020");
        let b = book("Adams", "Ann", "Small Things", "2018");
        d.save_source(&a);
        d.save_source(&b);
        assert_eq!(sources(&d).0.len(), 2);
        let after = d.insert_citation(&end, &a.tag);
        assert_eq!(edit::para(&d, &after).unwrap().plain_text(), "As shown (Smith, 2020)");
        d.insert_bibliography(1, Some("References"));
        let Block::Sdt { content, .. } = &d.body[1] else { panic!("bibliography block") };
        let texts: Vec<String> = content.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.plain_text()) } else { None }).collect();
        assert_eq!(texts[0], "References");
        assert_eq!(texts[1], "Adams, A. (2018). Small Things. London: Penguin.");
        assert_eq!(texts[2], "Smith, J. P. (2020). Big Ideas. London: Penguin.");
        // Switching style rewrites citation and bibliography.
        d.set_citation_style(3);
        assert_eq!(edit::para(&d, &after).unwrap().plain_text(), "As shown [1]");
        let Block::Sdt { content, .. } = &d.body[1] else { panic!() };
        let first = content.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.plain_text()) } else { None }).nth(1).unwrap();
        assert!(first.starts_with("[1]\tJ. P. Smith, Big Ideas"), "{first}");
        // Sources survive saving.
        let pkg = d.to_package();
        let mut buf = std::io::Cursor::new(Vec::new());
        pkg.write(&mut buf).unwrap();
        let d2 = Document::from_package(crate::opc::Package::from_bytes(buf.into_inner()).unwrap()).unwrap();
        let (list, style) = sources(&d2);
        assert_eq!((list.len(), STYLES[style].0), (2, "IEEE"));
        assert_eq!(list.iter().find(|s| s.tag == a.tag).unwrap(), &a);
    }
}
