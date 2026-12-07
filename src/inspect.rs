//! Inspect Document: find (and remove) hidden or personal information before a
//! document is shared, like Word's File ▸ Info ▸ Check for Issues ▸ Inspect Document.
//!
//! [`inspect`] reports what a document carries in each [`Category`]; [`remove`]
//! returns a copy without the chosen categories. Removal works on the saved form
//! (the package) and reloads it, so it reaches parts the editing model doesn't
//! keep (document properties, custom XML, pictures).
//!
//! Picture metadata is stripped losslessly: JPEG/PNG metadata segments are dropped
//! without re-encoding, and a JPEG keeps only its orientation so photos stay upright.

use crate::document::Document;
use crate::opc::{self, Package};
use crate::props::SETTINGS_ORDER;
use crate::review;
use crate::xml::{self, Element, Node};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    /// Comments, tracked changes and the list of people who made them.
    Review,
    /// Author and other file properties, revision ids, paths to files on this computer.
    Properties,
    /// Custom XML data and document variables.
    CustomData,
    /// Text formatted as hidden.
    HiddenText,
    /// Camera details, location and other metadata inside pictures.
    PictureData,
    /// VBA macros.
    Macros,
}

pub const CATEGORIES: [Category; 6] = [Category::Review, Category::Properties, Category::CustomData, Category::HiddenText, Category::PictureData, Category::Macros];

impl Category {
    pub fn title(self) -> &'static str {
        match self {
            Category::Review => "Comments and tracked changes",
            Category::Properties => "Document properties and personal information",
            Category::CustomData => "Custom XML data",
            Category::HiddenText => "Hidden text",
            Category::PictureData => "Picture metadata",
            Category::Macros => "Macros",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Category::Review => "Inspects the document for comments, tracked changes and the names of the people who made them. Removing accepts all tracked changes.",
            Category::Properties => "Inspects for hidden metadata or personal information saved with the document: author, company, revision ids, and paths to files on your computer.",
            Category::CustomData => "Inspects for custom XML data and document variables stored with this document.",
            Category::HiddenText => "Inspects the document for text that has been formatted as hidden.",
            Category::PictureData => "Inspects pictures for camera details, GPS location and other metadata saved inside them.",
            Category::Macros => "Inspects the document for macros (VBA code).",
        }
    }
}

/// One line of a report: an English template with `{}` placeholders and its values
/// (the interface translates the template and fills it in).
#[derive(Clone, Debug, PartialEq)]
pub struct Detail {
    pub text: &'static str,
    pub args: Vec<String>,
    /// Sub-lines joined with ", " into the last `{}` (e.g. what a picture carries).
    pub items: Vec<Detail>,
}

impl Detail {
    fn new(text: &'static str, args: &[&dyn std::fmt::Display]) -> Detail {
        Detail { text, args: args.iter().map(|a| a.to_string()).collect(), items: Vec::new() }
    }

    /// The values to fill in, with the items (already translated by `item`) last.
    pub fn values(&self, item: impl Fn(&Detail) -> String) -> Vec<String> {
        let mut v = self.args.clone();
        if !self.items.is_empty() {
            v.push(self.items.iter().map(item).collect::<Vec<_>>().join(", "));
        }
        v
    }

    /// The line in English.
    pub fn english(&self) -> String {
        let values = self.values(Detail::english);
        let mut out = String::new();
        let mut args = values.iter();
        let mut rest = self.text;
        while let Some(i) = rest.find("{}") {
            out.push_str(&rest[..i]);
            out.push_str(args.next().map(String::as_str).unwrap_or(""));
            rest = &rest[i + 2..];
        }
        out.push_str(rest);
        out
    }
}

#[derive(Clone, Debug)]
pub struct Finding {
    pub category: Category,
    /// What was found; empty when the document is clean in this category.
    pub details: Vec<Detail>,
}

const REL_PEOPLE: &str = "/people";
const REL_CUSTOM_XML: &str = "/customXml";
const REL_CUSTOM_PROPS: &str = "/custom-properties";
const REL_ATTACHED_TEMPLATE: &str = "/attachedTemplate";

/// Core properties that can name or describe people and their work.
const CORE_FIELDS: &[(&str, &str)] = &[
    ("creator", "Author: {}"),
    ("lastModifiedBy", "Last modified by: {}"),
    ("title", "Title: {}"),
    ("subject", "Subject: {}"),
    ("keywords", "Tags: {}"),
    ("description", "Comments: {}"),
    ("category", "Category: {}"),
    ("contentStatus", "Status: {}"),
    ("lastPrinted", "Last printed: {}"),
];
const APP_FIELDS: &[(&str, &str)] = &[("Company", "Company: {}"), ("Manager", "Manager: {}"), ("HyperlinkBase", "Hyperlink base: {}")];

/// Report every category (clean ones have no details).
pub fn inspect(doc: &Document) -> Vec<Finding> {
    let pkg = doc.to_package();
    CATEGORIES.iter().map(|&c| Finding { category: c, details: inspect_one(doc, &pkg, c) }).collect()
}

fn inspect_one(doc: &Document, pkg: &Package, c: Category) -> Vec<Detail> {
    let mut out = Vec::new();
    match c {
        Category::Review => {
            let n = doc.comments.items.len();
            if n > 0 {
                let who = names(doc.comments.items.iter().map(|c| c.author.as_str()));
                out.push(Detail::new("{} comment(s) by {}", &[&n, &who]));
            }
            let revs = review::revisions(doc, None);
            if !revs.is_empty() {
                let who = names(revs.iter().map(|r| r.author.as_str()));
                out.push(Detail::new("{} tracked change(s) by {}", &[&revs.len(), &who]));
            }
            if let Some(p) = rel_part(pkg, &doc.main_part, REL_PEOPLE) {
                let mut people = Vec::new();
                if let Some(x) = pkg.get_xml(&p) {
                    for e in x.root.elements() {
                        if let Some(a) = e.attr_local("author") {
                            people.push(a.to_string());
                        }
                    }
                }
                out.push(Detail::new("List of people who edited the document: {}", &[&if people.is_empty() { "-".into() } else { people.join(", ") }]));
            }
        }
        Category::Properties => {
            if let Some(x) = pkg.get_xml("docProps/core.xml") {
                for (name, label) in CORE_FIELDS {
                    if let Some(e) = x.root.elements().find(|e| e.local() == *name) {
                        let v = e.text();
                        if !v.trim().is_empty() {
                            out.push(Detail::new(label, &[&v.trim()]));
                        }
                    }
                }
            }
            if let Some(x) = pkg.get_xml("docProps/app.xml") {
                for (name, label) in APP_FIELDS {
                    if let Some(e) = x.root.elements().find(|e| e.local() == *name) {
                        let v = e.text();
                        if !v.trim().is_empty() {
                            out.push(Detail::new(label, &[&v.trim()]));
                        }
                    }
                }
            }
            if let Some(p) = rel_part(pkg, "", REL_CUSTOM_PROPS)
                && let Some(x) = pkg.get_xml(&p)
            {
                let names: Vec<String> = x.root.elements().filter_map(|e| e.attr("name")).map(String::from).collect();
                if !names.is_empty() {
                    out.push(Detail::new("Custom properties: {}", &[&names.join(", ")]));
                }
            }
            let rsids = pkg.parts.iter().filter(|p| is_xml(&p.name) && contains(&p.data, b"w:rsid")).count();
            if rsids > 0 {
                out.push(Detail::new("Revision ids that link this document to earlier versions (in {} part(s))", &[&rsids]));
            }
            if let Some(s) = settings_part(doc) {
                for r in pkg.rels(&s) {
                    if r.external && r.rel_type.ends_with(REL_ATTACHED_TEMPLATE) {
                        out.push(Detail::new("Template path: {}", &[&r.target]));
                    }
                    if r.external && r.rel_type.ends_with("/mailMergeSource") {
                        out.push(Detail::new("Mail merge data source: {}", &[&r.target]));
                    }
                }
            }
        }
        Category::CustomData => {
            let items = pkg.parts.iter().filter(|p| p.name.starts_with("customXml/") && p.name.contains("/item") && !p.name.contains("itemProps") && !p.name.contains("_rels")).count();
            if items > 0 {
                out.push(Detail::new("{} custom XML part(s)", &[&items]));
            }
            if let Some(s) = settings_part(doc)
                && let Some(x) = pkg.get_xml(&s)
                && let Some(v) = x.root.child("w:docVars")
            {
                let names: Vec<String> = v.elements().filter_map(|e| e.attr("w:name")).map(String::from).collect();
                if !names.is_empty() {
                    out.push(Detail::new("Document variables: {}", &[&names.join(", ")]));
                }
            }
        }
        Category::HiddenText => {
            let mut runs = 0;
            let mut sample = String::new();
            for part in story_parts(pkg, &doc.main_part) {
                if let Some(x) = pkg.get_xml(&part) {
                    walk_hidden(&x.root, &mut runs, &mut sample);
                }
            }
            if runs > 0 {
                let sample: String = sample.split_whitespace().collect::<Vec<_>>().join(" ");
                let short: String = sample.chars().take(60).collect();
                let ell = if short.chars().count() < sample.chars().count() { "…" } else { "" };
                out.push(Detail::new("{} piece(s) of hidden text: “{}{}”", &[&runs, &short, &ell]));
            }
        }
        Category::PictureData => {
            for p in &pkg.parts {
                let what = picture_metadata(&p.data);
                if !what.is_empty() {
                    let name = p.name.rsplit('/').next().unwrap_or(&p.name).to_string();
                    out.push(Detail { items: what, ..Detail::new("Picture {}: {}", &[&name]) });
                }
            }
        }
        Category::Macros => {
            if doc.has_macros() {
                out.push(Detail::new("The document contains macros (VBA project)", &[]));
            }
        }
    }
    out
}

/// A copy of the document without the chosen categories.
pub fn remove(doc: &Document, cats: &[Category]) -> Result<Document, String> {
    let mut d = doc.clone();
    if cats.contains(&Category::Review) {
        d.delete_all_comments();
        d.resolve_all(true);
    }
    let mut pkg = d.to_package();
    let main = d.main_part.clone();
    let settings = settings_part(&d);
    for &c in cats {
        match c {
            Category::Review => {
                if let Some(p) = rel_part(&pkg, &main, REL_PEOPLE) {
                    remove_part(&mut pkg, &p);
                }
            }
            Category::Properties => {
                edit_xml(&mut pkg, "docProps/core.xml", |root| {
                    root.children.retain(|n| !matches!(n, Node::Element(e) if CORE_FIELDS.iter().any(|(f, _)| *f == e.local()) && e.local() != "title"));
                    // An empty title keeps the element Word expects in some templates.
                    if let Some(t) = root.elements_mut().find(|e| e.local() == "title") {
                        t.children.clear();
                    }
                });
                edit_xml(&mut pkg, "docProps/app.xml", |root| {
                    root.children.retain(|n| !matches!(n, Node::Element(e) if APP_FIELDS.iter().any(|(f, _)| *f == e.local())));
                });
                if let Some(p) = rel_part(&pkg, "", REL_CUSTOM_PROPS) {
                    remove_part(&mut pkg, &p);
                }
                // Revision ids, everywhere they occur.
                let names: Vec<String> = pkg.parts.iter().filter(|p| is_xml(&p.name) && contains(&p.data, b"w:rsid")).map(|p| p.name.clone()).collect();
                for n in names {
                    edit_xml(&mut pkg, &n, strip_rsids);
                }
                if let Some(s) = &settings {
                    let rels = pkg.rels(s);
                    let gone: Vec<String> = rels.iter().filter(|r| r.external && (r.rel_type.ends_with(REL_ATTACHED_TEMPLATE) || r.rel_type.ends_with("/mailMergeSource"))).map(|r| r.id.clone()).collect();
                    let had_merge_source = rels.iter().any(|r| r.external && r.rel_type.ends_with("/mailMergeSource"));
                    remove_rels(&mut pkg, s, &gone);
                    edit_xml(&mut pkg, s, |root| {
                        root.remove_child("w:attachedTemplate");
                        if had_merge_source && let Some(mm) = root.child_mut("w:mailMerge") {
                            // The connection and data source point at a file: keep the rest of the setup.
                            mm.children.retain(|n| !matches!(n, Node::Element(e) if matches!(e.name.as_str(), "w:connectString" | "w:query" | "w:dataSource" | "w:headerSource" | "w:odso")));
                        }
                        // From now on, Word leaves names out when it saves this document.
                        root.set_child(Element::new("w:removePersonalInformation"), SETTINGS_ORDER);
                    });
                }
            }
            Category::CustomData => {
                let ids: Vec<String> = pkg.rels(&main).into_iter().filter(|r| r.rel_type.ends_with(REL_CUSTOM_XML)).map(|r| r.id).collect();
                remove_rels(&mut pkg, &main, &ids);
                let gone: Vec<String> = pkg.parts.iter().filter(|p| p.name.starts_with("customXml/")).map(|p| p.name.clone()).collect();
                for g in &gone {
                    pkg.remove(g);
                }
                drop_overrides(&mut pkg, &gone);
                if let Some(s) = &settings {
                    edit_xml(&mut pkg, s, |root| root.remove_child("w:docVars"));
                }
            }
            Category::HiddenText => {
                for part in story_parts(&pkg, &main) {
                    let has = pkg.get_xml(&part).is_some_and(|x| {
                        let (mut n, mut s) = (0, String::new());
                        walk_hidden(&x.root, &mut n, &mut s);
                        n > 0
                    });
                    if has {
                        edit_xml(&mut pkg, &part, remove_hidden);
                    }
                }
            }
            Category::PictureData => {
                let names: Vec<String> = pkg.parts.iter().filter(|p| !picture_metadata(&p.data).is_empty()).map(|p| p.name.clone()).collect();
                for n in names {
                    if let Some(bytes) = pkg.get(&n).map(strip_picture_metadata) {
                        pkg.set(&n, bytes);
                    }
                }
            }
            Category::Macros => {
                pkg.remove_macros(&main);
            }
        }
    }
    let mut out = Document::from_package(pkg)?;
    out.path = doc.path.clone();
    out.name_hint = doc.name_hint.clone();
    out.author = doc.author.clone();
    out.warnings = doc.warnings.clone();
    Ok(out)
}

// ----------------------------------------------------------------- package helpers

fn is_xml(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.ends_with(".xml") && !n.starts_with("customxml/")
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

fn names<'a>(it: impl Iterator<Item = &'a str>) -> String {
    let mut v: Vec<&str> = Vec::new();
    for a in it {
        let a = if a.trim().is_empty() { "?" } else { a.trim() };
        if !v.contains(&a) {
            v.push(a);
        }
    }
    v.join(", ")
}

fn settings_part(doc: &Document) -> Option<String> {
    doc.related_part(opc::REL_SETTINGS)
}

/// The part a relationship of `source` ("" = the package) points at.
fn rel_part(pkg: &Package, source: &str, type_suffix: &str) -> Option<String> {
    let rels = if source.is_empty() { package_rels(pkg) } else { pkg.rels(source) };
    rels.into_iter().find(|r| !r.external && r.rel_type.ends_with(type_suffix)).map(|r| if source.is_empty() { r.target.trim_start_matches('/').to_string() } else { Package::resolve_target(source, &r.target) })
}

fn package_rels(pkg: &Package) -> Vec<opc::Relationship> {
    let Some(x) = pkg.get_xml("_rels/.rels") else { return Vec::new() };
    x.root
        .elements()
        .filter(|e| e.local() == "Relationship")
        .map(|e| opc::Relationship {
            id: e.attr("Id").unwrap_or_default().into(),
            rel_type: e.attr("Type").unwrap_or_default().into(),
            target: e.attr("Target").unwrap_or_default().into(),
            external: e.attr("TargetMode") == Some("External"),
        })
        .collect()
}

/// The main document and the parts with its other text (headers, footers, notes).
fn story_parts(pkg: &Package, main: &str) -> Vec<String> {
    let mut v = vec![main.to_string()];
    for r in pkg.rels(main) {
        if !r.external && [opc::REL_HEADER, opc::REL_FOOTER, opc::REL_FOOTNOTES, opc::REL_ENDNOTES].contains(&r.rel_type.as_str()) {
            v.push(Package::resolve_target(main, &r.target));
        }
    }
    v
}

fn edit_xml(pkg: &mut Package, part: &str, f: impl FnOnce(&mut Element)) {
    let Some(x) = pkg.get_xml(part) else { return };
    let mut root = x.root;
    let before = root.clone();
    f(&mut root);
    if root != before {
        pkg.set(part, xml::serialize_document(&root, x.decl.as_deref()));
    }
}

fn remove_rels(pkg: &mut Package, source: &str, ids: &[String]) {
    if ids.is_empty() {
        return;
    }
    let path = Package::rels_path_for(source);
    edit_xml(pkg, &path, |root| root.children.retain(|n| !matches!(n, Node::Element(e) if e.attr("Id").is_some_and(|i| ids.iter().any(|x| x == i)))));
}

fn drop_overrides(pkg: &mut Package, gone: &[String]) {
    edit_xml(pkg, "[Content_Types].xml", |root| {
        root.children.retain(|n| match n {
            Node::Element(e) if e.local() == "Override" => {
                let pn = e.attr("PartName").unwrap_or_default().trim_start_matches('/');
                !gone.iter().any(|g| g.eq_ignore_ascii_case(pn))
            }
            _ => true,
        })
    });
}

/// Remove a part, its own relationships, every relationship pointing at it and its content type.
fn remove_part(pkg: &mut Package, part: &str) {
    let rels_files: Vec<String> = pkg.parts.iter().filter(|p| p.name.ends_with(".rels")).map(|p| p.name.clone()).collect();
    for rf in rels_files {
        // "word/_rels/document.xml.rels" belongs to "word/document.xml"; "_rels/.rels" to the package.
        let source = match rf.rsplit_once("_rels/") {
            Some((dir, file)) => format!("{dir}{}", file.trim_end_matches(".rels")),
            None => continue,
        };
        edit_xml(pkg, &rf, |root| {
            root.children.retain(|n| match n {
                Node::Element(e) if e.attr("TargetMode") != Some("External") => {
                    let t = e.attr("Target").unwrap_or_default();
                    let resolved = if source.is_empty() { t.trim_start_matches('/').to_string() } else { Package::resolve_target(&source, t) };
                    !resolved.eq_ignore_ascii_case(part)
                }
                _ => true,
            })
        });
    }
    let own = Package::rels_path_for(part);
    pkg.remove(part);
    pkg.remove(&own);
    drop_overrides(pkg, &[part.to_string()]);
}

// ----------------------------------------------------------------- XML clean-up

fn strip_rsids(e: &mut Element) {
    e.attrs.retain(|(k, _)| !k.starts_with("w:rsid"));
    e.children.retain(|n| !matches!(n, Node::Element(c) if c.name == "w:rsids" || c.name == "w:rsid"));
    for c in e.elements_mut() {
        strip_rsids(c);
    }
}

fn is_hidden_run(r: &Element) -> bool {
    if r.name != "w:r" {
        return false;
    }
    let hidden = r.child("w:rPr").and_then(|p| p.child("w:vanish")).is_some_and(|v| !matches!(v.attr("w:val"), Some("0" | "false" | "off")));
    // Field characters hold a field together: leave those runs alone.
    hidden && r.child("w:fldChar").is_none()
}

fn walk_hidden(e: &Element, runs: &mut usize, sample: &mut String) {
    for c in e.elements() {
        if is_hidden_run(c) {
            *runs += 1;
            if sample.chars().count() < 200 {
                sample.push_str(&c.text());
                sample.push(' ');
            }
        } else {
            walk_hidden(c, runs, sample);
        }
    }
}

fn remove_hidden(e: &mut Element) {
    e.children.retain(|n| !matches!(n, Node::Element(c) if is_hidden_run(c)));
    for c in e.elements_mut() {
        remove_hidden(c);
    }
}

// ----------------------------------------------------------------- picture metadata

/// What metadata a JPEG or PNG carries (empty for other data or clean pictures).
pub fn picture_metadata(b: &[u8]) -> Vec<Detail> {
    let mut out = Vec::new();
    if is_jpeg(b) {
        for (marker, data) in jpeg_segments(b) {
            match marker {
                0xE1 if data.starts_with(b"Exif\0\0") => {
                    let info = exif_info(&data[6..]);
                    // "Canon" + "Canon EOS 5D" → "Canon EOS 5D"; "Apple" + "iPhone 15" → "Apple iPhone 15".
                    let camera = match (&info.make, &info.model) {
                        (Some(a), Some(m)) if m.starts_with(a.as_str()) => m.clone(),
                        (Some(a), Some(m)) => format!("{a} {m}"),
                        (Some(a), None) => a.clone(),
                        (None, Some(m)) => m.clone(),
                        (None, None) => String::new(),
                    };
                    if !camera.is_empty() {
                        push_unique(&mut out, Detail::new("camera ({})", &[&camera]));
                    }
                    if info.gps {
                        push_unique(&mut out, Detail::new("GPS location", &[]));
                    }
                    if info.only_orientation {
                        continue;
                    }
                    push_unique(&mut out, Detail::new("EXIF data", &[]));
                }
                0xE1 => push_unique(&mut out, Detail::new("XMP data", &[])),
                0xED => push_unique(&mut out, Detail::new("IPTC data", &[])),
                0xFE => push_unique(&mut out, Detail::new("comment", &[])),
                m if is_droppable_app(m) => push_unique(&mut out, Detail::new("other metadata", &[])),
                _ => {}
            }
        }
    } else if is_png(b) {
        for (kind, _) in png_chunks(b) {
            match &kind {
                b"tEXt" | b"zTXt" | b"iTXt" => push_unique(&mut out, Detail::new("text data", &[])),
                b"eXIf" => push_unique(&mut out, Detail::new("EXIF data", &[])),
                b"tIME" => push_unique(&mut out, Detail::new("date", &[])),
                _ => {}
            }
        }
    }
    out
}

fn push_unique(v: &mut Vec<Detail>, s: Detail) {
    if !v.contains(&s) {
        v.push(s);
    }
}

/// The picture without its metadata (unchanged if it has none or isn't a JPEG/PNG).
pub fn strip_picture_metadata(b: &[u8]) -> Vec<u8> {
    if is_jpeg(b) {
        let mut out = vec![0xFF, 0xD8];
        let mut pos = 2;
        while let Some((marker, start, end)) = next_segment(b, pos) {
            if marker == 0xDA {
                // Start of scan: the compressed picture runs to the end.
                out.extend_from_slice(&b[start..]);
                return out;
            }
            let data = &b[start + 4..end];
            let keep = match marker {
                0xE1 if data.starts_with(b"Exif\0\0") => {
                    // Keep only the orientation, so the photo stays the right way up.
                    if let Some(o) = exif_info(&data[6..]).orientation.filter(|o| *o != 1) {
                        out.extend_from_slice(&orientation_segment(o));
                    }
                    false
                }
                0xE1 | 0xED | 0xFE => false,
                m => !is_droppable_app(m),
            };
            if keep {
                out.extend_from_slice(&b[start..end]);
            }
            pos = end;
        }
        // No scan found: not a picture we understand, leave it alone.
        return b.to_vec();
    }
    if is_png(b) {
        let mut out = b[..8].to_vec();
        let mut pos = 8;
        while pos + 12 <= b.len() {
            let len = u32::from_be_bytes([b[pos], b[pos + 1], b[pos + 2], b[pos + 3]]) as usize;
            let end = pos + 12 + len;
            if end > b.len() {
                return b.to_vec();
            }
            let kind = &b[pos + 4..pos + 8];
            if !matches!(kind, b"tEXt" | b"zTXt" | b"iTXt" | b"eXIf" | b"tIME") {
                out.extend_from_slice(&b[pos..end]);
            }
            pos = end;
        }
        return out;
    }
    b.to_vec()
}

fn is_jpeg(b: &[u8]) -> bool {
    b.len() > 4 && b[0] == 0xFF && b[1] == 0xD8
}

fn is_png(b: &[u8]) -> bool {
    b.starts_with(b"\x89PNG\r\n\x1a\n")
}

/// APPn segments that only carry metadata. JFIF (E0), ICC colour profiles (E2) and
/// Adobe's colour transform (EE) change how the picture looks, so they stay.
fn is_droppable_app(m: u8) -> bool {
    (0xE1..=0xEF).contains(&m) && !matches!(m, 0xE2 | 0xEE)
}

/// The segment at `pos`: (marker, start of the FF, end). Fill bytes are skipped.
fn next_segment(b: &[u8], mut pos: usize) -> Option<(u8, usize, usize)> {
    while pos + 1 < b.len() && b[pos] == 0xFF && b[pos + 1] == 0xFF {
        pos += 1;
    }
    if pos + 4 > b.len() || b[pos] != 0xFF {
        return None;
    }
    let marker = b[pos + 1];
    let len = u16::from_be_bytes([b[pos + 2], b[pos + 3]]) as usize;
    let end = pos + 2 + len;
    if len < 2 || end > b.len() {
        return None;
    }
    Some((marker, pos, end))
}

/// (marker, payload) of each segment before the picture data.
fn jpeg_segments(b: &[u8]) -> Vec<(u8, &[u8])> {
    let mut v = Vec::new();
    let mut pos = 2;
    while let Some((marker, start, end)) = next_segment(b, pos) {
        if marker == 0xDA {
            break;
        }
        v.push((marker, &b[start + 4..end]));
        pos = end;
    }
    v
}

fn png_chunks(b: &[u8]) -> Vec<([u8; 4], usize)> {
    let mut v = Vec::new();
    let mut pos = 8;
    while pos + 12 <= b.len() {
        let len = u32::from_be_bytes([b[pos], b[pos + 1], b[pos + 2], b[pos + 3]]) as usize;
        v.push(([b[pos + 4], b[pos + 5], b[pos + 6], b[pos + 7]], len));
        pos += 12 + len;
    }
    v
}

#[derive(Default)]
struct ExifInfo {
    make: Option<String>,
    model: Option<String>,
    gps: bool,
    orientation: Option<u16>,
    /// The first IFD holds nothing but the orientation (what we write ourselves).
    only_orientation: bool,
}

/// Read the first IFD of a TIFF/EXIF block.
fn exif_info(t: &[u8]) -> ExifInfo {
    let mut info = ExifInfo::default();
    if t.len() < 8 {
        return info;
    }
    let le = &t[..2] == b"II";
    let u16_at = |i: usize| -> Option<u16> { t.get(i..i + 2).map(|s| if le { u16::from_le_bytes([s[0], s[1]]) } else { u16::from_be_bytes([s[0], s[1]]) }) };
    let u32_at = |i: usize| -> Option<u32> { t.get(i..i + 4).map(|s| if le { u32::from_le_bytes([s[0], s[1], s[2], s[3]]) } else { u32::from_be_bytes([s[0], s[1], s[2], s[3]]) }) };
    let Some(ifd) = u32_at(4).map(|o| o as usize) else { return info };
    let Some(count) = u16_at(ifd) else { return info };
    let ascii = |count: u32, value_at: usize| -> Option<String> {
        let start = if count <= 4 { value_at } else { u32_at(value_at)? as usize };
        let s = t.get(start..start + count as usize)?;
        let s = String::from_utf8_lossy(s).trim_end_matches('\0').trim().to_string();
        (!s.is_empty()).then_some(s)
    };
    let mut tags = 0;
    for k in 0..count as usize {
        let e = ifd + 2 + k * 12;
        let (Some(tag), Some(n)) = (u16_at(e), u32_at(e + 4)) else { break };
        tags += 1;
        match tag {
            0x010F => info.make = ascii(n, e + 8),
            0x0110 => info.model = ascii(n, e + 8),
            0x0112 => info.orientation = u16_at(e + 8),
            0x8825 => info.gps = true,
            _ => {}
        }
    }
    info.only_orientation = tags == 1 && info.orientation.is_some();
    info
}

/// A minimal EXIF segment holding only an orientation.
fn orientation_segment(o: u16) -> Vec<u8> {
    let mut tiff = Vec::new();
    tiff.extend_from_slice(b"MM\0\x2A\0\0\0\x08"); // big-endian TIFF, first IFD at 8
    tiff.extend_from_slice(&1u16.to_be_bytes()); // one entry
    tiff.extend_from_slice(&0x0112u16.to_be_bytes()); // Orientation
    tiff.extend_from_slice(&3u16.to_be_bytes()); // SHORT
    tiff.extend_from_slice(&1u32.to_be_bytes()); // count
    tiff.extend_from_slice(&o.to_be_bytes());
    tiff.extend_from_slice(&[0, 0]);
    tiff.extend_from_slice(&0u32.to_be_bytes()); // no next IFD
    let mut seg = vec![0xFF, 0xE1];
    let len = (2 + 6 + tiff.len()) as u16;
    seg.extend_from_slice(&len.to_be_bytes());
    seg.extend_from_slice(b"Exif\0\0");
    seg.extend_from_slice(&tiff);
    seg
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tiny JPEG-shaped byte string: EXIF (camera, GPS, orientation 6), a comment,
    /// an ICC profile, then the "scan".
    fn sample_jpeg() -> Vec<u8> {
        let mut tiff = Vec::new();
        tiff.extend_from_slice(b"II\x2A\0\x08\0\0\0");
        let entries: u16 = 4;
        tiff.extend_from_slice(&entries.to_le_bytes());
        let data_at = 8 + 2 + 12 * entries as u32 + 4;
        let make = b"Canon\0";
        let model = b"Canon EOS 5D\0";
        let mut push = |tag: u16, typ: u16, n: u32, val: [u8; 4]| {
            tiff.extend_from_slice(&tag.to_le_bytes());
            tiff.extend_from_slice(&typ.to_le_bytes());
            tiff.extend_from_slice(&n.to_le_bytes());
            tiff.extend_from_slice(&val);
        };
        push(0x010F, 2, make.len() as u32, data_at.to_le_bytes());
        push(0x0110, 2, model.len() as u32, (data_at + make.len() as u32).to_le_bytes());
        push(0x0112, 3, 1, [6, 0, 0, 0]);
        push(0x8825, 4, 1, [0, 0, 0, 0]);
        tiff.extend_from_slice(&0u32.to_le_bytes());
        tiff.extend_from_slice(make);
        tiff.extend_from_slice(model);
        let seg = |m: u8, data: &[u8]| -> Vec<u8> {
            let mut s = vec![0xFF, m];
            s.extend_from_slice(&((data.len() + 2) as u16).to_be_bytes());
            s.extend_from_slice(data);
            s
        };
        let mut b = vec![0xFF, 0xD8];
        b.extend(seg(0xE0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0"));
        let mut exif = b"Exif\0\0".to_vec();
        exif.extend_from_slice(&tiff);
        b.extend(seg(0xE1, &exif));
        b.extend(seg(0xFE, b"taken at home"));
        b.extend(seg(0xE2, b"ICC_PROFILE\0fake"));
        b.extend(seg(0xDA, b"\0\x01"));
        b.extend_from_slice(&[1, 2, 3, 0xFF, 0xD9]);
        b
    }

    #[test]
    fn jpeg_metadata_found_and_stripped() {
        let j = sample_jpeg();
        let found: Vec<String> = picture_metadata(&j).iter().map(Detail::english).collect();
        assert!(found.contains(&"camera (Canon EOS 5D)".to_string()), "{found:?}");
        assert!(found.contains(&"GPS location".to_string()));
        assert!(found.contains(&"comment".to_string()));
        let clean = strip_picture_metadata(&j);
        // Orientation alone survives; that isn't reported as metadata.
        assert!(picture_metadata(&clean).is_empty(), "{:?}", picture_metadata(&clean));
        let segs = jpeg_segments(&clean);
        assert_eq!(exif_info(&segs.iter().find(|s| s.0 == 0xE1).unwrap().1[6..]).orientation, Some(6));
        assert!(segs.iter().any(|s| s.0 == 0xE2), "ICC profile kept");
        assert!(segs.iter().any(|s| s.0 == 0xE0), "JFIF kept");
        assert!(clean.ends_with(&[0xFF, 0xDA, 0, 4, 0, 1, 1, 2, 3, 0xFF, 0xD9]), "scan data untouched");
        assert_eq!(strip_picture_metadata(&clean), clean);
    }

    #[test]
    fn png_text_chunks_stripped() {
        let mut img = image::RgbImage::new(2, 2);
        img.put_pixel(0, 0, image::Rgb([200, 10, 10]));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        // Insert a tEXt chunk after IHDR (8 + 25 bytes).
        let text = b"Author\0Someone";
        let mut chunk = (text.len() as u32).to_be_bytes().to_vec();
        chunk.extend_from_slice(b"tEXt");
        chunk.extend_from_slice(text);
        chunk.extend_from_slice(&[0, 0, 0, 0]);
        let mut with = png[..33].to_vec();
        with.extend(chunk);
        with.extend_from_slice(&png[33..]);
        assert_eq!(picture_metadata(&with).iter().map(Detail::english).collect::<Vec<_>>(), vec!["text data".to_string()]);
        let clean = strip_picture_metadata(&with);
        assert_eq!(clean, png);
        assert!(image::load_from_memory(&clean).is_ok());
    }

    fn doc_with_everything() -> Document {
        let mut pkg = Document::new_blank().to_package();
        let main = String::from_utf8(pkg.get("word/document.xml").unwrap().to_vec()).unwrap();
        let body = r#"<w:body><w:p w:rsidR="00A1B2C3"><w:r><w:t xml:space="preserve">Visible text. </w:t></w:r><w:r><w:rPr><w:vanish/></w:rPr><w:t>Secret note</w:t></w:r></w:p>"#;
        pkg.set("word/document.xml", main.replacen("<w:body>", body, 1).into_bytes());
        let core = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Plan</dc:title><dc:creator>Alice Smith</dc:creator><cp:lastModifiedBy>Bob</cp:lastModifiedBy><cp:revision>4</cp:revision></cp:coreProperties>"#;
        pkg.set("docProps/core.xml", core.as_bytes().to_vec());
        pkg.set("word/media/photo.jpg", sample_jpeg());
        let mut d = Document::from_package(pkg).unwrap();
        let a = crate::edit::Pos::body(vec![0], 0);
        let b = crate::edit::Pos::body(vec![0], 7);
        d.author = "Carol".into();
        d.add_comment(&a, &b, "check this", "C");
        d
    }

    #[test]
    fn finds_and_removes_everything() {
        let d = doc_with_everything();
        let found = inspect(&d);
        let get = |c: Category| found.iter().find(|f| f.category == c).unwrap().details.iter().map(Detail::english).collect::<Vec<_>>();
        assert_eq!(get(Category::Review), vec!["1 comment(s) by Carol".to_string()]);
        let props = get(Category::Properties);
        assert!(props.contains(&"Author: Alice Smith".to_string()), "{props:?}");
        assert!(props.contains(&"Last modified by: Bob".to_string()));
        assert!(props.iter().any(|p| p.starts_with("Revision ids")));
        assert_eq!(get(Category::HiddenText), vec!["1 piece(s) of hidden text: “Secret note”".to_string()]);
        assert_eq!(get(Category::PictureData), vec!["Picture photo.jpg: camera (Canon EOS 5D), GPS location, EXIF data, comment".to_string()]);
        assert!(get(Category::Macros).is_empty());

        let clean = remove(&d, &CATEGORIES).unwrap();
        for f in inspect(&clean) {
            assert!(f.details.is_empty(), "{:?} still found: {:?}", f.category, f.details);
        }
        assert!(clean.plain_text().starts_with("Visible text."));
        assert!(!clean.plain_text().contains("Secret"));
        let pkg = clean.to_package();
        let core = String::from_utf8(pkg.get("docProps/core.xml").unwrap().to_vec()).unwrap();
        assert!(!core.contains("Alice") && !core.contains("Bob") && core.contains("<cp:revision>4</cp:revision>"), "{core}");
        let settings = String::from_utf8(pkg.get("word/settings.xml").unwrap().to_vec()).unwrap();
        assert!(settings.contains("<w:removePersonalInformation/>"));
        // Only the chosen categories go.
        let partial = remove(&d, &[Category::HiddenText]).unwrap();
        let left = inspect(&partial);
        assert!(!left.iter().find(|f| f.category == Category::Review).unwrap().details.is_empty());
        assert!(left.iter().find(|f| f.category == Category::HiddenText).unwrap().details.is_empty());
    }
}
