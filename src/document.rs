//! A loaded DOCX: package + parsed main document, styles, numbering, theme.

use crate::convert;
use crate::model::{self, Block, Paragraph};
use crate::opc::{self, Package};
use crate::props::{Numbering, Resolver, SectionProps, Settings, Styles, Theme, ThemeCtx};
use crate::xml::{self, Element, Node};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct HeaderFooter {
    pub part: String,
    pub shell: Element,
    pub decl: Option<String>,
    pub blocks: Vec<Block>,
    pub dirty: bool,
}

/// One footnote or endnote. Separator notes (`w:type` set) are kept raw.
#[derive(Clone, Debug)]
pub struct Note {
    pub id: String,
    pub blocks: Vec<Block>,
    /// The whole `w:footnote`/`w:endnote` element for special notes (separators),
    /// or the element's shell (attributes only) for normal ones.
    pub shell: Element,
    pub special: bool,
}

/// The footnotes or endnotes part.
#[derive(Clone, Debug, Default)]
pub struct Notes {
    pub part: Option<String>,
    pub root: Option<Element>,
    pub decl: Option<String>,
    pub notes: Vec<Note>,
    pub dirty: bool,
}

impl Notes {
    fn parse(part: String, doc: xml::Document) -> Notes {
        let mut root = doc.root;
        let mut notes = Vec::new();
        for e in root.elements() {
            if !matches!(e.local(), "footnote" | "endnote") {
                continue;
            }
            let special = e.attr("w:type").is_some_and(|t| t != "normal");
            let mut shell = e.clone();
            if !special {
                shell.children.clear();
            }
            notes.push(Note { id: e.attr("w:id").unwrap_or("").to_string(), blocks: if special { Vec::new() } else { model::parse_blocks(e) }, shell, special });
        }
        root.children.retain(|n| !matches!(n, Node::Element(e) if matches!(e.local(), "footnote" | "endnote")));
        Notes { part: Some(part), root: Some(root), decl: doc.decl, notes, dirty: false }
    }

    pub fn get(&self, id: &str) -> Option<&Note> {
        self.notes.iter().find(|n| n.id == id && !n.special)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Note> {
        self.notes.iter_mut().find(|n| n.id == id && !n.special)
    }

    fn to_xml(&self) -> Element {
        let mut root = self.root.clone().unwrap_or_else(|| Element::new("w:footnotes"));
        for n in &self.notes {
            if n.special {
                root.children.push(Node::Element(n.shell.clone()));
            } else {
                let mut e = n.shell.clone();
                model::blocks_to_xml(&n.blocks, &mut e);
                if e.children.is_empty() {
                    e.children.push(Node::Element(Element::new("w:p")));
                }
                root.children.push(Node::Element(e));
            }
        }
        root
    }
}

/// One comment (`w:comment`).
#[derive(Clone, Debug)]
pub struct Comment {
    pub id: String,
    pub author: String,
    pub initials: String,
    pub date: String,
    pub blocks: Vec<Block>,
    /// The element's attributes (kept as written).
    pub shell: Element,
}

impl Comment {
    /// The comment's text (paragraphs joined by newlines).
    pub fn text(&self) -> String {
        self.blocks.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.plain_text().replace('\u{FFFC}', "")) } else { None }).collect::<Vec<_>>().join("\n")
    }
}

/// The comments part.
#[derive(Clone, Debug, Default)]
pub struct Comments {
    pub part: Option<String>,
    pub root: Option<Element>,
    pub decl: Option<String>,
    pub items: Vec<Comment>,
    pub dirty: bool,
}

impl Comments {
    fn parse(part: String, doc: xml::Document) -> Comments {
        let mut root = doc.root;
        let items = root
            .children_named("w:comment")
            .map(|e| {
                let mut shell = e.clone();
                shell.children.clear();
                Comment {
                    id: e.attr("w:id").unwrap_or("").to_string(),
                    author: e.attr("w:author").unwrap_or("").to_string(),
                    initials: e.attr("w:initials").unwrap_or("").to_string(),
                    date: e.attr("w:date").unwrap_or("").to_string(),
                    blocks: model::parse_blocks(e),
                    shell,
                }
            })
            .collect();
        root.children.retain(|n| !matches!(n, Node::Element(e) if e.name == "w:comment"));
        Comments { part: Some(part), root: Some(root), decl: doc.decl, items, dirty: false }
    }

    pub fn to_xml(&self) -> Element {
        let mut root = self.root.clone().unwrap_or_else(|| Element::new("w:comments"));
        for c in &self.items {
            let mut e = c.shell.clone();
            model::blocks_to_xml(&c.blocks, &mut e);
            if e.children.is_empty() {
                e.children.push(Node::Element(Element::new("w:p")));
            }
            root.children.push(Node::Element(e));
        }
        root
    }
}

#[derive(Clone)]
pub struct Document {
    pub package: Package,
    pub main_part: String,
    pub decl: Option<String>,
    /// w:document with its attributes and non-body children (e.g. w:background); body is regenerated.
    pub shell: Element,
    pub body: Vec<Block>,
    pub final_sectpr: Element,
    pub styles: Styles,
    pub numbering: Numbering,
    pub numbering_dirty: bool,
    pub theme: Theme,
    pub settings: Settings,
    /// (source part, rId) → target part path or URL.
    pub rel_targets: HashMap<(String, String), (String, bool)>,
    /// rId (in main part) → header/footer.
    pub header_footers: HashMap<String, HeaderFooter>,
    pub images: HashMap<String, Arc<Vec<u8>>>,
    pub footnotes: Notes,
    pub endnotes: Notes,
    pub comments: Comments,
    /// Author recorded on tracked changes and comments.
    pub author: String,
    /// Next free annotation id (`w:id` of revisions, comments, bookmarks); 0 = not computed yet.
    pub next_id: u32,
    pub path: Option<PathBuf>,
    /// Name to show (and suggest when saving) for a document that has no path
    /// yet, e.g. one imported from a .doc.
    pub name_hint: Option<String>,
    pub warnings: Vec<String>,
}

/// The current UTC time as `YYYY-MM-DDThh:mm:ssZ`.
pub fn now_iso() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

impl Document {
    /// Open a Word document (.docx, .docm, .dotx, .dotm).
    pub fn open(path: &std::path::Path) -> Result<Document, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("Cannot open {}: {}", path.display(), e))?;
        let ext = path.extension().and_then(|e| e.to_str());
        match convert::detect(&bytes, ext) {
            convert::Format::Docx => {}
            convert::Format::Encrypted => {
                return Err("This document is password-protected. Remove the password in Word (File ▸ Info ▸ Protect Document) and open it again.".into());
            }
            f if f.convertible() => {
                return Err(format!("{} is a {}, not a Word document; it has to be converted first (Document::import does that with LibreOffice).", path.display(), f.describe()));
            }
            f => return Err(format!("{} is a {}, not a Word document.", path.display(), f.describe())),
        }
        let mut d = Self::from_package(Package::from_bytes(bytes)?)?;
        d.path = Some(path.to_path_buf());
        Ok(d)
    }

    /// Open any supported document. Word files open directly; .doc, .odt, .rtf,
    /// .html and .txt are converted through LibreOffice into an untitled .docx
    /// (the original is never overwritten). Returns the format it came from.
    pub fn import(path: &std::path::Path) -> Result<(Document, convert::Format), String> {
        let head = {
            use std::io::Read;
            let mut buf = vec![0u8; 64 * 1024];
            let mut f = std::fs::File::open(path).map_err(|e| format!("Cannot open {}: {}", path.display(), e))?;
            let n = f.read(&mut buf).map_err(|e| e.to_string())?;
            buf.truncate(n);
            buf
        };
        let format = convert::detect(&head, path.extension().and_then(|e| e.to_str()));
        if !format.convertible() {
            return Self::open(path).map(|d| (d, format));
        }
        let docx = convert::to_docx(path)?;
        let mut d = Self::from_package(Package::from_bytes(docx)?)?;
        d.name_hint = path.file_stem().map(|s| s.to_string_lossy().to_string());
        Ok((d, format))
    }

    pub fn new_blank() -> Document {
        let pkg = crate::template::blank_package();
        Self::from_package(pkg).expect("built-in template must parse")
    }

    pub fn from_package(package: Package) -> Result<Document, String> {
        let main_part = package.main_document_path().unwrap_or_else(|| "word/document.xml".to_string());
        let doc = package.get_xml(&main_part).ok_or_else(|| format!("Missing or invalid main document part '{}'", main_part))?;
        let mut shell = doc.root.clone();
        let body_el = shell.child("w:body").cloned().unwrap_or_else(|| Element::new("w:body"));
        // Keep everything except the body in the shell; body is re-inserted on save.
        shell.children.retain(|n| !matches!(n, Node::Element(e) if e.name == "w:body"));

        let mut body = Vec::new();
        let mut final_sectpr = None;
        for e in body_el.elements() {
            if e.name == "w:sectPr" {
                final_sectpr = Some(e.clone());
            } else {
                body.push(model::parse_block(e));
            }
        }

        let mut rel_targets = HashMap::new();
        let mut warnings = Vec::new();
        let rels = package.rels(&main_part);
        let mut styles = Styles::default();
        let mut numbering = Numbering::default();
        let mut theme = Theme::default();
        let mut settings = Settings::default();
        let mut header_footers = HashMap::new();
        let mut images = HashMap::new();
        let mut footnotes = Notes::default();
        let mut comments = Comments::default();
        let mut endnotes = Notes::default();

        let load_rels = |part: &str, rels: &[opc::Relationship], rel_targets: &mut HashMap<(String, String), (String, bool)>| {
            for r in rels {
                let t = if r.external { r.target.clone() } else { Package::resolve_target(part, &r.target) };
                rel_targets.insert((part.to_string(), r.id.clone()), (t, r.external));
            }
        };
        load_rels(&main_part, &rels, &mut rel_targets);

        for r in &rels {
            if r.external {
                continue;
            }
            let target = Package::resolve_target(&main_part, &r.target);
            let t = r.rel_type.rsplit('/').next().unwrap_or("");
            match t {
                "styles" => match package.get_xml(&target) {
                    Some(x) => styles = Styles::parse(&x.root),
                    None => warnings.push("styles part missing or invalid".into()),
                },
                "numbering" => {
                    if let Some(x) = package.get_xml(&target) {
                        numbering = Numbering::parse(&x.root);
                    }
                }
                "theme" => {
                    if let Some(x) = package.get_xml(&target) {
                        theme = Theme::parse(&x.root);
                    }
                }
                "settings" => {
                    if let Some(x) = package.get_xml(&target) {
                        settings = Settings::parse(&x.root);
                    }
                }
                "comments" => {
                    if let Some(x) = package.get_xml(&target) {
                        comments = Comments::parse(target.clone(), x);
                        let crels = package.rels(&target);
                        load_rels(&target, &crels, &mut rel_targets);
                    }
                }
                "footnotes" | "endnotes" => {
                    if let Some(x) = package.get_xml(&target) {
                        let n = Notes::parse(target.clone(), x);
                        let nrels = package.rels(&target);
                        load_rels(&target, &nrels, &mut rel_targets);
                        for hr in &nrels {
                            if hr.rel_type == opc::REL_IMAGE && !hr.external {
                                let p = Package::resolve_target(&target, &hr.target);
                                if let Some(b) = package.get_shared(&p) {
                                    images.insert(p, b);
                                }
                            }
                        }
                        if t == "footnotes" {
                            footnotes = n;
                        } else {
                            endnotes = n;
                        }
                    }
                }
                "header" | "footer" => {
                    if let Some(x) = package.get_xml(&target) {
                        let mut sh = x.root.clone();
                        let blocks = model::parse_blocks(&sh);
                        sh.children.clear();
                        let hrels = package.rels(&target);
                        load_rels(&target, &hrels, &mut rel_targets);
                        for hr in &hrels {
                            if hr.rel_type == opc::REL_IMAGE && !hr.external {
                                let p = Package::resolve_target(&target, &hr.target);
                                if let Some(b) = package.get_shared(&p) {
                                    images.insert(p, b);
                                }
                            }
                        }
                        header_footers.insert(
                            r.id.clone(),
                            HeaderFooter { part: target.clone(), shell: sh, decl: x.decl, blocks, dirty: false },
                        );
                    }
                }
                "image" => {
                    if let Some(b) = package.get_shared(&target) {
                        images.insert(target.clone(), b);
                    }
                }
                _ => {}
            }
        }
        if theme.minor_latin.is_empty() {
            theme = Theme::parse(&xml::parse_str(crate::template::THEME_XML).unwrap().root);
        }

        Ok(Document {
            package,
            main_part,
            decl: doc.decl,
            shell,
            body,
            final_sectpr: final_sectpr.unwrap_or_else(|| xml::parse_str(crate::template::DEFAULT_SECTPR).unwrap().root),
            styles,
            numbering,
            numbering_dirty: false,
            theme,
            settings,
            rel_targets,
            header_footers,
            images,
            footnotes,
            endnotes,
            comments,
            author: "Author".into(),
            next_id: 0,
            path: None,
            name_hint: None,
            warnings,
        })
    }

    pub fn resolver(&self) -> Resolver<'_> {
        Resolver { styles: &self.styles, numbering: &self.numbering, tc: ThemeCtx { theme: &self.theme, settings: &self.settings } }
    }

    pub fn theme_ctx(&self) -> ThemeCtx<'_> {
        ThemeCtx { theme: &self.theme, settings: &self.settings }
    }

    pub fn image_for(&self, source_part: &str, rid: &str) -> Option<(String, Arc<Vec<u8>>)> {
        let (t, ext) = self.rel_targets.get(&(source_part.to_string(), rid.to_string()))?;
        if *ext {
            return None;
        }
        self.images.get(t).map(|b| (t.clone(), b.clone()))
    }

    /// The part (or URL) relationship `rid` of `source_part` points to.
    pub fn rel_target(&self, source_part: &str, rid: &str) -> Option<String> {
        if let Some((t, _)) = self.rel_targets.get(&(source_part.to_string(), rid.to_string())) {
            return Some(t.clone());
        }
        let part = if source_part.is_empty() { self.main_part.clone() } else { source_part.to_string() };
        self.package.rels(&part).into_iter().find(|r| r.id == rid).map(|r| if r.external { r.target } else { Package::resolve_target(&part, &r.target) })
    }

    pub fn hyperlink_target(&self, source_part: &str, rid: &str) -> Option<String> {
        self.rel_targets.get(&(source_part.to_string(), rid.to_string())).map(|(t, _)| t.clone())
    }

    /// Serialize the model back into the package and return it.
    pub fn to_package(&self) -> Package {
        let mut pkg = self.package.clone();
        let mut root = self.shell.clone();
        let mut body = Element::new("w:body");
        model::blocks_to_xml(&self.body, &mut body);
        // Body must not end with a table (the format requires a final paragraph).
        if !matches!(self.body.last(), Some(Block::Paragraph(_))) {
            body.children.push(Node::Element(Element::new("w:p")));
        }
        body.children.push(Node::Element(self.final_sectpr.clone()));
        // Insert body after w:background if present, else first.
        let idx = root.children.iter().position(|n| matches!(n, Node::Element(e) if e.name == "w:background")).map(|i| i + 1).unwrap_or(0);
        root.children.insert(idx, Node::Element(body));
        pkg.set(&self.main_part, xml::serialize_document(&root, self.decl.as_deref()));

        for hf in self.header_footers.values() {
            if hf.dirty {
                let mut r = hf.shell.clone();
                model::blocks_to_xml(&hf.blocks, &mut r);
                if r.children.is_empty() {
                    r.children.push(Node::Element(Element::new("w:p")));
                }
                pkg.set(&hf.part, xml::serialize_document(&r, hf.decl.as_deref()));
            }
        }
        for notes in [&self.footnotes, &self.endnotes] {
            if notes.dirty
                && let Some(part) = &notes.part
            {
                pkg.set(part, xml::serialize_document(&notes.to_xml(), notes.decl.as_deref()));
            }
        }
        if self.comments.dirty
            && let Some(part) = &self.comments.part
        {
            pkg.set(part, xml::serialize_document(&self.comments.to_xml(), self.comments.decl.as_deref()));
            crate::review::prune_comment_extensions(&mut pkg, &self.main_part, &self.comments);
        }
        if self.numbering_dirty {
            if let Some(root) = &self.numbering.root {
                let path = self.numbering_part().unwrap_or_else(|| "word/numbering.xml".to_string());
                pkg.set(&path, xml::serialize_document(root, None));
            }
        }
        for (path, bytes) in &self.images {
            if pkg.get(path).is_none() {
                pkg.set(path, bytes.to_vec());
            }
        }
        pkg
    }

    pub fn save_as(&mut self, path: &std::path::Path) -> Result<(), String> {
        let mut pkg = self.to_package();
        // The extension decides the package kind: a template opened and saved as
        // .docx must stop declaring itself a template, or Word refuses to open it.
        if let Some(kind) = path.extension().and_then(|e| e.to_str()).and_then(convert::Kind::from_ext) {
            pkg.set_override_content_type(&self.main_part, kind.content_type());
            if !kind.allows_macros() {
                pkg.remove_macros(&self.main_part);
            }
        }
        pkg.save(path)?;
        self.package = pkg;
        for hf in self.header_footers.values_mut() {
            hf.dirty = false;
        }
        self.numbering_dirty = false;
        self.footnotes.dirty = false;
        self.comments.dirty = false;
        self.endnotes.dirty = false;
        self.path = Some(path.to_path_buf());
        Ok(())
    }

    fn numbering_part(&self) -> Option<String> {
        self.package
            .rels(&self.main_part)
            .into_iter()
            .find(|r| r.rel_type == opc::REL_NUMBERING)
            .map(|r| Package::resolve_target(&self.main_part, &r.target))
    }

    /// Ensure a numbering part exists and add a new list definition.
    /// Returns the new numId.
    pub fn add_list(&mut self, bullet: bool) -> String {
        if self.numbering.root.is_none() || self.numbering_part().is_none() {
            let path = "word/numbering.xml";
            let root = xml::parse_str(crate::template::NUMBERING_XML).unwrap().root;
            self.package.set(path, xml::serialize_document(&root, None));
            self.package.ensure_override_content_type(path, "application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml");
            let main = self.main_part.clone();
            let rid = self.package.add_rel(&main, opc::REL_NUMBERING, "numbering.xml", false);
            self.rel_targets.insert((main, rid), (path.to_string(), false));
            self.numbering = Numbering::parse(&root);
        }
        let root = self.numbering.root.as_mut().unwrap();
        let next_abs = root
            .children_named("w:abstractNum")
            .filter_map(|a| a.attr("w:abstractNumId").and_then(|v| v.parse::<i32>().ok()))
            .max()
            .unwrap_or(-1)
            + 1;
        let next_num = root.children_named("w:num").filter_map(|a| a.attr("w:numId").and_then(|v| v.parse::<i32>().ok())).max().unwrap_or(0) + 1;
        let abs_xml = if bullet { crate::template::bullet_abstract(next_abs) } else { crate::template::decimal_abstract(next_abs) };
        let mut abs = xml::parse_str(&abs_xml).unwrap().root;
        abs.remove_attr("xmlns:w");
        // abstractNum elements must precede num elements.
        let idx = root.children.iter().position(|n| matches!(n, Node::Element(e) if e.name == "w:num" || e.name == "w:numIdMacAtCleanup")).unwrap_or(root.children.len());
        root.children.insert(idx, Node::Element(abs));
        let num = Element::new("w:num")
            .with_attr("w:numId", next_num.to_string())
            .with_child(Element::new("w:abstractNumId").with_attr("w:val", next_abs.to_string()));
        let idx = root.children.iter().position(|n| matches!(n, Node::Element(e) if e.name == "w:numIdMacAtCleanup")).unwrap_or(root.children.len());
        root.children.insert(idx, Node::Element(num));
        let root = root.clone();
        self.numbering = Numbering::parse(&root);
        self.numbering_dirty = true;
        next_num.to_string()
    }

    /// A notes part parsed from XML (used when creating one).
    pub(crate) fn notes_from(part: String, doc: xml::Document) -> Notes {
        Notes::parse(part, doc)
    }

    /// A fresh annotation id, unique among the document's revisions, comments and bookmarks.
    pub fn new_id(&mut self) -> u32 {
        if self.next_id == 0 {
            let mut max = 0u32;
            let mut scan = |bytes: &[u8]| {
                let needle = b" w:id=\"";
                let mut i = 0;
                while let Some(k) = bytes[i..].windows(needle.len()).position(|w| w == needle) {
                    let start = i + k + needle.len();
                    let digits: String = bytes[start..].iter().take_while(|b| b.is_ascii_digit()).map(|&b| b as char).collect();
                    if let Ok(v) = digits.parse::<u32>() {
                        max = max.max(v);
                    }
                    i = start;
                }
            };
            let mut body = Element::new("w:body");
            model::blocks_to_xml(&self.body, &mut body);
            scan(body.to_xml().as_bytes());
            for p in self.package.parts.iter().filter(|p| p.name.starts_with("word/") && p.name.ends_with(".xml")) {
                scan(&p.data);
            }
            self.next_id = max + 1;
        }
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// A `w:ins`/`w:del` (or other revision) element for the current author and time.
    pub fn revision(&mut self, name: &str) -> Element {
        let id = self.new_id();
        Element::new(name).with_attr("w:id", id.to_string()).with_attr("w:author", self.author.as_str()).with_attr("w:date", now_iso())
    }

    /// Path of the part the main document links to with relationship type `rel`.
    pub fn related_part(&self, rel: &str) -> Option<String> {
        self.package.rels(&self.main_part).into_iter().find(|r| r.rel_type == rel && !r.external).map(|r| Package::resolve_target(&self.main_part, &r.target))
    }

    /// The XML root of a related part (`opc::REL_STYLES`, `REL_SETTINGS`, `REL_THEME`), or the
    /// built-in template's copy when the document has none.
    pub fn aux_root(&self, rel: &str) -> Element {
        if let Some(x) = self.related_part(rel).and_then(|p| self.package.get_xml(&p)) {
            return x.root;
        }
        let src = match rel {
            opc::REL_STYLES => crate::template::STYLES_XML,
            opc::REL_THEME => crate::template::THEME_XML,
            _ => crate::template::SETTINGS_XML,
        };
        xml::parse_str(src).unwrap().root
    }

    /// Write a styles, settings or theme part (creating it if the document has none)
    /// and re-parse the model it feeds.
    pub fn set_aux_root(&mut self, rel: &str, root: &Element) {
        let path = match self.related_part(rel) {
            Some(p) => p,
            None => {
                let (path, target, ct) = match rel {
                    opc::REL_STYLES => ("word/styles.xml", "styles.xml", "application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"),
                    opc::REL_THEME => ("word/theme/theme1.xml", "theme/theme1.xml", "application/vnd.openxmlformats-officedocument.theme+xml"),
                    _ => ("word/settings.xml", "settings.xml", "application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"),
                };
                self.package.ensure_override_content_type(path, ct);
                let main = self.main_part.clone();
                let rid = self.package.add_rel(&main, rel, target, false);
                self.rel_targets.insert((main, rid), (path.to_string(), false));
                path.to_string()
            }
        };
        let decl = self.package.get_xml(&path).and_then(|d| d.decl);
        self.package.set(&path, xml::serialize_document(root, decl.as_deref()));
        self.reparse_aux();
    }

    /// Bytes of the styles, settings and theme parts, for undo.
    pub fn aux_state(&self) -> Vec<(String, Arc<Vec<u8>>)> {
        let mut v: Vec<(String, Arc<Vec<u8>>)> = [opc::REL_STYLES, opc::REL_SETTINGS, opc::REL_THEME]
            .iter()
            .filter_map(|r| self.related_part(r))
            .filter_map(|p| self.package.get_shared(&p).map(|b| (p, b)))
            .collect();
        // Citation sources live in a custom XML part.
        v.extend(self.package.parts.iter().filter(|p| p.name.starts_with("customXml/item") && !p.name.contains("Props")).map(|p| (p.name.clone(), p.data.clone())));
        v
    }

    /// Put back parts saved by [`aux_state`](Self::aux_state); re-parses only when something changed.
    pub fn restore_aux(&mut self, state: &[(String, Arc<Vec<u8>>)]) {
        let mut changed = false;
        for (path, bytes) in state {
            let same = self.package.get_shared(path).is_some_and(|b| Arc::ptr_eq(&b, bytes) || *b == **bytes);
            if !same {
                self.package.set(path, bytes.to_vec());
                changed = true;
            }
        }
        if changed {
            self.reparse_aux();
        }
    }

    /// Rebuild `styles`, `settings` and `theme` from the package.
    pub fn reparse_aux(&mut self) {
        if let Some(x) = self.related_part(opc::REL_STYLES).and_then(|p| self.package.get_xml(&p)) {
            self.styles = Styles::parse(&x.root);
        }
        if let Some(x) = self.related_part(opc::REL_SETTINGS).and_then(|p| self.package.get_xml(&p)) {
            self.settings = Settings::parse(&x.root);
        }
        let theme = self.related_part(opc::REL_THEME).and_then(|p| self.package.get_xml(&p)).map(|x| Theme::parse(&x.root));
        self.theme = match theme {
            Some(t) if !t.minor_latin.is_empty() => t,
            _ => Theme::parse(&xml::parse_str(crate::template::THEME_XML).unwrap().root),
        };
    }

    /// Add an image part referenced from the main document; returns rId.
    pub fn add_image(&mut self, bytes: Vec<u8>, ext: &str) -> String {
        let main = self.main_part.clone();
        self.add_image_to(&main, bytes, ext)
    }

    /// Add an image part referenced from `part` (the main document, a header...); returns rId.
    pub fn add_image_to(&mut self, part: &str, bytes: Vec<u8>, ext: &str) -> String {
        let ext = ext.to_ascii_lowercase();
        let ct = match ext.as_str() {
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "gif" => "image/gif",
            "bmp" => "image/bmp",
            "tif" | "tiff" => "image/tiff",
            _ => "application/octet-stream",
        };
        let path = self.package.unique_part_name("word/media", "image", &ext);
        self.package.set(&path, bytes.clone());
        self.package.ensure_default_content_type(&ext, ct);
        let target = path.trim_start_matches("word/").to_string();
        let rid = self.package.add_rel(part, opc::REL_IMAGE, &target, false);
        self.rel_targets.insert((part.to_string(), rid.clone()), (path.clone(), false));
        self.images.insert(path, Arc::new(bytes));
        rid
    }

    /// All section property blocks in body order with the index of the block that ends each section.
    pub fn sections(&self) -> Vec<(usize, SectionProps)> {
        let tc = self.theme_ctx();
        let mut out = Vec::new();
        for (i, b) in self.body.iter().enumerate() {
            if let Block::Paragraph(p) = b {
                if let Some(sp) = p.ppr.as_ref().and_then(|pp| pp.child("w:sectPr")) {
                    out.push((i, SectionProps::parse(sp, &tc)));
                }
            }
        }
        out.push((usize::MAX, SectionProps::parse(&self.final_sectpr, &tc)));
        out
    }

    /// Mutable access to the sectPr governing body block `idx`.
    pub fn sectpr_for_block_mut(&mut self, idx: usize) -> &mut Element {
        let mut target: Option<usize> = None;
        for (i, b) in self.body.iter().enumerate().skip(idx) {
            if let Block::Paragraph(p) = b {
                if p.ppr.as_ref().and_then(|pp| pp.child("w:sectPr")).is_some() {
                    target = Some(i);
                    break;
                }
            }
        }
        match target {
            Some(i) => match &mut self.body[i] {
                Block::Paragraph(p) => p.ppr.as_mut().unwrap().child_mut("w:sectPr").unwrap(),
                _ => unreachable!(),
            },
            None => &mut self.final_sectpr,
        }
    }

    pub fn ensure_nonempty(&mut self) {
        if self.body.is_empty() {
            self.body.push(Block::Paragraph(Paragraph::new()));
        }
    }

    /// A `wp:docPr` id for a new drawing. Ids must be unique across the whole
    /// document (Word reports "unreadable content" otherwise), so this looks at the
    /// body, headers and footers being edited and at every part as last loaded or
    /// saved (which covers drawings we don't model, e.g. inside mc:AlternateContent).
    pub fn next_drawing_id(&self) -> u32 {
        let mut max = crate::wordart::max_docpr_id(&self.body);
        for hf in self.header_footers.values() {
            max = max.max(crate::wordart::max_docpr_id(&hf.blocks));
        }
        let needle = b"docPr id=\"";
        for part in self.package.parts.iter().filter(|p| p.name.starts_with("word/") && p.name.ends_with(".xml")) {
            let d = &part.data;
            let mut i = 0;
            while let Some(k) = d[i..].windows(needle.len()).position(|w| w == needle) {
                let start = i + k + needle.len();
                let digits: String = d[start..].iter().take_while(|b| b.is_ascii_digit()).map(|&b| b as char).collect();
                if let Ok(v) = digits.parse::<u32>() {
                    max = max.max(v);
                }
                i = start;
            }
        }
        max.saturating_add(1)
    }

    /// Does the package carry a VBA project?
    pub fn has_macros(&self) -> bool {
        self.package.rels(&self.main_part).iter().any(|r| r.rel_type.ends_with("/vbaProject"))
    }

    pub fn title(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
            .or_else(|| self.name_hint.clone())
            .unwrap_or_else(|| "Document1".to_string())
    }

    pub fn plain_text(&self) -> String {
        let mut s = String::new();
        fn rec(blocks: &[Block], s: &mut String) {
            for b in blocks {
                match b {
                    Block::Paragraph(p) => {
                        // Pictures and shapes are U+FFFC placeholders in the editing
                        // text (they take up a caret position); plain text leaves them out.
                        s.extend(p.plain_text().chars().filter(|c| *c != '\u{FFFC}'));
                        s.push('\n');
                    }
                    Block::Table(t) => {
                        for r in t.rows() {
                            for c in r.cells() {
                                rec(&c.blocks, s);
                            }
                        }
                    }
                    Block::Sdt { content, .. } => rec(content, s),
                    Block::Other(_) => {}
                }
            }
        }
        rec(&self.body, &mut s);
        s
    }

    pub fn word_count(&self) -> usize {
        self.plain_text().split_whitespace().filter(|w| w.chars().any(|c| c.is_alphanumeric())).count()
    }
}
