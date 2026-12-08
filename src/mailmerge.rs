//! Mail merge: recipient lists (CSV/TSV text, Excel workbooks, a table in a Word document),
//! the merge fields Word uses (MERGEFIELD, ADDRESSBLOCK, GREETINGLINE and the Rules: IF,
//! ASK, FILLIN, MERGEREC, MERGESEQ, NEXT, NEXTIF, SET, SKIPIF), the `w:mailMerge` settings,
//! and the merge itself (one copy of the document per recipient, or a directory, or label
//! sheets that take several recipients each).

use crate::document::Document;
use crate::model::{self, Block};
use crate::opc;
use crate::props::{PPR_ORDER, SETTINGS_ORDER};
use crate::references::{field_arg, field_switch};
use crate::xml::{self, Element, Node};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const REL_MAIL_MERGE_SOURCE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/mailMergeSource";

// ---------------------------------------------------------------------------
// Recipients

/// A recipient list: a header row and the records.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recipients {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    /// Ticked in Edit Recipient List (only these are merged).
    pub included: Vec<bool>,
    /// The file it came from.
    pub source: Option<PathBuf>,
}

impl Recipients {
    pub fn new(headers: Vec<String>, rows: Vec<Vec<String>>) -> Recipients {
        let n = rows.len();
        let w = headers.len();
        let rows = rows.into_iter().map(|mut r| {
            r.resize(w, String::new());
            r
        }).collect();
        Recipients { headers, rows, included: vec![true; n], source: None }
    }

    /// Read a recipient list: `.csv`, `.tsv`, `.txt` (delimiter detected), `.xlsx` (first
    /// sheet) or `.docx` (its first table). The first row holds the field names.
    pub fn load(path: &Path) -> Result<Recipients, String> {
        let ext = path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).unwrap_or_default();
        let mut r = match ext.as_str() {
            "xlsx" | "xlsm" => {
                let bytes = std::fs::read(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
                read_xlsx(&bytes)?
            }
            "docx" | "docm" | "dotx" => {
                let doc = Document::open(path)?;
                read_word_table(&doc).ok_or_else(|| "That document has no table to take the recipients from.".to_string())?
            }
            _ => {
                let bytes = std::fs::read(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
                let text = String::from_utf8(bytes.clone()).unwrap_or_else(|_| bytes.iter().map(|&b| b as char).collect());
                parse_delimited(&text)
            }
        };
        if r.headers.is_empty() {
            return Err("The list is empty: the first row should name the fields (First Name, Last Name…).".into());
        }
        r.source = Some(path.to_path_buf());
        Ok(r)
    }

    /// The list as CSV (UTF-8 with a byte order mark, so spreadsheets read accents right).
    pub fn to_csv(&self) -> String {
        let cell = |s: &str| if s.contains([',', '"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
        let mut out = String::from("\u{FEFF}");
        out.push_str(&self.headers.iter().map(|h| cell(h)).collect::<Vec<_>>().join(","));
        out.push_str("\r\n");
        for r in &self.rows {
            out.push_str(&r.iter().map(|c| cell(c)).collect::<Vec<_>>().join(","));
            out.push_str("\r\n");
        }
        out
    }

    /// The column of a field name (case and spacing ignored).
    pub fn column(&self, name: &str) -> Option<usize> {
        let key = norm(name);
        self.headers.iter().position(|h| norm(h) == key)
    }

    pub fn value(&self, row: usize, name: &str) -> Option<&str> {
        let c = self.column(name)?;
        self.rows.get(row).and_then(|r| r.get(c)).map(String::as_str)
    }

    /// The included records, in list order.
    pub fn included_rows(&self) -> Vec<usize> {
        (0..self.rows.len()).filter(|&i| self.included.get(i).copied().unwrap_or(true)).collect()
    }
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

/// CSV / TSV / semicolon-separated text with quoted cells.
pub fn parse_delimited(text: &str) -> Recipients {
    let text = text.trim_start_matches('\u{FEFF}');
    let first = text.lines().next().unwrap_or("");
    let delim = [',', '\t', ';', '|'].into_iter().max_by_key(|d| first.matches(*d).count()).unwrap_or(',');
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    cell.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                cell.push(c);
            }
        } else if c == '"' && cell.is_empty() {
            quoted = true;
        } else if c == delim {
            row.push(std::mem::take(&mut cell));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut cell));
            if row.iter().any(|c| !c.is_empty()) {
                rows.push(std::mem::take(&mut row));
            } else {
                row.clear();
            }
        } else {
            cell.push(c);
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        if row.iter().any(|c| !c.is_empty()) {
            rows.push(row);
        }
    }
    if rows.is_empty() {
        return Recipients::default();
    }
    let headers: Vec<String> = rows.remove(0).into_iter().map(|h| h.trim().to_string()).collect();
    Recipients::new(headers, rows)
}

/// The first worksheet of an .xlsx workbook.
fn read_xlsx(bytes: &[u8]) -> Result<Recipients, String> {
    let pkg = opc::Package::from_bytes(bytes.to_vec()).map_err(|e| format!("Not a readable Excel workbook: {e}"))?;
    let wb_path = pkg.main_document_path().unwrap_or_else(|| "xl/workbook.xml".into());
    let wb = pkg.get_xml(&wb_path).ok_or("The workbook part is missing.")?;
    let sheet = wb.root.find_local("sheet").ok_or("The workbook has no sheets.")?;
    let rid = sheet.attr_local("id").unwrap_or_default().to_string();
    let target = pkg.rels(&wb_path).into_iter().find(|r| r.id == rid).map(|r| opc::Package::resolve_target(&wb_path, &r.target)).unwrap_or_else(|| "xl/worksheets/sheet1.xml".into());
    let shared: Vec<String> = pkg
        .rels(&wb_path)
        .into_iter()
        .find(|r| r.rel_type.ends_with("/sharedStrings"))
        .and_then(|r| pkg.get_xml(&opc::Package::resolve_target(&wb_path, &r.target)))
        .map(|x| x.root.elements().filter(|e| e.local() == "si").map(|si| {
            let mut ts = Vec::new();
            si.find_all_local("t", &mut ts);
            ts.iter().map(|t| t.text()).collect::<String>()
        }).collect())
        .unwrap_or_default();
    let ws = pkg.get_xml(&target).ok_or("The first worksheet is missing.")?;
    let data = ws.root.find_local("sheetData").ok_or("The first worksheet has no data.")?;
    let mut grid: Vec<Vec<String>> = Vec::new();
    for row in data.elements().filter(|e| e.local() == "row") {
        let mut cells: Vec<String> = Vec::new();
        for c in row.elements().filter(|e| e.local() == "c") {
            // Column from the cell reference ("C7" → 2), so gaps stay gaps.
            let col = c.attr("r").map(|r| r.chars().take_while(|ch| ch.is_ascii_alphabetic()).fold(0usize, |a, ch| a * 26 + (ch.to_ascii_uppercase() as usize - 'A' as usize + 1))).filter(|n| *n > 0).map(|n| n - 1).unwrap_or(cells.len());
            let v = c.child_local("v").map(|v| v.text()).unwrap_or_default();
            let text = match c.attr("t") {
                Some("s") => v.trim().parse::<usize>().ok().and_then(|i| shared.get(i).cloned()).unwrap_or_default(),
                Some("inlineStr") => {
                    let mut ts = Vec::new();
                    c.find_all_local("t", &mut ts);
                    ts.iter().map(|t| t.text()).collect()
                }
                Some("b") => if v.trim() == "1" { "TRUE".into() } else { "FALSE".into() },
                _ => {
                    // Numbers: whole numbers without ".0".
                    match v.trim().parse::<f64>() {
                        Ok(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{}", f as i64),
                        _ => v,
                    }
                }
            };
            if cells.len() <= col {
                cells.resize(col + 1, String::new());
            }
            cells[col] = text;
        }
        if cells.iter().any(|c| !c.trim().is_empty()) {
            grid.push(cells);
        }
    }
    if grid.is_empty() {
        return Ok(Recipients::default());
    }
    let headers: Vec<String> = grid.remove(0).into_iter().map(|h| h.trim().to_string()).collect();
    Ok(Recipients::new(headers, grid))
}

/// The first table of a Word document (Word can use one as a data source).
fn read_word_table(doc: &Document) -> Option<Recipients> {
    let t = doc.body.iter().find_map(|b| if let Block::Table(t) = b { Some(t) } else { None })?;
    let mut grid: Vec<Vec<String>> = t.rows().map(|r| r.cells.iter().filter_map(|c| match c {
        model::CellItem::Cell(c) => Some(c.blocks.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.plain_text()) } else { None }).collect::<Vec<_>>().join("\n").trim().to_string()),
        _ => None,
    }).collect()).collect();
    if grid.is_empty() {
        return None;
    }
    let headers = grid.remove(0);
    Some(Recipients::new(headers, grid))
}

// ---------------------------------------------------------------------------
// Address fields (Match Fields)

/// Word's standard address fields, used by Address Block, Greeting Line and `MERGEFIELD \m`.
pub const ADDRESS_FIELDS: &[&str] = &[
    "Unique Identifier", "Courtesy Title", "First Name", "Middle Name", "Last Name", "Suffix", "Nickname", "Job Title", "Company",
    "Address 1", "Address 2", "City", "State", "Postal Code", "Country or Region", "Business Phone", "Business Fax", "Home Phone",
    "Home Fax", "E-mail Address", "Web Page", "Spouse/Partner First Name", "Spouse/Partner Last Name",
];

/// Other names a column may have for each standard field (compared without case/spaces).
fn synonyms(field: &str) -> &'static [&'static str] {
    match field {
        "Unique Identifier" => &["id", "uniqueid", "recordid"],
        "Courtesy Title" => &["title", "salutation", "mrmrs", "prefix"],
        "First Name" => &["firstname", "first", "givenname", "forename", "name1"],
        "Middle Name" => &["middlename", "middle", "middleinitial"],
        "Last Name" => &["lastname", "last", "surname", "familyname", "name2"],
        "Suffix" => &["suffix"],
        "Nickname" => &["nickname"],
        "Job Title" => &["jobtitle", "position", "role"],
        "Company" => &["company", "companyname", "organization", "organisation", "business"],
        "Address 1" => &["address1", "address", "street", "streetaddress", "addressline1", "address1line"],
        "Address 2" => &["address2", "addressline2", "street2"],
        "City" => &["city", "town", "locality"],
        "State" => &["state", "province", "region", "county", "stateprovince"],
        "Postal Code" => &["postalcode", "zip", "zipcode", "postcode", "postal"],
        "Country or Region" => &["countryorregion", "country", "countryregion", "nation"],
        "Business Phone" => &["businessphone", "workphone", "phone", "telephone"],
        "Business Fax" => &["businessfax", "fax"],
        "Home Phone" => &["homephone", "mobile", "mobilephone", "cell"],
        "Home Fax" => &["homefax"],
        "E-mail Address" => &["emailaddress", "email", "mail", "e-mail"],
        "Web Page" => &["webpage", "website", "url", "web"],
        "Spouse/Partner First Name" => &["spousefirstname", "partnerfirstname"],
        "Spouse/Partner Last Name" => &["spouselastname", "partnerlastname"],
        _ => &[],
    }
}

/// Standard field → column, matched by name (Match Fields fills in the rest).
pub fn auto_map(headers: &[String]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for f in ADDRESS_FIELDS {
        let hit = headers.iter().find(|h| norm(h) == norm(f)).or_else(|| headers.iter().find(|h| synonyms(f).iter().any(|s| norm(h) == norm(s))));
        if let Some(h) = hit {
            out.push((f.to_string(), h.clone()));
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Settings: w:mailMerge

/// Start Mail Merge's document types, with their `w:mainDocumentType` values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MainType {
    Letters,
    Email,
    Envelopes,
    Labels,
    Directory,
}

impl MainType {
    pub const ALL: [MainType; 5] = [MainType::Letters, MainType::Email, MainType::Envelopes, MainType::Labels, MainType::Directory];
    pub fn xml(self) -> &'static str {
        match self {
            MainType::Letters => "formLetters",
            MainType::Email => "email",
            MainType::Envelopes => "envelopes",
            MainType::Labels => "mailingLabels",
            MainType::Directory => "catalog",
        }
    }
    pub fn from_xml(s: &str) -> Option<MainType> {
        MainType::ALL.into_iter().find(|t| t.xml() == s)
    }
    pub fn label(self) -> &'static str {
        match self {
            MainType::Letters => "Letters",
            MainType::Email => "E-mail Messages",
            MainType::Envelopes => "Envelopes…",
            MainType::Labels => "Labels…",
            MainType::Directory => "Directory",
        }
    }
}

/// What a document's settings say about its mail merge.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MergeSettings {
    pub kind: Option<MainType>,
    pub source: Option<PathBuf>,
    /// Standard address field → column of the source.
    pub mapping: Vec<(String, String)>,
}

fn settings_part(doc: &Document) -> Option<String> {
    doc.related_part(opc::REL_SETTINGS)
}

/// `file:///C:/x.csv` / `file:///home/x.csv` / a plain path → a path.
fn path_from_target(t: &str) -> PathBuf {
    let t = t.strip_prefix("file:///").map(|r| if r.as_bytes().get(1) == Some(&b':') { r.to_string() } else { format!("/{r}") }).unwrap_or_else(|| t.to_string());
    let mut out = String::new();
    let b = t.as_bytes();
    let mut i = 0;
    // Percent-decoding (spaces are %20 in URIs).
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() && let Ok(v) = u8::from_str_radix(&t[i + 1..i + 3], 16) {
            out.push(v as char);
            i += 3;
            continue;
        }
        out.push(b[i] as char);
        i += 1;
    }
    PathBuf::from(String::from_utf8(out.chars().map(|c| c as u8).collect()).unwrap_or(out))
}

/// A UNC/network location (`\\host\share`, `//host/share`) or a URL rather than a local file.
pub fn is_network_path(p: &Path) -> bool {
    let s = p.to_string_lossy();
    s.starts_with("\\\\") || (cfg!(windows) && s.starts_with("//")) || (s.contains("://") && !s.starts_with("file:///"))
}

fn file_uri(p: &Path) -> String {
    let s = p.display().to_string().replace('\\', "/");
    let enc: String = s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"/-_.~:".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    if enc.starts_with('/') { format!("file://{enc}") } else { format!("file:///{enc}") }
}

impl Document {
    pub fn merge_settings(&self) -> MergeSettings {
        let st = self.aux_root(opc::REL_SETTINGS);
        let Some(mm) = st.child("w:mailMerge") else { return MergeSettings::default() };
        let kind = mm.child("w:mainDocumentType").and_then(|e| e.attr("w:val")).and_then(MainType::from_xml);
        let rid = mm.child("w:dataSource").and_then(|e| e.attr("r:id")).map(str::to_string);
        let mut source = None;
        if let (Some(rid), Some(part)) = (rid, settings_part(self)) {
            source = self.package.rels(&part).into_iter().find(|r| r.id == rid).map(|r| path_from_target(&r.target));
        }
        if source.is_none() {
            source = mm.child("w:query").and_then(|e| e.attr("w:val")).and_then(|q| {
                let rest = q.split_once(" FROM ").map(|x| x.1)?.trim();
                Some(PathBuf::from(rest.trim_matches(['`', '[', ']', '\'', '"'])))
            }).filter(|p| p.extension().is_some());
        }
        let mut mapping = Vec::new();
        if let Some(odso) = mm.child("w:odso") {
            for fm in odso.children_named("w:fieldMapData") {
                let name = fm.child("w:name").and_then(|e| e.attr("w:val"));
                let mapped = fm.child("w:mappedName").and_then(|e| e.attr("w:val"));
                if let (Some(n), Some(m)) = (name, mapped)
                    && fm.child("w:type").and_then(|e| e.attr("w:val")) == Some("dbColumn")
                {
                    mapping.push((m.to_string(), n.to_string()));
                }
            }
        }
        MergeSettings { kind, source, mapping }
    }

    /// Write `w:mailMerge` (and the link to the data source); `kind: None` removes it
    /// (Start Mail Merge ▸ Normal Word Document).
    pub fn set_merge_settings(&mut self, ms: &MergeSettings, recipients: Option<&Recipients>) {
        let mut st = self.aux_root(opc::REL_SETTINGS);
        st.remove_child("w:mailMerge");
        // Make sure the settings part exists, then drop old source links.
        if settings_part(self).is_none() {
            self.set_aux_root(opc::REL_SETTINGS, &st);
        }
        let part = settings_part(self).unwrap_or_else(|| "word/settings.xml".into());
        let rels_path = opc::Package::rels_path_for(&part);
        if let Some(mut rels) = self.package.get_xml(&rels_path).map(|d| d.root) {
            let before = rels.children.len();
            rels.children.retain(|n| !matches!(n, Node::Element(e) if e.attr("Type") == Some(REL_MAIL_MERGE_SOURCE)));
            if rels.children.len() != before {
                if rels.elements().next().is_none() {
                    self.package.remove(&rels_path);
                } else {
                    self.package.set(&rels_path, xml::serialize_document(&rels, None));
                }
            }
        }
        if let Some(kind) = ms.kind {
            let mut mm = Element::new("w:mailMerge");
            mm.children.push(Node::Element(Element::new("w:mainDocumentType").with_attr("w:val", kind.xml())));
            if let Some(src) = &ms.source {
                let ext = src.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).unwrap_or_default();
                let text = !matches!(ext.as_str(), "xlsx" | "xlsm" | "docx" | "docm" | "dotx");
                let rid = self.package.add_rel(&part, REL_MAIL_MERGE_SOURCE, &file_uri(src), true);
                mm.children.push(Node::Element(Element::new("w:linkToQuery")));
                mm.children.push(Node::Element(Element::new("w:dataType").with_attr("w:val", if text { "textFile" } else { "native" })));
                mm.children.push(Node::Element(Element::new("w:connectString").with_attr("w:val", "")));
                mm.children.push(Node::Element(Element::new("w:query").with_attr("w:val", format!("SELECT * FROM {}", src.display()))));
                mm.children.push(Node::Element(Element::new("w:dataSource").with_attr("r:id", &rid)));
                let mut odso = Element::new("w:odso");
                odso.children.push(Node::Element(Element::new("w:udl").with_attr("w:val", "")));
                odso.children.push(Node::Element(Element::new("w:table").with_attr("w:val", "")));
                let src_rid = self.package.add_rel(&part, REL_MAIL_MERGE_SOURCE, &file_uri(src), true);
                odso.children.push(Node::Element(Element::new("w:src").with_attr("r:id", &src_rid)));
                if text {
                    odso.children.push(Node::Element(Element::new("w:colDelim").with_attr("w:val", "44")));
                }
                odso.children.push(Node::Element(Element::new("w:fHdr")));
                for f in ADDRESS_FIELDS {
                    let mut fm = Element::new("w:fieldMapData");
                    match ms.mapping.iter().find(|(s, _)| s == f) {
                        Some((_, col)) => {
                            fm.children.push(Node::Element(Element::new("w:type").with_attr("w:val", "dbColumn")));
                            fm.children.push(Node::Element(Element::new("w:name").with_attr("w:val", col.as_str())));
                            fm.children.push(Node::Element(Element::new("w:mappedName").with_attr("w:val", *f)));
                            let idx = recipients.and_then(|r| r.column(col)).unwrap_or(0);
                            fm.children.push(Node::Element(Element::new("w:column").with_attr("w:val", idx.to_string())));
                            fm.children.push(Node::Element(Element::new("w:lid").with_attr("w:val", "en-US")));
                        }
                        None => {
                            fm.children.push(Node::Element(Element::new("w:column").with_attr("w:val", "0")));
                            fm.children.push(Node::Element(Element::new("w:lid").with_attr("w:val", "en-US")));
                        }
                    }
                    odso.children.push(Node::Element(fm));
                }
                mm.children.push(Node::Element(Element::new("w:viewMergedData")));
                mm.children.push(Node::Element(odso));
            }
            if st.attr("xmlns:r").is_none() {
                st.set_attr("xmlns:r", "http://schemas.openxmlformats.org/officeDocument/2006/relationships");
            }
            st.set_child(mm, SETTINGS_ORDER);
        }
        self.set_aux_root(opc::REL_SETTINGS, &st);
    }

    /// The merge field names used in the body (for Check for Errors and Match Fields).
    pub fn merge_field_names(&self) -> Vec<String> {
        let mut out = Vec::new();
        for b in &self.body {
            let mut e = model::block_to_xml(b);
            let mut instrs = Vec::new();
            collect_instrs(&mut e, &mut instrs);
            for i in instrs {
                if keyword(&i) == "MERGEFIELD" {
                    let n = field_arg(&i);
                    if !n.is_empty() && !out.contains(&n) {
                        out.push(n);
                    }
                }
            }
        }
        out
    }
}

fn collect_instrs(e: &mut Element, out: &mut Vec<String>) {
    let mut cur: Vec<String> = Vec::new();
    fn walk(e: &Element, cur: &mut Vec<String>, out: &mut Vec<String>) {
        for c in e.elements() {
            match c.name.as_str() {
                "w:fldChar" => match c.attr("w:fldCharType") {
                    Some("begin") => cur.push(String::new()),
                    Some("separate") | Some("end") => {
                        if let Some(s) = cur.pop() {
                            if !s.trim().is_empty() {
                                out.push(s.trim().to_string());
                            }
                            if c.attr("w:fldCharType") == Some("separate") {
                                cur.push("\u{1}".into());
                            }
                        }
                    }
                    _ => {}
                },
                "w:instrText" => {
                    if let Some(s) = cur.last_mut()
                        && !s.starts_with('\u{1}')
                    {
                        s.push_str(&c.text());
                    }
                }
                "w:fldSimple" => {
                    out.push(c.attr("w:instr").unwrap_or("").trim().to_string());
                    walk(c, cur, out);
                }
                _ => walk(c, cur, out),
            }
        }
    }
    walk(e, &mut cur, out);
    out.retain(|s| !s.starts_with('\u{1}'));
}

fn keyword(instr: &str) -> String {
    instr.split_whitespace().next().unwrap_or("").to_ascii_uppercase()
}

// ---------------------------------------------------------------------------
// Field codes for the Mailings tab

/// `MERGEFIELD` instruction for a column (names with spaces are quoted).
pub fn mergefield_instr(name: &str) -> String {
    if name.contains(char::is_whitespace) { format!("MERGEFIELD \"{name}\"") } else { format!("MERGEFIELD {name}") }
}

/// What a merge field shows before merging: «Name».
pub fn placeholder(instr: &str) -> String {
    match keyword(instr).as_str() {
        "MERGEFIELD" => format!("«{}»", field_arg(instr)),
        "ADDRESSBLOCK" => "«AddressBlock»".into(),
        "GREETINGLINE" => "«GreetingLine»".into(),
        "NEXT" => "«Next Record»".into(),
        "NEXTIF" => "«Next Record If…»".into(),
        "SKIPIF" => "«Skip Record If…»".into(),
        "MERGEREC" => "«Merge Record #»".into(),
        "MERGESEQ" => "«Merge Sequence #»".into(),
        _ => String::new(),
    }
}

/// Address Block options: name format index (see `NAME_FORMATS`), company, country.
pub const NAME_FORMATS: &[(&str, &str)] = &[
    ("Joshua Randall Jr.", "<<_TITLE0_ >><<_FIRST0_>><< _LAST0_>><< _SUFFIX0_>>"),
    ("Joshua", "<<_FIRST0_>>"),
    ("Mr. Randall", "<<_TITLE0_ >><<_LAST0_>>"),
    ("Mr. Joshua Randall Jr.", "<<_TITLE0_ >><<_FIRST0_>><< _LAST0_>><< _SUFFIX0_>>"),
    ("Joshua Q. Randall Jr.", "<<_FIRST0_>><< _MIDDLE0_>><< _LAST0_>><< _SUFFIX0_>>"),
    ("Mr. Joshua Q. Randall Jr.", "<<_TITLE0_ >><<_FIRST0_>><< _MIDDLE0_>><< _LAST0_>><< _SUFFIX0_>>"),
];

pub fn addressblock_instr(name_format: usize, company: bool, country: bool) -> String {
    let name = NAME_FORMATS.get(name_format).map(|f| f.1).unwrap_or(NAME_FORMATS[0].1);
    let company_part = if company { "<<_COMPANY_\r>>" } else { "" };
    let country_part = if country { "<<\r_COUNTRY_>>" } else { "" };
    format!(
        "ADDRESSBLOCK \\f \"{name}\r{company_part}<<_STREET1_\r>><<_STREET2_\r>><<_CITY_>><<, _STATE_>><< _POSTAL_>>{country_part}\" \\l 1033 \\c {} \\e \"\"{}",
        if company { 2 } else { 0 },
        if country { " \\d" } else { "" }
    )
}

/// Greeting Line: salutation ("Dear"), name format, punctuation, and the line for
/// recipients without a name.
pub fn greetingline_instr(salutation: &str, name_format: usize, punct: &str, invalid: &str) -> String {
    let name = ["<<_TITLE0_ >><<_LAST0_>>", "<<_FIRST0_>>", "<<_TITLE0_ >><<_FIRST0_>><< _LAST0_>>", "<<_FIRST0_>><< _LAST0_>>", "<<_NICK0_>>"].get(name_format).copied().unwrap_or("<<_TITLE0_ >><<_LAST0_>>");
    let before = if salutation.is_empty() { String::new() } else { format!("<<_BEFORE_ {salutation} >>") };
    format!("GREETINGLINE \\f \"{before}{name}<<_AFTER_ {punct}>>\" \\l 1033 \\e \"{invalid}\"")
}

// ---------------------------------------------------------------------------
// Evaluating fields

/// One merge pass: which record each field reads, and what Rules changed.
pub struct Merger<'a> {
    pub src: &'a Recipients,
    pub mapping: &'a [(String, String)],
    /// The records to merge, in order (indices into `src.rows`).
    pub order: Vec<usize>,
    /// Position in `order` of the current record.
    pub cur: usize,
    /// Merged documents so far (MERGESEQ).
    pub seq: usize,
    pub vars: HashMap<String, String>,
    pub skip: bool,
    /// Problems found (fields the list doesn't have).
    pub errors: Vec<String>,
}

impl<'a> Merger<'a> {
    pub fn new(src: &'a Recipients, mapping: &'a [(String, String)], order: Vec<usize>) -> Merger<'a> {
        Merger { src, mapping, order, cur: 0, seq: 1, vars: HashMap::new(), skip: false, errors: Vec::new() }
    }

    fn row(&self) -> Option<usize> {
        self.order.get(self.cur).copied()
    }

    /// A column of the current record ("" past the end of the list).
    fn column(&mut self, name: &str) -> String {
        let Some(row) = self.row() else { return String::new() };
        match self.src.value(row, name) {
            Some(v) => v.to_string(),
            None => {
                let e = format!("The recipient list has no field “{name}”.");
                if !self.errors.contains(&e) {
                    self.errors.push(e);
                }
                String::new()
            }
        }
    }

    /// A standard address field through Match Fields (or a column of that name).
    fn address(&self, field: &str) -> String {
        let Some(row) = self.row() else { return String::new() };
        let col = self.mapping.iter().find(|(s, _)| s == field).map(|(_, c)| c.as_str()).unwrap_or(field);
        self.src.value(row, col).unwrap_or("").to_string()
    }

    fn token(&self, t: &str) -> String {
        let f = match t {
            "TITLE0" => "Courtesy Title",
            "FIRST0" => "First Name",
            "MIDDLE0" => "Middle Name",
            "LAST0" => "Last Name",
            "SUFFIX0" => "Suffix",
            "NICK0" => "Nickname",
            "COMPANY" => "Company",
            "STREET1" => "Address 1",
            "STREET2" => "Address 2",
            "CITY" => "City",
            "STATE" => "State",
            "POSTAL" => "Postal Code",
            "COUNTRY" => "Country or Region",
            "JOBTITLE" => "Job Title",
            _ => return String::new(),
        };
        self.address(f)
    }

    /// Expand an Address Block / Greeting Line format: `<<…_TOKEN_…>>` groups show only
    /// when their field has a value. Returns (text, any name field had a value).
    fn format(&self, fmt: &str, drop: &[&str]) -> (String, bool) {
        let fmt = fmt.replace("\\r", "\n").replace('\r', "\n");
        let mut out = String::new();
        let mut named = false;
        let mut rest = fmt.as_str();
        while let Some(i) = rest.find("<<") {
            out.push_str(&rest[..i]);
            let Some(j) = rest[i..].find(">>") else { break };
            let group = &rest[i + 2..i + j];
            rest = &rest[i + j + 2..];
            let Some(a) = group.find('_') else { continue };
            let Some(b) = group[a + 1..].find('_') else { continue };
            let tok = &group[a + 1..a + 1 + b];
            let (pre, post) = (&group[..a], &group[a + b + 2..]);
            if tok == "BEFORE" || tok == "AFTER" {
                let lit = format!("{pre}{post}");
                out.push_str(lit.strip_prefix(' ').unwrap_or(&lit));
                continue;
            }
            let v = if drop.contains(&tok) { String::new() } else { self.token(tok) };
            if !v.trim().is_empty() {
                if matches!(tok, "TITLE0" | "FIRST0" | "MIDDLE0" | "LAST0" | "SUFFIX0" | "NICK0") {
                    named = true;
                }
                out.push_str(pre);
                out.push_str(v.trim());
                out.push_str(post);
            }
        }
        out.push_str(rest);
        // No empty lines.
        let lines: Vec<&str> = out.split('\n').map(str::trim_end).filter(|l| !l.trim().is_empty()).collect();
        (lines.join("\n"), named)
    }

    /// The text a field shows for the current record; `None` leaves the field as it is
    /// (PAGE, DATE and other non-merge fields).
    pub fn eval(&mut self, instr: &str) -> Option<String> {
        let kw = keyword(instr);
        let v = match kw.as_str() {
            "MERGEFIELD" => {
                let name = field_arg(instr);
                let mapped = instr.contains("\\m");
                let mut v = if mapped { self.address(&name) } else { self.column(&name) };
                if !v.is_empty() {
                    if let Some(b) = field_switch(instr, "\\b") {
                        v = format!("{b}{v}");
                    }
                    if let Some(f) = field_switch(instr, "\\f") {
                        v.push_str(&f);
                    }
                }
                v
            }
            "ADDRESSBLOCK" => {
                let fmt = field_switch(instr, "\\f").unwrap_or_else(addressblock_fmt_default);
                let mut drop = Vec::new();
                if field_switch(instr, "\\c").as_deref() == Some("0") {
                    drop.push("COMPANY");
                }
                let excluded = field_switch(instr, "\\e").unwrap_or_default();
                if !instr.contains("\\d") || (!excluded.is_empty() && self.token("COUNTRY").eq_ignore_ascii_case(&excluded)) {
                    drop.push("COUNTRY");
                }
                self.format(&fmt, &drop).0
            }
            "GREETINGLINE" => {
                let fmt = field_switch(instr, "\\f").unwrap_or_else(|| "<<_BEFORE_ Dear >><<_FIRST0_>><<_AFTER_ ,>>".into());
                let (text, named) = self.format(&fmt, &[]);
                if named { text } else { field_switch(instr, "\\e").unwrap_or_else(|| "Dear Sir or Madam,".into()) }
            }
            "MERGEREC" => self.row().map(|r| (r + 1).to_string()).unwrap_or_default(),
            "MERGESEQ" => self.seq.to_string(),
            "NEXT" => {
                self.cur += 1;
                String::new()
            }
            "NEXTIF" => {
                if condition(&args(instr)) {
                    self.cur += 1;
                }
                String::new()
            }
            "SKIPIF" => {
                if condition(&args(instr)) {
                    self.skip = true;
                }
                String::new()
            }
            "IF" => {
                let a = args(instr);
                let (cond, rest) = match a.get(1).map(String::as_str) {
                    Some("=" | "<>" | "<" | ">" | "<=" | ">=") if a.len() >= 3 => (condition(&a[..3]), &a[3..]),
                    _ => (a.first().is_some_and(|x| !x.trim().is_empty() && x.trim() != "0"), a.get(1..).unwrap_or(&[])),
                };
                let pick = if cond { rest.first() } else { rest.get(1) };
                pick.cloned().unwrap_or_default()
            }
            "FILLIN" => field_switch(instr, "\\d").unwrap_or_default(),
            "ASK" => {
                let name = field_arg(instr);
                let d = field_switch(instr, "\\d").unwrap_or_default();
                self.vars.insert(name.to_ascii_lowercase(), d);
                String::new()
            }
            "SET" => {
                let a = args(instr);
                if let (Some(n), Some(v)) = (a.first(), a.get(1)) {
                    self.vars.insert(n.to_ascii_lowercase(), v.clone());
                }
                String::new()
            }
            "REF" => return self.vars.get(&field_arg(instr).to_ascii_lowercase()).cloned(),
            _ => {
                // A bare bookmark name set by ASK/SET: { Name }.
                return self.vars.get(&instr.trim().to_ascii_lowercase()).cloned();
            }
        };
        Some(apply_case(instr, v))
    }
}

fn addressblock_fmt_default() -> String {
    let i = addressblock_instr(0, true, false);
    field_switch(&i, "\\f").unwrap_or_default()
}

/// `\* Upper`, `\* Lower`, `\* Caps`, `\* FirstCap`.
fn apply_case(instr: &str, v: String) -> String {
    let fmt = instr.split("\\*").skip(1).map(|s| s.split_whitespace().next().unwrap_or("").to_ascii_lowercase()).find(|s| s != "mergeformat" && s != "charformat");
    match fmt.as_deref() {
        Some("upper") => v.to_uppercase(),
        Some("lower") => v.to_lowercase(),
        Some("caps") => v
            .split(' ')
            .map(|w| {
                let mut c = w.chars();
                c.next().map(|f| f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase()).unwrap_or_default()
            })
            .collect::<Vec<_>>()
            .join(" "),
        Some("firstcap") => {
            let mut c = v.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
        _ => v,
    }
}

/// The arguments after the keyword: quoted strings or plain words (switches dropped).
fn args(instr: &str) -> Vec<String> {
    let rest = instr.trim().split_once(char::is_whitespace).map(|x| x.1).unwrap_or("");
    let mut out = Vec::new();
    let mut chars = rest.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
            continue;
        }
        if c == '"' {
            chars.next();
            let mut s = String::new();
            while let Some(c) = chars.next() {
                match c {
                    '\\' if chars.peek() == Some(&'"') => {
                        s.push('"');
                        chars.next();
                    }
                    '"' => break,
                    _ => s.push(c),
                }
            }
            out.push(s);
        } else if c == '\\' {
            // A switch and its value.
            chars.next();
            while chars.peek().is_some_and(|c| !c.is_whitespace()) {
                chars.next();
            }
            if out.len() >= 3 {
                break;
            }
        } else {
            let mut s = String::new();
            // Operators stand alone even when written next to a word: Name="Bob".
            if "=<>".contains(c) {
                while let Some(&c) = chars.peek() {
                    if "=<>".contains(c) {
                        s.push(c);
                        chars.next();
                    } else {
                        break;
                    }
                }
            } else {
                while let Some(&c) = chars.peek() {
                    if c.is_whitespace() || "=<>\"".contains(c) {
                        break;
                    }
                    s.push(c);
                    chars.next();
                }
            }
            out.push(s);
        }
    }
    out
}

/// `a op b` as Word compares: numbers as numbers, text without case, `*`/`?` wildcards for = and <>.
fn condition(a: &[String]) -> bool {
    let (Some(x), Some(op), Some(y)) = (a.first(), a.get(1), a.get(2)) else { return false };
    let num = |s: &str| s.trim().replace(',', "").parse::<f64>().ok();
    let ord = match (num(x), num(y)) {
        (Some(p), Some(q)) => p.partial_cmp(&q).unwrap_or(std::cmp::Ordering::Equal),
        _ => x.to_lowercase().cmp(&y.to_lowercase()),
    };
    let eq = if y.contains(['*', '?']) { glob(&x.to_lowercase(), &y.to_lowercase()) } else { ord == std::cmp::Ordering::Equal };
    match op.as_str() {
        "=" => eq,
        "<>" => !eq,
        "<" => ord.is_lt(),
        ">" => ord.is_gt(),
        "<=" => ord.is_le(),
        ">=" => ord.is_ge(),
        _ => false,
    }
}

fn glob(s: &str, p: &str) -> bool {
    let (s, p): (Vec<char>, Vec<char>) = (s.chars().collect(), p.chars().collect());
    fn m(s: &[char], p: &[char]) -> bool {
        match p.first() {
            None => s.is_empty(),
            Some('*') => (0..=s.len()).any(|i| m(&s[i..], &p[1..])),
            Some('?') => !s.is_empty() && m(&s[1..], &p[1..]),
            Some(c) => s.first() == Some(c) && m(&s[1..], &p[1..]),
        }
    }
    m(&s, &p)
}

// ---------------------------------------------------------------------------
// Replacing fields in the XML

struct Open {
    start: usize,
    instr: String,
    separated: bool,
    rpr: Option<Element>,
}

fn run_rpr(r: &Element) -> Option<Element> {
    r.child("w:rPr").cloned()
}

/// Runs showing `text` (line breaks as `w:br`).
fn text_runs(text: &str, rpr: Option<&Element>) -> Vec<Node> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut r = Element::new("w:r");
    if let Some(p) = rpr {
        r.children.push(Node::Element(p.clone()));
    }
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            r.children.push(Node::Element(Element::new("w:br")));
        }
        if !line.is_empty() {
            r.children.push(Node::Element(Element::new("w:t").with_attr("xml:space", "preserve").with_text(line)));
        }
    }
    vec![Node::Element(r)]
}

/// Runs holding field characters together with other content (the editor merges runs
/// with the same formatting) become one run per item, so fields start and end on run
/// boundaries.
fn split_field_runs(e: &mut Element) {
    let mut out = Vec::with_capacity(e.children.len());
    for n in std::mem::take(&mut e.children) {
        match n {
            Node::Element(r) if r.name == "w:r" && r.elements().any(|c| c.name == "w:fldChar") && r.elements().filter(|c| c.name != "w:rPr").count() > 1 => {
                let rpr = r.child("w:rPr").cloned();
                for c in r.elements().filter(|c| c.name != "w:rPr") {
                    let mut one = Element { name: r.name.clone(), attrs: r.attrs.clone(), children: Vec::new() };
                    if let Some(p) = &rpr {
                        one.children.push(Node::Element(p.clone()));
                    }
                    one.children.push(Node::Element(c.clone()));
                    out.push(Node::Element(one));
                }
            }
            n => out.push(n),
        }
    }
    e.children = out;
}

/// Replace the merge fields among an element's children (recursing into containers).
fn merge_children(e: &mut Element, m: &mut Merger) {
    split_field_runs(e);
    let mut stack: Vec<Open> = Vec::new();
    let mut i = 0;
    while i < e.children.len() {
        let Node::Element(c) = &mut e.children[i] else {
            i += 1;
            continue;
        };
        if c.name == "w:r" {
            let fld = c.child("w:fldChar").and_then(|f| f.attr("w:fldCharType")).map(str::to_string);
            match fld.as_deref() {
                Some("begin") => stack.push(Open { start: i, instr: String::new(), separated: false, rpr: run_rpr(c) }),
                Some("separate") => {
                    if let Some(top) = stack.last_mut() {
                        top.separated = true;
                        top.rpr = None;
                    }
                }
                Some("end") => {
                    if let Some(open) = stack.pop() {
                        let val = m.eval(open.instr.trim());
                        match (val, stack.last_mut()) {
                            // Nested in another field's instructions: its value becomes part of them.
                            (Some(v), Some(parent)) if !parent.separated => {
                                parent.instr.push_str(&v);
                                e.children.drain(open.start..=i);
                                i = open.start;
                                continue;
                            }
                            (Some(v), _) => {
                                let rpr = open.rpr.clone().or_else(|| match &e.children[open.start] {
                                    Node::Element(r) => run_rpr(r),
                                    _ => None,
                                });
                                let runs = text_runs(&v, rpr.as_ref());
                                let n = runs.len();
                                e.children.splice(open.start..=i, runs);
                                i = open.start + n;
                                continue;
                            }
                            (None, Some(parent)) if !parent.separated => {
                                // An unknown field inside instructions: use its cached result.
                                let cached: String = e.children[open.start..=i].iter().filter_map(|n| if let Node::Element(r) = n { Some(r) } else { None }).filter(|r| r.child("w:t").is_some()).map(|r| r.text()).collect();
                                parent.instr.push_str(&cached);
                            }
                            _ => {}
                        }
                    }
                }
                _ => {
                    if let Some(top) = stack.last_mut() {
                        if !top.separated {
                            if let Some(t) = c.child("w:instrText") {
                                top.instr.push_str(&t.text());
                            }
                        } else if top.rpr.is_none() && c.child("w:t").is_some() {
                            top.rpr = run_rpr(c);
                        }
                    }
                }
            }
            i += 1;
            continue;
        }
        if c.name == "w:fldSimple" {
            let instr = c.attr("w:instr").unwrap_or("").to_string();
            if let Some(v) = m.eval(instr.trim()) {
                let rpr = c.child("w:r").and_then(run_rpr);
                let runs = text_runs(&v, rpr.as_ref());
                let n = runs.len();
                e.children.splice(i..=i, runs);
                i += n;
                continue;
            }
        }
        if stack.is_empty() || stack.last().is_some_and(|t| t.separated) {
            merge_children(c, m);
        }
        i += 1;
    }
}

/// Copies after the first lose what must stay unique: bookmarks, comment anchors and
/// paragraph ids, and get fresh drawing ids.
fn dedupe(e: &mut Element, next_id: &mut u32) {
    e.children.retain(|n| !matches!(n, Node::Element(c) if matches!(c.name.as_str(), "w:bookmarkStart" | "w:bookmarkEnd" | "w:commentRangeStart" | "w:commentRangeEnd")));
    e.remove_attr("w14:paraId");
    e.remove_attr("w14:textId");
    for c in e.elements_mut() {
        if c.name == "wp:docPr" {
            c.set_attr("id", next_id.to_string());
            *next_id += 1;
        }
        if c.name == "w:r" {
            c.children.retain(|n| !matches!(n, Node::Element(x) if x.name == "w:commentReference"));
        }
        dedupe(c, next_id);
    }
}

/// One copy of the body for the current record.
fn merge_blocks(blocks: &[Block], m: &mut Merger, copy: usize, next_id: &mut u32) -> Vec<Block> {
    blocks
        .iter()
        .map(|b| {
            let mut e = model::block_to_xml(b);
            merge_children(&mut e, m);
            if copy > 0 {
                dedupe(&mut e, next_id);
            }
            model::parse_block(&e)
        })
        .collect()
}

/// Mailings ▸ Preview Results: the document with the fields of record `pos` (position in
/// `order`) filled in.
pub fn preview(doc: &Document, src: &Recipients, mapping: &[(String, String)], order: &[usize], pos: usize) -> Document {
    let mut out = doc.clone();
    let mut m = Merger::new(src, mapping, order.to_vec());
    m.cur = pos;
    m.seq = pos + 1;
    let mut id = 0;
    out.body = merge_blocks(&doc.body, &mut m, 0, &mut id);
    out
}

/// Finish & Merge: the merged document (records `order`), and the problems found.
/// Letters, e-mail and envelopes: one copy per record, each in its own section;
/// labels: copies until every record has been used (NEXT fields take the next record);
/// directory: the copies one after another.
pub fn merge(doc: &Document, src: &Recipients, mapping: &[(String, String)], kind: MainType, order: &[usize]) -> (Document, Vec<String>) {
    let mut out = doc.clone();
    let mut m = Merger::new(src, mapping, order.to_vec());
    let mut body: Vec<Block> = Vec::new();
    let mut next_id = doc.next_drawing_id();
    let mut copy = 0;
    while m.cur < order.len() {
        m.skip = false;
        let start = m.cur;
        let blocks = merge_blocks(&doc.body, &mut m, copy, &mut next_id);
        let next = m.cur.max(start) + 1;
        m.cur = next;
        if m.skip {
            continue;
        }
        m.seq += 1;
        if copy > 0 && kind != MainType::Directory {
            // The previous copy ends its section with a page break.
            let mut sect = doc.final_sectpr.clone();
            sect.set_child(Element::new("w:type").with_attr("w:val", "nextPage"), crate::props::SECTPR_ORDER);
            match body.last_mut() {
                Some(Block::Paragraph(p)) if p.ppr.as_ref().and_then(|x| x.child("w:sectPr")).is_none() => {
                    p.ppr_mut().set_child(sect, PPR_ORDER);
                }
                _ => {
                    let mut p = model::Paragraph::new();
                    p.ppr_mut().set_child(sect, PPR_ORDER);
                    body.push(Block::Paragraph(p));
                }
            }
        }
        body.extend(blocks);
        copy += 1;
    }
    if body.is_empty() {
        body.push(Block::Paragraph(model::Paragraph::new()));
    }
    out.body = body;
    // The result is an ordinary document.
    out.set_merge_settings(&MergeSettings::default(), None);
    out.path = None;
    (out, m.errors)
}

/// Check for Errors: merge every record and report the problems (no document).
pub fn check(doc: &Document, src: &Recipients, mapping: &[(String, String)], kind: MainType, order: &[usize]) -> Vec<String> {
    merge(doc, src, mapping, kind, order).1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> Recipients {
        parse_delimited("First Name,Last,Title,City,Amount\r\nAnna,Papadopoulou,Ms.,Athens,12\r\n\"Bob, Jr\",Smith,,\"New \"\"York\"\"\",5\n")
    }

    #[test]
    fn csv() {
        let r = list();
        assert_eq!(r.headers, ["First Name", "Last", "Title", "City", "Amount"]);
        assert_eq!(r.rows.len(), 2);
        assert_eq!(r.rows[1][0], "Bob, Jr");
        assert_eq!(r.rows[1][3], "New \"York\"");
        let again = parse_delimited(&r.to_csv());
        assert_eq!(again.rows, r.rows);
        assert_eq!(parse_delimited("a\tb\n1\t2\n").rows, vec![vec!["1".to_string(), "2".to_string()]]);
    }

    #[test]
    fn mapping_and_fields() {
        let r = list();
        let map = auto_map(&r.headers);
        assert!(map.contains(&("First Name".into(), "First Name".into())));
        assert!(map.contains(&("Last Name".into(), "Last".into())));
        assert!(map.contains(&("Courtesy Title".into(), "Title".into())));
        let mut m = Merger::new(&r, &map, vec![0, 1]);
        assert_eq!(m.eval("MERGEFIELD \"First Name\" \\* Upper").unwrap(), "ANNA");
        assert_eq!(m.eval(&greetingline_instr("Dear", 0, ",", "Dear Sir or Madam,")).unwrap(), "Dear Ms. Papadopoulou,");
        assert_eq!(m.eval(&addressblock_instr(0, true, false)).unwrap(), "Ms. Anna Papadopoulou\nAthens");
        assert_eq!(m.eval("IF 12 > 10 \"big\" \"small\"").unwrap(), "big");
        assert_eq!(m.eval("IF Athens = \"Ath*\" \"yes\" \"no\"").unwrap(), "yes");
        assert_eq!(m.eval("MERGEREC").unwrap(), "1");
        m.eval("NEXT");
        assert_eq!(m.eval("MERGEFIELD Last").unwrap(), "Smith");
        assert_eq!(m.eval(&greetingline_instr("Dear", 0, ",", "Dear Sir or Madam,")).unwrap(), "Dear Smith,");
        assert_eq!(m.eval("MERGEFIELD Nope").unwrap(), "");
        assert_eq!(m.errors.len(), 1);
        assert_eq!(m.eval("PAGE"), None);
        m.eval("SKIPIF 5 < 10");
        assert!(m.skip);
    }

    #[test]
    fn merge_letters_and_labels() {
        let mut doc = Document::new_blank();
        let r = list();
        let map = auto_map(&r.headers);
        let x = format!(r#"<w:p>{}<w:r><w:t xml:space="preserve"> lives in </w:t></w:r>{}</w:p>"#, crate::references::field_xml("MERGEFIELD \"First Name\"", "«First Name»", ""), crate::references::field_xml("MERGEFIELD City", "«City»", ""));
        let e = xml::parse_str(&x.replace("<w:p>", r#"<w:p xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#)).unwrap().root;
        doc.body = vec![model::parse_block(&e)];
        let (out, errors) = merge(&doc, &r, &map, MainType::Letters, &[0, 1]);
        assert!(errors.is_empty());
        let text: Vec<String> = out.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.plain_text()) } else { None }).collect();
        assert_eq!(text, ["Anna lives in Athens", "Bob, Jr lives in New \"York\""]);
        // Fields inside one run (as the editor stores them after merging runs).
        let one = format!(r#"<w:p xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:r><w:t xml:space="preserve">Hi </w:t><w:fldChar w:fldCharType="begin"/><w:instrText> MERGEFIELD Last </w:instrText><w:fldChar w:fldCharType="separate"/><w:t>«Last»</w:t><w:fldChar w:fldCharType="end"/><w:t>!</w:t></w:r></w:p>"#);
        let mut d1 = doc.clone();
        d1.body = vec![model::parse_block(&xml::parse_str(&one).unwrap().root)];
        let (o1, _) = merge(&d1, &r, &map, MainType::Directory, &[0]);
        assert!(matches!(&o1.body[0], Block::Paragraph(p) if p.plain_text() == "Hi Papadopoulou!"));
        // A section break between the letters.
        assert!(matches!(&out.body[0], Block::Paragraph(p) if p.ppr.as_ref().and_then(|x| x.child("w:sectPr")).is_some()));
        // Labels: NEXT moves on within one copy.
        let x2 = format!(r#"<w:p xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{}{}{}</w:p>"#, crate::references::field_xml("MERGEFIELD Last", "«Last»", ""), crate::references::field_xml("NEXT", "", ""), crate::references::field_xml("MERGEFIELD Last", "«Last»", ""));
        doc.body = vec![model::parse_block(&xml::parse_str(&x2).unwrap().root)];
        let (out, _) = merge(&doc, &r, &map, MainType::Labels, &[0, 1]);
        let text: Vec<String> = out.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.plain_text()) } else { None }).collect();
        assert_eq!(text, ["PapadopoulouSmith"]);
        // A merge field nested in an IF.
        let r_ = |inner: &str| format!("<w:r>{inner}</w:r>");
        let x3 = format!(
            r#"<w:p xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{}{}{}{}{}{}{}{}{}{}</w:p>"#,
            r_(r#"<w:fldChar w:fldCharType="begin"/>"#),
            r_(r#"<w:instrText xml:space="preserve">IF </w:instrText>"#),
            r_(r#"<w:fldChar w:fldCharType="begin"/>"#),
            r_("<w:instrText>MERGEFIELD Amount</w:instrText>"),
            r_(r#"<w:fldChar w:fldCharType="separate"/>"#),
            r_("<w:t>«Amount»</w:t>"),
            r_(r#"<w:fldChar w:fldCharType="end"/>"#),
            r_(r#"<w:instrText xml:space="preserve"> &gt; 10 "big" "small"</w:instrText>"#),
            r_(r#"<w:fldChar w:fldCharType="separate"/><w:t>x</w:t>"#),
            r_(r#"<w:fldChar w:fldCharType="end"/>"#),
        );
        doc.body = vec![model::parse_block(&xml::parse_str(&x3).unwrap().root)];
        let (out, _) = merge(&doc, &r, &map, MainType::Directory, &[0, 1]);
        let text: Vec<String> = out.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.plain_text()) } else { None }).collect();
        assert_eq!(text, ["big", "small"]);
    }

    #[test]
    fn settings_round_trip() {
        let mut doc = Document::new_blank();
        let r = list();
        let ms = MergeSettings { kind: Some(MainType::Letters), source: Some(PathBuf::from("/home/me/My List.csv")), mapping: auto_map(&r.headers) };
        doc.set_merge_settings(&ms, Some(&r));
        let back = doc.merge_settings();
        assert_eq!(back.kind, Some(MainType::Letters));
        assert_eq!(back.source, Some(PathBuf::from("/home/me/My List.csv")));
        assert_eq!(back.mapping.len(), ms.mapping.len());
        doc.set_merge_settings(&MergeSettings::default(), None);
        assert_eq!(doc.merge_settings(), MergeSettings::default());
        let part = doc.related_part(opc::REL_SETTINGS).unwrap();
        assert!(doc.package.rels(&part).iter().all(|r| r.rel_type != REL_MAIL_MERGE_SOURCE));
    }

    #[test]
    fn network_sources_are_recognised() {
        for p in [r"\\host\share\list.csv", "http://example.com/list.csv", "smb://host/list.csv"] {
            assert!(is_network_path(&path_from_target(p)), "{p}");
        }
        for p in ["/home/u/list.csv", "file:///home/u/list.csv", "file:///C:/x/list.csv", "list.csv"] {
            assert!(!is_network_path(&path_from_target(p)), "{p}");
        }
    }
}
