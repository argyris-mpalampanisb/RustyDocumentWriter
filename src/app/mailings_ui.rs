//! Mailings tab: envelopes, labels and mail merge (recipient lists, merge fields, rules,
//! preview and Finish & Merge).

use super::icons::Icon;
use super::ribbon::{big, big_c, group_pub as group, menu_item, small, small_c};
use super::theme::*;
use super::{files, tf, tr, App, Cmd, Dialog};
use egui::{vec2, Ui};
use rusty_document_writer::document::Document;
use rusty_document_writer::envelopes::{self, Envelope, LabelFill};
use rusty_document_writer::mailmerge::{self, MainType, MergeSettings, Recipients};
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub enum MailCmd {
    Envelopes,
    Labels,
    /// Start Mail Merge (`None` = Normal Word Document).
    Start(Option<MainType>),
    TypeNewList,
    UseExistingList,
    EditRecipients,
    Highlight,
    AddressBlock,
    GreetingLine,
    InsertField(String),
    /// Rules: 0 Ask, 1 Fill-in, 2 If…Then…Else, 3 Merge Record #, 4 Merge Sequence #,
    /// 5 Next Record, 6 Next Record If, 7 Set Bookmark, 8 Skip Record If.
    Rule(u8),
    MatchFields,
    UpdateLabels,
    Preview,
    /// First (i64::MIN), previous (-1), next (1), last (i64::MAX).
    Record(i64),
    GoToRecord(usize),
    FindRecipient,
    CheckErrors,
    /// Finish & Merge: 0 edit individual documents, 1 print, 2 save as separate files, 3 e-mail (.eml).
    Finish(u8),
    // From the dialogs
    ApplyEnvelope(Envelope, u8),
    ApplyLabels(usize, LabelFill, u8),
    SetRecipients(Recipients, Option<PathBuf>),
    InsertInstr(String, String),
    InsertNested(String),
    SetMapping(Vec<(String, String)>),
    DoFinish(u8, FinishOpts),
}

#[derive(Clone, Debug, Default)]
pub struct FinishOpts {
    /// 0 = all, 1 = current record, 2 = from..to
    pub which: u8,
    pub from: usize,
    pub to: usize,
    /// Save as separate files: name from this column ("" = numbered), as PDF?
    pub name_col: String,
    pub pdf: bool,
    /// E-mail: To column, subject.
    pub to_col: String,
    pub subject: String,
}

pub enum Dlg {
    Envelope(Envelope, bool),
    Labels { address: String, product: usize, single: bool, row: usize, col: usize, merge: bool },
    List { list: Recipients, path: Option<PathBuf> },
    Recipients { filter: String, sort: Option<(usize, bool)> },
    AddressBlock { name: usize, company: bool, country: bool },
    Greeting { salutation: usize, name: usize, punct: usize, invalid: usize },
    Rule { kind: u8, name: String, prompt: String, default: String, field: String, op: usize, value: String, then: String, els: String },
    Match(Vec<(String, String)>),
    Find { text: String, col: Option<usize> },
    Finish(u8, FinishOpts),
}

#[derive(Default)]
pub struct MailState {
    pub highlight: bool,
    pub preview: bool,
    /// Position in the included recipients of the record previewed.
    pub record: usize,
    pub recipients: Option<Recipients>,
    pub mapping: Vec<(String, String)>,
    pub kind: Option<MainType>,
    pub dlg: Option<Dlg>,
    /// The document's data source was looked for already.
    pub looked: bool,
}

impl MailState {
    pub fn preview_doc(&self, doc: &Document) -> Option<Document> {
        let r = self.recipients.as_ref()?;
        let order = r.included_rows();
        if order.is_empty() {
            return None;
        }
        Some(mailmerge::preview(doc, r, &self.mapping, &order, self.record.min(order.len() - 1)))
    }
}

const OPS: [(&str, &str); 6] = [("Equal to", "="), ("Not equal to", "<>"), ("Less than", "<"), ("Greater than", ">"), ("Less than or equal", "<="), ("Greater than or equal", ">=")];
const SALUTATIONS: [&str; 3] = ["Dear", "To", ""];
const GREETING_NAMES: [&str; 5] = ["Mr. Randall", "Joshua", "Mr. Joshua Randall", "Joshua Randall", "Josh"];
const PUNCT: [&str; 3] = [",", ":", ""];
const INVALID: [&str; 2] = ["Dear Sir or Madam,", "To Whom It May Concern:"];

impl App {
    /// The recipients, reading the document's data source the first time it's needed.
    fn recipients(&mut self) -> Option<&Recipients> {
        if self.mail.recipients.is_none() && !self.mail.looked {
            self.mail.looked = true;
            let ms = self.doc.merge_settings();
            // Only a local file is read by itself: a network path from the document (`\\host\share\x.csv`)
            // would make Windows connect to that host (and send the user's credentials) just by looking.
            if let Some(src) = ms.source.filter(|p| !mailmerge::is_network_path(p) && p.exists())
                && let Ok(r) = Recipients::load(&src)
            {
                self.mail.mapping = if ms.mapping.is_empty() { mailmerge::auto_map(&r.headers) } else { ms.mapping };
                self.mail.recipients = Some(r);
            }
        }
        self.mail.recipients.as_ref()
    }

    /// After a document is opened or created.
    pub fn mail_after_load(&mut self) {
        self.mail = MailState { kind: self.doc.merge_settings().kind, ..Default::default() };
    }

    fn mail_kind(&self) -> MainType {
        self.mail.kind.unwrap_or(MainType::Letters)
    }

    fn save_merge_settings(&mut self) {
        let ms = MergeSettings { kind: self.mail.kind, source: self.mail.recipients.as_ref().and_then(|r| r.source.clone()), mapping: self.mail.mapping.clone() };
        if self.doc.merge_settings() == ms {
            return;
        }
        let r = self.mail.recipients.clone();
        self.design_edit(|d| d.set_merge_settings(&ms, r.as_ref()));
    }

    fn no_recipients(&mut self) -> bool {
        if self.recipients().is_none() {
            self.dialog = Dialog::Message(tr("Select Recipients").into(), tr("Choose who gets the documents first: Mailings ▸ Select Recipients.").into());
            return true;
        }
        false
    }

    fn insert_merge(&mut self, instr: &str, shown: &str) {
        self.mail.preview = false;
        self.checkpoint("field");
        let pos = self.caret.clone();
        let p = self.doc.insert_field(&pos, instr, shown);
        self.set_caret(p, false);
        self.invalidate();
    }

    /// Open `doc` in a new window of its own (as an unsaved document).
    fn open_in_new_window(&mut self, doc: &mut Document, name: &str) {
        let dir = std::env::temp_dir().join(format!("rdw-new-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(format!("{name}.docx"));
        let r = doc.save_as(&path).and_then(|_| std::env::current_exe().map_err(|e| e.to_string())).and_then(|exe| std::process::Command::new(exe).arg("--untitled").arg(&path).spawn().map(|_| ()).map_err(|e| e.to_string()));
        if let Err(e) = r {
            self.dialog = Dialog::Message(tr("Couldn't open a new window").into(), e);
        }
    }

    /// Print a document (not the one being edited) with the File ▸ Print settings.
    fn print_document(&mut self, doc: Document, title: String) {
        let fonts = self.fonts.clone();
        let mut job = self.print.job.clone();
        if job.printer.as_deref().is_some_and(|p| p.starts_with('\u{1}')) {
            job.printer = None;
        }
        job.title = title.clone();
        self.start_job(tf("Printing “{}”…", &[&title]), move || {
            let layout = rusty_document_writer::layout::layout_document(&doc, &fonts, &Default::default());
            let tmp = std::env::temp_dir().join(format!("rdw-print-{}-{}.pdf", std::process::id(), title.len()));
            let r = rusty_document_writer::pdf::export(&layout, &title, files::PDF_DPI, &tmp).and_then(|_| rusty_document_writer::print::print_pdf(&tmp, &job));
            let _ = std::fs::remove_file(&tmp);
            files::Done::Printed(r)
        });
    }

    fn merge_order(&mut self, o: &FinishOpts) -> Vec<usize> {
        let all = self.recipients().map(|r| r.included_rows()).unwrap_or_default();
        match o.which {
            1 => all.get(self.mail.record).map(|r| vec![*r]).unwrap_or_default(),
            2 => all.iter().enumerate().filter(|(i, _)| *i + 1 >= o.from.max(1) && *i < o.to.max(o.from)).map(|(_, r)| *r).collect(),
            _ => all,
        }
    }

    pub fn run_mail(&mut self, m: MailCmd, _ctx: &egui::Context) {
        match m {
            MailCmd::Envelopes => self.mail.dlg = Some(Dlg::Envelope(Envelope::default(), false)),
            MailCmd::Labels => self.mail.dlg = Some(Dlg::Labels { address: String::new(), product: 0, single: false, row: 1, col: 1, merge: false }),
            MailCmd::Start(kind) => match kind {
                Some(MainType::Labels) => self.mail.dlg = Some(Dlg::Labels { address: String::new(), product: 0, single: false, row: 1, col: 1, merge: true }),
                Some(MainType::Envelopes) => self.mail.dlg = Some(Dlg::Envelope(Envelope::default(), true)),
                k => {
                    self.mail.kind = k;
                    if k.is_none() {
                        self.mail.preview = false;
                    }
                    self.save_merge_settings();
                }
            },
            MailCmd::TypeNewList => {
                let list = Recipients::new(["Title", "First Name", "Last Name", "Company", "Address 1", "Address 2", "City", "State", "Postal Code", "Country or Region", "E-mail Address"].iter().map(|s| tr(s).to_string()).collect(), vec![vec![String::new(); 11]]);
                self.mail.dlg = Some(Dlg::List { list, path: None });
            }
            MailCmd::UseExistingList => {
                let picked = rfd::FileDialog::new().add_filter(tr("Recipient lists"), &["csv", "tsv", "txt", "xlsx", "docx"]).pick_file();
                if let Some(p) = picked {
                    match Recipients::load(&p) {
                        Ok(r) => self.run_mail(MailCmd::SetRecipients(r, Some(p)), _ctx),
                        Err(e) => self.dialog = Dialog::Message(tr("Couldn't read the list").into(), e),
                    }
                }
            }
            MailCmd::SetRecipients(mut r, path) => {
                if path.is_some() {
                    r.source = path;
                }
                self.mail.mapping = mailmerge::auto_map(&r.headers);
                self.mail.recipients = Some(r);
                self.mail.looked = true;
                self.mail.record = 0;
                if self.mail.kind.is_none() {
                    self.mail.kind = Some(MainType::Letters);
                }
                self.save_merge_settings();
                self.layout_dirty = true;
            }
            MailCmd::EditRecipients => {
                if !self.no_recipients() {
                    self.mail.dlg = Some(Dlg::Recipients { filter: String::new(), sort: None });
                }
            }
            MailCmd::Highlight => {
                self.mail.highlight = !self.mail.highlight;
                self.layout_dirty = true;
            }
            MailCmd::AddressBlock => self.mail.dlg = Some(Dlg::AddressBlock { name: 0, company: true, country: false }),
            MailCmd::GreetingLine => self.mail.dlg = Some(Dlg::Greeting { salutation: 0, name: 0, punct: 0, invalid: 0 }),
            MailCmd::InsertField(name) => {
                let instr = format!("{} \\* MERGEFORMAT", mailmerge::mergefield_instr(&name));
                self.insert_merge(&instr, &format!("«{name}»"));
            }
            MailCmd::InsertInstr(instr, shown) => self.insert_merge(&instr, &shown),
            MailCmd::InsertNested(xml) => {
                self.mail.preview = false;
                self.checkpoint("field");
                let pos = self.caret.clone();
                let p = self.doc.insert_field_xml(&pos, &xml);
                self.set_caret(p, false);
                self.invalidate();
            }
            MailCmd::Rule(kind) => {
                let field = self.recipients().and_then(|r| r.headers.first().cloned()).unwrap_or_default();
                match kind {
                    3 => self.insert_merge("MERGEREC", "«Merge Record #»"),
                    4 => self.insert_merge("MERGESEQ", "«Merge Sequence #»"),
                    5 => self.insert_merge("NEXT", "«Next Record»"),
                    _ => self.mail.dlg = Some(Dlg::Rule { kind, name: String::new(), prompt: String::new(), default: String::new(), field, op: 0, value: String::new(), then: String::new(), els: String::new() }),
                }
            }
            MailCmd::MatchFields => {
                if !self.no_recipients() {
                    self.mail.dlg = Some(Dlg::Match(self.mail.mapping.clone()));
                }
            }
            MailCmd::SetMapping(map) => {
                self.mail.mapping = map;
                self.save_merge_settings();
                self.layout_dirty = true;
            }
            MailCmd::UpdateLabels => {
                self.mail.preview = false;
                self.checkpoint("labels");
                if self.doc.update_labels() {
                    self.invalidate();
                } else {
                    self.dialog = Dialog::Message(tr("Update Labels").into(), tr("There's no label sheet in this document. Start one with Start Mail Merge ▸ Labels.").into());
                }
            }
            MailCmd::Preview => {
                if !self.mail.preview && self.no_recipients() {
                    return;
                }
                self.mail.preview = !self.mail.preview;
                self.layout_dirty = true;
            }
            MailCmd::Record(d) => {
                let n = self.recipients().map(|r| r.included_rows().len()).unwrap_or(0);
                if n == 0 {
                    return;
                }
                self.mail.record = match d {
                    i64::MIN => 0,
                    i64::MAX => n - 1,
                    d => (self.mail.record as i64 + d).clamp(0, n as i64 - 1) as usize,
                };
                self.mail.preview = true;
                self.layout_dirty = true;
            }
            MailCmd::GoToRecord(i) => {
                let n = self.recipients().map(|r| r.included_rows().len()).unwrap_or(0);
                if n > 0 {
                    self.mail.record = i.min(n - 1);
                    self.mail.preview = true;
                    self.layout_dirty = true;
                }
            }
            MailCmd::FindRecipient => {
                if !self.no_recipients() {
                    self.mail.dlg = Some(Dlg::Find { text: String::new(), col: None });
                }
            }
            MailCmd::CheckErrors => {
                if self.no_recipients() {
                    return;
                }
                let r = self.mail.recipients.clone().unwrap();
                let errs = mailmerge::check(&self.doc, &r, &self.mail.mapping, self.mail_kind(), &r.included_rows());
                self.dialog = if errs.is_empty() {
                    Dialog::Message(tr("Check for Errors").into(), tf("No mail merge errors were found ({} recipients).", &[&r.included_rows().len()]))
                } else {
                    Dialog::Message(tr("Check for Errors").into(), errs.join("\n"))
                };
            }
            MailCmd::Finish(what) => {
                if self.no_recipients() {
                    return;
                }
                let n = self.recipients().map(|r| r.included_rows().len()).unwrap_or(0);
                let first_col = self.recipients().and_then(|r| r.headers.first().cloned()).unwrap_or_default();
                let mail_col = self.mail.mapping.iter().find(|(s, _)| s == "E-mail Address").map(|(_, c)| c.clone()).unwrap_or(first_col.clone());
                self.mail.dlg = Some(Dlg::Finish(what, FinishOpts { which: 0, from: 1, to: n, name_col: String::new(), pdf: false, to_col: mail_col, subject: String::new() }));
            }
            MailCmd::DoFinish(what, o) => self.finish_merge(what, o),
            MailCmd::ApplyEnvelope(env, action) => match action {
                0 => {
                    self.checkpoint("envelope");
                    self.doc.add_envelope(&env);
                    self.caret = rusty_document_writer::edit::start_of_doc(&self.doc);
                    self.anchor = self.caret.clone();
                    self.invalidate();
                    self.scroll_to_caret = true;
                }
                1 => self.print_document(envelopes::envelope_document(&env), tr("Envelope").into()),
                2 => {
                    // Start Mail Merge ▸ Envelopes: this document becomes the envelope.
                    let (blocks, sect) = envelopes::envelope_blocks(&env);
                    self.checkpoint("envelope");
                    self.doc.body = blocks;
                    self.doc.final_sectpr = sect;
                    self.mail.kind = Some(MainType::Envelopes);
                    let last = self.doc.body.len() - 1;
                    self.caret = rusty_document_writer::edit::clamp(&self.doc, &rusty_document_writer::edit::Pos::body(vec![last], 0));
                    self.anchor = self.caret.clone();
                    self.invalidate();
                    self.save_merge_settings();
                }
                _ => {}
            },
            MailCmd::ApplyLabels(product, fill, action) => {
                let specs = envelopes::label_products();
                let Some(spec) = specs.get(product) else { return };
                let mut doc = envelopes::labels_document(spec, &fill);
                match action {
                    0 => self.open_in_new_window(&mut doc, tr("Labels")),
                    1 => self.print_document(doc, tr("Labels").into()),
                    _ => {
                        // Start Mail Merge ▸ Labels: this document becomes the label sheet.
                        self.checkpoint("labels");
                        self.doc.body = doc.body;
                        self.doc.final_sectpr = doc.final_sectpr;
                        self.mail.kind = Some(MainType::Labels);
                        self.caret = rusty_document_writer::edit::start_of_doc(&self.doc);
                        self.anchor = self.caret.clone();
                        self.invalidate();
                        self.save_merge_settings();
                    }
                }
            }
        }
    }

    fn finish_merge(&mut self, what: u8, o: FinishOpts) {
        let order = self.merge_order(&o);
        let Some(r) = self.mail.recipients.clone() else { return };
        if order.is_empty() {
            self.dialog = Dialog::Message(tr("Finish & Merge").into(), tr("No recipients are selected.").into());
            return;
        }
        let kind = self.mail_kind();
        let map = self.mail.mapping.clone();
        match what {
            0 | 1 => {
                let (mut out, errors) = mailmerge::merge(&self.doc, &r, &map, kind, &order);
                if !errors.is_empty() {
                    self.dialog = Dialog::Message(tr("Check for Errors").into(), errors.join("\n"));
                }
                let name = match kind {
                    MainType::Labels => tr("Labels"),
                    MainType::Envelopes => tr("Envelopes"),
                    MainType::Directory => tr("Directory"),
                    _ => tr("Letters"),
                }
                .to_string();
                if what == 0 {
                    self.open_in_new_window(&mut out, &format!("{name}1"));
                } else {
                    self.print_document(out, name);
                }
            }
            2 | 3 => {
                let Some(dir) = rfd::FileDialog::new().pick_folder() else { return };
                let mut written = 0;
                let mut problems = Vec::new();
                let mut used = std::collections::HashSet::new();
                for (i, row) in order.iter().enumerate() {
                    let (mut out, errs) = mailmerge::merge(&self.doc, &r, &map, kind, &[*row]);
                    for e in errs {
                        if !problems.contains(&e) {
                            problems.push(e);
                        }
                    }
                    let col = if what == 3 { &o.to_col } else { &o.name_col };
                    let raw = if col.is_empty() { String::new() } else { r.value(*row, col).unwrap_or("").to_string() };
                    let mut stem: String = raw.chars().map(|c| if c.is_alphanumeric() || " -_.@".contains(c) { c } else { '_' }).collect::<String>().trim().to_string();
                    if stem.is_empty() {
                        stem = tf("Letter {}", &[&(i + 1)]);
                    }
                    while !used.insert(stem.clone()) {
                        stem.push('_');
                    }
                    let res = if what == 3 {
                        let to = r.value(*row, &o.to_col).unwrap_or("").to_string();
                        let head = [("To", to.as_str()), ("Subject", o.subject.as_str()), ("MIME-Version", "1.0"), ("Content-Type", "text/plain; charset=utf-8"), ("Content-Transfer-Encoding", "8bit"), ("X-Unsent", "1")];
                        let mut eml: String = head.iter().map(|(k, v)| format!("{k}: {v}\r\n")).collect();
                        eml.push_str("\r\n");
                        eml.push_str(&out.plain_text().replace('\n', "\r\n"));
                        std::fs::write(dir.join(format!("{stem}.eml")), eml).map_err(|e| e.to_string())
                    } else if o.pdf {
                        let layout = rusty_document_writer::layout::layout_document(&out, &self.fonts, &Default::default());
                        rusty_document_writer::pdf::export(&layout, &stem, files::PDF_DPI, &dir.join(format!("{stem}.pdf")))
                    } else {
                        out.save_as(&dir.join(format!("{stem}.docx")))
                    };
                    match res {
                        Ok(()) => written += 1,
                        Err(e) => problems.push(e),
                    }
                }
                let mut msg = tf("{} files were saved in {}.", &[&written, &dir.display()]);
                if !problems.is_empty() {
                    msg.push_str("\n\n");
                    msg.push_str(&problems.join("\n"));
                }
                self.dialog = Dialog::Message(tr("Finish & Merge").into(), msg);
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Ribbon

pub fn mailings_tab(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    let has_list = app.mail.recipients.is_some() || app.doc.merge_settings().source.is_some();
    let mail = |c: MailCmd| Cmd::Mail(c);
    group(ui, "Create", |ui| {
        if big(ui, Icon::Envelopes, "Envelopes", false, true).clicked() {
            cmds.push(mail(MailCmd::Envelopes));
        }
        if big(ui, Icon::Labels, "Labels", false, true).clicked() {
            cmds.push(mail(MailCmd::Labels));
        }
    });
    group(ui, "Start Mail Merge", |ui| {
        let r = big(ui, Icon::StartMerge, "Start Mail\nMerge", true, true);
        egui::Popup::from_toggle_button_response(&r).show(|ui| {
            ui.set_min_width(200.0);
            for k in MainType::ALL {
                let label = if app.mail.kind == Some(k) { format!("✓ {}", tr(k.label())) } else { tr(k.label()).to_string() };
                if menu_item(ui, &label) {
                    cmds.push(mail(MailCmd::Start(Some(k))));
                    ui.close();
                }
            }
            ui.separator();
            if menu_item(ui, "Normal Word Document") {
                cmds.push(mail(MailCmd::Start(None)));
                ui.close();
            }
        });
        let r = big(ui, Icon::Recipients, "Select\nRecipients", true, true);
        egui::Popup::from_toggle_button_response(&r).show(|ui| {
            ui.set_min_width(200.0);
            if menu_item(ui, "Type a New List…") {
                cmds.push(mail(MailCmd::TypeNewList));
                ui.close();
            }
            if menu_item(ui, "Use an Existing List…") {
                cmds.push(mail(MailCmd::UseExistingList));
                ui.close();
            }
        });
        if big(ui, Icon::EditRecipients, "Edit\nRecipient List", false, has_list).clicked() && has_list {
            cmds.push(mail(MailCmd::EditRecipients));
        }
    });
    group(ui, "Write & Insert Fields", |ui| {
        if big_c(ui, Icon::Highlight2, "Highlight\nMerge Fields", false, true, app.mail.highlight).clicked() {
            cmds.push(mail(MailCmd::Highlight));
        }
        if big(ui, Icon::AddressBlock, "Address\nBlock", false, true).clicked() {
            cmds.push(mail(MailCmd::AddressBlock));
        }
        if big(ui, Icon::Greeting, "Greeting\nLine", false, true).clicked() {
            cmds.push(mail(MailCmd::GreetingLine));
        }
        let r = big(ui, Icon::MergeField, "Insert Merge\nField", true, true);
        let names: Vec<String> = match &app.mail.recipients {
            Some(r) => r.headers.clone(),
            None => mailmerge::ADDRESS_FIELDS.iter().map(|s| s.to_string()).collect(),
        };
        egui::Popup::from_toggle_button_response(&r).show(|ui| {
            ui.set_min_width(200.0);
            egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                for n in &names {
                    if ui.add(egui::Button::new(n.as_str()).frame(false).min_size(vec2(190.0, 22.0))).clicked() {
                        cmds.push(mail(MailCmd::InsertField(n.clone())));
                        ui.close();
                    }
                }
            });
        });
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(1.0, 1.0);
            ui.add_space(1.0);
            let r = small(ui, Icon::Rules, "Rules", true, true);
            egui::Popup::from_toggle_button_response(&r).show(|ui| {
                ui.set_min_width(200.0);
                for (i, l) in ["Ask…", "Fill-in…", "If…Then…Else…", "Merge Record #", "Merge Sequence #", "Next Record", "Next Record If…", "Set Bookmark…", "Skip Record If…"].iter().enumerate() {
                    if menu_item(ui, l) {
                        cmds.push(mail(MailCmd::Rule(i as u8)));
                        ui.close();
                    }
                }
            });
            if small(ui, Icon::MatchFields, "Match Fields", false, has_list).clicked() && has_list {
                cmds.push(mail(MailCmd::MatchFields));
            }
            let labels = app.mail.kind == Some(MainType::Labels);
            if small(ui, Icon::UpdateLabels, "Update Labels", false, labels).clicked() && labels {
                cmds.push(mail(MailCmd::UpdateLabels));
            }
        });
    });
    group(ui, "Preview Results", |ui| {
        if big_c(ui, Icon::Preview, "Preview\nResults", false, has_list, app.mail.preview).clicked() && has_list {
            cmds.push(mail(MailCmd::Preview));
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
            ui.add_space(2.0);
            ui.add_enabled_ui(has_list, |ui| {
                ui.horizontal(|ui| {
                    for (t, tip, d) in [("⏮", "First Record", i64::MIN), ("◀", "Previous Record", -1)] {
                        if ui.small_button(t).on_hover_text(tr(tip)).clicked() {
                            cmds.push(mail(MailCmd::Record(d)));
                        }
                    }
                    let n = app.mail.recipients.as_ref().map(|r| r.included_rows().len()).unwrap_or(0);
                    let mut cur = app.mail.record + 1;
                    if ui.add(egui::DragValue::new(&mut cur).range(1..=n.max(1))).changed() {
                        cmds.push(mail(MailCmd::GoToRecord(cur - 1)));
                    }
                    for (t, tip, d) in [("▶", "Next Record", 1), ("⏭", "Last Record", i64::MAX)] {
                        if ui.small_button(t).on_hover_text(tr(tip)).clicked() {
                            cmds.push(mail(MailCmd::Record(d)));
                        }
                    }
                });
                if small(ui, Icon::Find, "Find Recipient", false, has_list).clicked() && has_list {
                    cmds.push(mail(MailCmd::FindRecipient));
                }
                if small_c(ui, Icon::Spelling, "Check for Errors", false, has_list, false).clicked() && has_list {
                    cmds.push(mail(MailCmd::CheckErrors));
                }
            });
        });
    });
    group(ui, "Finish", |ui| {
        let r = big(ui, Icon::FinishMerge, "Finish &\nMerge", true, has_list);
        if has_list {
            egui::Popup::from_toggle_button_response(&r).show(|ui| {
                ui.set_min_width(240.0);
                for (i, l) in ["Edit Individual Documents…", "Print Documents…", "Save as Separate Files…", "Save E-mail Messages (.eml)…"].iter().enumerate() {
                    if menu_item(ui, l) {
                        cmds.push(mail(MailCmd::Finish(i as u8)));
                        ui.close();
                    }
                }
            });
        }
    });
}

// ---------------------------------------------------------------------------
// Dialogs

fn buttons(ui: &mut Ui, labels: &[&str]) -> Option<usize> {
    let mut hit = None;
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        for (i, l) in labels.iter().enumerate() {
            if ui.button(format!("  {}  ", tr(l))).clicked() {
                hit = Some(i);
            }
        }
    });
    hit
}

fn column_combo(ui: &mut Ui, id: &str, cols: &[String], cur: &mut String, none: Option<&str>) {
    let shown = if cur.is_empty() { none.map(|n| tr(n).to_string()).unwrap_or_default() } else { cur.clone() };
    egui::ComboBox::from_id_salt(id).width(200.0).selected_text(shown).show_ui(ui, |ui| {
        if let Some(n) = none
            && ui.selectable_label(cur.is_empty(), tr(n)).clicked()
        {
            cur.clear();
        }
        for c in cols {
            if ui.selectable_label(cur == c, c.as_str()).clicked() {
                *cur = c.clone();
            }
        }
    });
}

pub fn dialog(app: &mut App, ctx: &egui::Context, cmds: &mut Vec<Cmd>) {
    let Some(mut dlg) = app.mail.dlg.take() else { return };
    let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let modal = |id: &str, w: f32, title: &str, body: &mut dyn FnMut(&mut Ui)| {
        egui::Modal::new(egui::Id::NULL.with(id)).show(ctx, |ui| {
            ui.set_width(w);
            ui.heading(tr(title));
            ui.add_space(6.0);
            body(ui);
        });
    };
    let cols: Vec<String> = app.mail.recipients.as_ref().map(|r| r.headers.clone()).unwrap_or_default();
    let sample = |app: &App, instr: &str| -> String {
        match &app.mail.recipients {
            Some(r) if !r.included_rows().is_empty() => {
                let order = r.included_rows();
                let mut m = mailmerge::Merger::new(r, &app.mail.mapping, order);
                m.cur = app.mail.record;
                m.eval(instr).unwrap_or_default()
            }
            _ => String::new(),
        }
    };
    match &mut dlg {
        Dlg::Envelope(env, start_merge) => modal("envelope", 460.0, "Envelopes", &mut |ui| {
            let sizes = envelopes::envelope_sizes();
            if !*start_merge {
                ui.label(tr("Delivery address:"));
                ui.add(egui::TextEdit::multiline(&mut env.delivery).desired_rows(4).desired_width(440.0));
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(tr("Return address:"));
                ui.checkbox(&mut env.omit_return, tr("Omit"));
            });
            ui.add_enabled(!env.omit_return, egui::TextEdit::multiline(&mut env.ret).desired_rows(3).desired_width(440.0));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(tr("Envelope size:"));
                egui::ComboBox::from_id_salt("env-size").width(260.0).selected_text(sizes[env.size.min(sizes.len() - 1)].0).show_ui(ui, |ui| {
                    for (i, s) in sizes.iter().enumerate() {
                        ui.selectable_value(&mut env.size, i, s.0);
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label(tr("Delivery font size:"));
                ui.add(egui::DragValue::new(&mut env.delivery_pt).range(6.0..=36.0));
                ui.label(tr("Return font size:"));
                ui.add(egui::DragValue::new(&mut env.return_pt).range(6.0..=36.0));
            });
            let choice = if *start_merge { buttons(ui, &["OK", "Cancel"]).map(|b| if b == 0 { 2 } else { 9 }) } else { buttons(ui, &["Print", "Add to Document", "Cancel"]).map(|b| [1, 0, 9][b]) };
            if let Some(c) = choice {
                if c != 9 {
                    cmds.push(Cmd::Mail(MailCmd::ApplyEnvelope(env.clone(), c)));
                }
                close = true;
            }
        }),
        Dlg::Labels { address, product, single, row, col, merge } => modal("labels", 480.0, "Labels", &mut |ui| {
            let specs = envelopes::label_products();
            if !*merge {
                ui.label(tr("Address:"));
                ui.add(egui::TextEdit::multiline(address).desired_rows(4).desired_width(460.0));
            }
            ui.horizontal(|ui| {
                ui.label(tr("Label:"));
                egui::ComboBox::from_id_salt("label-product").width(380.0).selected_text(specs[(*product).min(specs.len() - 1)].name).show_ui(ui, |ui| {
                    for (i, s) in specs.iter().enumerate() {
                        ui.selectable_value(product, i, s.name);
                    }
                });
            });
            let spec = &specs[(*product).min(specs.len() - 1)];
            ui.label(egui::RichText::new(tf("{} × {} labels, {} × {} mm", &[&spec.cols, &spec.rows, &format!("{:.1}", spec.w / 72.0 * 25.4), &format!("{:.1}", spec.h / 72.0 * 25.4)])).color(pal().text_dim));
            if !*merge {
                ui.add_space(4.0);
                ui.radio_value(single, false, tr("Full page of the same label"));
                ui.horizontal(|ui| {
                    ui.radio_value(single, true, tr("Single label"));
                    ui.add_enabled_ui(*single, |ui| {
                        ui.label(tr("Row:"));
                        ui.add(egui::DragValue::new(row).range(1..=spec.rows));
                        ui.label(tr("Column:"));
                        ui.add(egui::DragValue::new(col).range(1..=spec.cols));
                    });
                });
            }
            let fill = if *merge {
                LabelFill::Merge
            } else if *single {
                LabelFill::Single(address.clone(), row.saturating_sub(1), col.saturating_sub(1))
            } else {
                LabelFill::Full(address.clone())
            };
            let choice = if *merge { buttons(ui, &["OK", "Cancel"]).map(|b| if b == 0 { 2 } else { 9 }) } else { buttons(ui, &["New Document", "Print", "Cancel"]).map(|b| [0, 1, 9][b]) };
            if let Some(c) = choice {
                if c != 9 {
                    cmds.push(Cmd::Mail(MailCmd::ApplyLabels(*product, fill.clone(), c)));
                }
                close = true;
            }
        }),
        Dlg::List { list, path } => modal("new-list", 760.0, "New Address List", &mut |ui| {
            ui.label(egui::RichText::new(tr("Type recipient information in the table. Click a heading to rename it.")).color(pal().text_dim));
            egui::ScrollArea::both().max_height(360.0).show(ui, |ui| {
                egui::Grid::new("list-grid").striped(true).spacing([4.0, 3.0]).show(ui, |ui| {
                    ui.label("");
                    let mut remove_col = None;
                    for (c, h) in list.headers.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(h).desired_width(110.0).font(egui::TextStyle::Button));
                            if ui.small_button("×").on_hover_text(tr("Delete Column")).clicked() {
                                remove_col = Some(c);
                            }
                        });
                    }
                    ui.end_row();
                    let mut remove_row = None;
                    for (r, row) in list.rows.iter_mut().enumerate() {
                        if ui.small_button("×").on_hover_text(tr("Delete Entry")).clicked() {
                            remove_row = Some(r);
                        }
                        for cell in row.iter_mut() {
                            ui.add(egui::TextEdit::singleline(cell).desired_width(130.0));
                        }
                        ui.end_row();
                    }
                    if let Some(c) = remove_col {
                        list.headers.remove(c);
                        for r in &mut list.rows {
                            if c < r.len() {
                                r.remove(c);
                            }
                        }
                    }
                    if let Some(r) = remove_row {
                        list.rows.remove(r);
                        list.included.remove(r);
                    }
                });
            });
            ui.horizontal(|ui| {
                if ui.button(tr("New Entry")).clicked() {
                    list.rows.push(vec![String::new(); list.headers.len()]);
                    list.included.push(true);
                }
                if ui.button(tr("Add Column")).clicked() {
                    list.headers.push(tf("Field {}", &[&(list.headers.len() + 1)]));
                    for r in &mut list.rows {
                        r.push(String::new());
                    }
                }
            });
            if let Some(b) = buttons(ui, &["Save and Use…", "Cancel"]) {
                if b == 0 {
                    // Drop empty entries, then save as CSV.
                    let mut l = list.clone();
                    let keep: Vec<bool> = l.rows.iter().map(|r| r.iter().any(|c| !c.trim().is_empty())).collect();
                    let mut k = keep.iter();
                    l.rows.retain(|_| *k.next().unwrap());
                    l.included = vec![true; l.rows.len()];
                    let target = path.clone().or_else(|| rfd::FileDialog::new().set_file_name(format!("{}.csv", tr("Recipients"))).add_filter("CSV", &["csv"]).save_file());
                    if let Some(p) = target {
                        let p = if p.extension().is_none() { p.with_extension("csv") } else { p };
                        match std::fs::write(&p, l.to_csv()) {
                            Ok(()) => {
                                cmds.push(Cmd::Mail(MailCmd::SetRecipients(l, Some(p))));
                                close = true;
                            }
                            Err(e) => app.dialog = Dialog::Message(tr("Couldn't save the list").into(), e.to_string()),
                        }
                    }
                } else {
                    close = true;
                }
            }
        }),
        Dlg::Recipients { filter, sort } => {
            let mut edit = false;
            if let Some(r) = app.mail.recipients.as_mut() {
                let r_headers = r.headers.clone();
                egui::Modal::new(egui::Id::NULL.with("recipients")).show(ctx, |ui| {
                    ui.set_width(820.0);
                    ui.heading(tr("Mail Merge Recipients"));
                    ui.label(egui::RichText::new(tr("This is the list of recipients that will be used in your merge. Clear a box to leave someone out.")).color(pal().text_dim));
                    if let Some(src) = &r.source {
                        ui.label(egui::RichText::new(tf("Data source: {}", &[&src.display()])).small());
                    }
                    ui.horizontal(|ui| {
                        ui.label(tr("Filter:"));
                        ui.add(egui::TextEdit::singleline(filter).desired_width(240.0).hint_text(tr("show entries containing…")));
                        if ui.button(tr("Select All")).clicked() {
                            r.included.iter_mut().for_each(|x| *x = true);
                        }
                        if ui.button(tr("Clear All")).clicked() {
                            r.included.iter_mut().for_each(|x| *x = false);
                        }
                    });
                    let mut order: Vec<usize> = (0..r.rows.len()).filter(|&i| filter.is_empty() || r.rows[i].iter().any(|c| c.to_lowercase().contains(&filter.to_lowercase()))).collect();
                    if let Some((c, desc)) = *sort {
                        order.sort_by(|a, b| {
                            let o = r.rows[*a].get(c).cmp(&r.rows[*b].get(c));
                            if desc { o.reverse() } else { o }
                        });
                    }
                    egui::ScrollArea::both().max_height(380.0).show(ui, |ui| {
                        egui::Grid::new("rcpt-grid").striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                            ui.label("✓");
                            for (c, h) in r_headers.iter().enumerate() {
                                let arrow = match *sort {
                                    Some((sc, d)) if sc == c => if d { " ▼" } else { " ▲" },
                                    _ => "",
                                };
                                if ui.add(egui::Button::new(egui::RichText::new(format!("{h}{arrow}")).strong()).frame(false)).on_hover_text(tr("Sort")).clicked() {
                                    *sort = Some((c, matches!(*sort, Some((sc, false)) if sc == c)));
                                }
                            }
                            ui.end_row();
                            for i in order {
                                if let Some(inc) = r.included.get_mut(i) {
                                    ui.checkbox(inc, "");
                                }
                                for cell in &r.rows[i] {
                                    ui.label(cell.as_str());
                                }
                                ui.end_row();
                            }
                        });
                    });
                    let n = r.included.iter().filter(|x| **x).count();
                    ui.label(tf("{} of {} recipients selected", &[&n, &r.rows.len()]));
                    let can_edit = r.source.as_ref().is_some_and(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv")));
                    match buttons(ui, if can_edit { &["OK", "Edit List…"] } else { &["OK"] }) {
                        Some(0) => close = true,
                        Some(_) => {
                            edit = true;
                            close = true;
                        }
                        None => {}
                    }
                });
                if edit {
                    let list = r.clone();
                    let path = r.source.clone();
                    app.mail.dlg = Some(Dlg::List { list, path });
                    app.layout_dirty = true;
                    return;
                }
                if close {
                    app.layout_dirty = true;
                }
            } else {
                close = true;
            }
        }
        Dlg::AddressBlock { name, company, country } => {
            let instr = mailmerge::addressblock_instr(*name, *company, *country);
            let preview = sample(app, &instr);
            modal("addressblock", 460.0, "Insert Address Block", &mut |ui| {
                ui.label(tr("Insert recipient's name in this format:"));
                egui::ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
                    for (i, (label, _)) in mailmerge::NAME_FORMATS.iter().enumerate() {
                        ui.radio_value(name, i, *label);
                    }
                });
                ui.checkbox(company, tr("Insert company name"));
                ui.checkbox(country, tr("Insert country or region in the address"));
                ui.add_space(6.0);
                ui.label(egui::RichText::new(tr("Preview")).strong());
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_min_size(vec2(420.0, 80.0));
                    ui.label(if preview.is_empty() { tr("(select recipients to see a preview)").to_string() } else { preview.clone() });
                });
                if ui.link(tr("Match Fields…")).clicked() {
                    cmds.push(Cmd::Mail(MailCmd::MatchFields));
                    close = true;
                }
                if let Some(b) = buttons(ui, &["OK", "Cancel"]) {
                    if b == 0 {
                        cmds.push(Cmd::Mail(MailCmd::InsertInstr(instr.clone(), "«AddressBlock»".into())));
                    }
                    close = true;
                }
            })
        }
        Dlg::Greeting { salutation, name, punct, invalid } => {
            let instr = mailmerge::greetingline_instr(tr(SALUTATIONS[*salutation]), *name, PUNCT[*punct], tr(INVALID[*invalid]));
            let preview = sample(app, &instr);
            modal("greeting", 460.0, "Insert Greeting Line", &mut |ui| {
                ui.label(tr("Greeting line format:"));
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("gl-sal").width(90.0).selected_text(if SALUTATIONS[*salutation].is_empty() { tr("(none)") } else { tr(SALUTATIONS[*salutation]) }).show_ui(ui, |ui| {
                        for (i, s) in SALUTATIONS.iter().enumerate() {
                            ui.selectable_value(salutation, i, if s.is_empty() { tr("(none)") } else { tr(s) });
                        }
                    });
                    egui::ComboBox::from_id_salt("gl-name").width(170.0).selected_text(GREETING_NAMES[*name]).show_ui(ui, |ui| {
                        for (i, s) in GREETING_NAMES.iter().enumerate() {
                            ui.selectable_value(name, i, *s);
                        }
                    });
                    egui::ComboBox::from_id_salt("gl-punct").width(60.0).selected_text(if PUNCT[*punct].is_empty() { tr("(none)") } else { PUNCT[*punct] }).show_ui(ui, |ui| {
                        for (i, s) in PUNCT.iter().enumerate() {
                            ui.selectable_value(punct, i, if s.is_empty() { tr("(none)") } else { s });
                        }
                    });
                });
                ui.label(tr("Greeting line for invalid recipient names:"));
                egui::ComboBox::from_id_salt("gl-inv").width(260.0).selected_text(tr(INVALID[*invalid])).show_ui(ui, |ui| {
                    for (i, s) in INVALID.iter().enumerate() {
                        ui.selectable_value(invalid, i, tr(s));
                    }
                });
                ui.add_space(6.0);
                ui.label(egui::RichText::new(tr("Preview")).strong());
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_min_size(vec2(420.0, 30.0));
                    ui.label(if preview.is_empty() { tr("(select recipients to see a preview)").to_string() } else { preview.clone() });
                });
                if let Some(b) = buttons(ui, &["OK", "Cancel"]) {
                    if b == 0 {
                        cmds.push(Cmd::Mail(MailCmd::InsertInstr(instr.clone(), "«GreetingLine»".into())));
                    }
                    close = true;
                }
            })
        }
        Dlg::Rule { kind, name, prompt, default, field, op, value, then, els } => {
            let titles = ["Insert Word Field: Ask", "Insert Word Field: Fill-in", "Insert Word Field: IF", "", "", "", "Insert Word Field: Next Record If", "Insert Word Field: Set", "Insert Word Field: Skip Record If"];
            let k = *kind as usize;
            modal("rule", 460.0, titles[k], &mut |ui| {
                let q = |s: &str| s.replace('"', "\\\"");
                let mut result: Option<MailCmd> = None;
                match k {
                    0 | 1 | 7 => {
                        egui::Grid::new("rule-g").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                            if k != 1 {
                                ui.label(tr("Bookmark:"));
                                ui.add(egui::TextEdit::singleline(name).desired_width(240.0));
                                ui.end_row();
                            }
                            if k != 7 {
                                ui.label(tr("Prompt:"));
                                ui.add(egui::TextEdit::singleline(prompt).desired_width(240.0));
                                ui.end_row();
                            }
                            ui.label(tr(if k == 7 { "Value:" } else { "Default text:" }));
                            ui.add(egui::TextEdit::singleline(default).desired_width(240.0));
                            ui.end_row();
                        });
                        let bm: String = name.chars().filter(|c| c.is_alphanumeric() || *c == '_').collect();
                        let instr = match k {
                            0 => format!("ASK {bm} \"{}\" \\d \"{}\"", q(prompt), q(default)),
                            1 => format!("FILLIN \"{}\" \\d \"{}\"", q(prompt), q(default)),
                            _ => format!("SET {bm} \"{}\"", q(default)),
                        };
                        let shown = if k == 1 { default.clone() } else { String::new() };
                        if (k == 1 || !bm.is_empty()) && let Some(0) = buttons(ui, &["OK", "Cancel"]).inspect(|_| close = true) {
                            result = Some(MailCmd::InsertInstr(instr, shown));
                        } else if k != 1 && bm.is_empty() {
                            ui.label(egui::RichText::new(tr("Type a bookmark name.")).color(pal().text_dim));
                            if buttons(ui, &["Cancel"]).is_some() {
                                close = true;
                            }
                        }
                    }
                    _ => {
                        egui::Grid::new("rule-if").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                            ui.label(tr("Field name:"));
                            column_combo(ui, "rule-field", &cols, field, None);
                            ui.end_row();
                            ui.label(tr("Comparison:"));
                            egui::ComboBox::from_id_salt("rule-op").width(200.0).selected_text(tr(OPS[*op].0)).show_ui(ui, |ui| {
                                for (i, (l, _)) in OPS.iter().enumerate() {
                                    ui.selectable_value(op, i, tr(l));
                                }
                            });
                            ui.end_row();
                            ui.label(tr("Compare to:"));
                            ui.add(egui::TextEdit::singleline(value).desired_width(200.0));
                            ui.end_row();
                            if k == 2 {
                                ui.label(tr("Insert this text:"));
                                ui.add(egui::TextEdit::singleline(then).desired_width(200.0));
                                ui.end_row();
                                ui.label(tr("Otherwise insert this text:"));
                                ui.add(egui::TextEdit::singleline(els).desired_width(200.0));
                                ui.end_row();
                            }
                        });
                        if field.is_empty() {
                            ui.label(egui::RichText::new(tr("Select recipients first to choose a field.")).color(pal().text_dim));
                        }
                        let kw = match k {
                            2 => "IF",
                            6 => "NEXTIF",
                            _ => "SKIPIF",
                        };
                        let tail = if k == 2 { format!(" {} \"{}\" \"{}\" \"{}\"", OPS[*op].1, q(value), q(then), q(els)) } else { format!(" {} \"{}\"", OPS[*op].1, q(value)) };
                        let shown = match k {
                            2 => then.clone(),
                            6 => "«Next Record If…»".into(),
                            _ => "«Skip Record If…»".into(),
                        };
                        if let Some(b) = buttons(ui, &["OK", "Cancel"]) {
                            if b == 0 && !field.is_empty() {
                                result = Some(MailCmd::InsertNested(nested_xml(kw, field, &tail, &shown)));
                            }
                            close = true;
                        }
                    }
                }
                if let Some(r) = result {
                    cmds.push(Cmd::Mail(r));
                }
            })
        }
        Dlg::Match(map) => modal("match", 480.0, "Match Fields", &mut |ui| {
            ui.label(egui::RichText::new(tr("Address Block and Greeting Line use these fields. Pick the column of your list that holds each one.")).color(pal().text_dim));
            egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                egui::Grid::new("match-g").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
                    for f in mailmerge::ADDRESS_FIELDS {
                        ui.label(tr(f));
                        let mut cur = map.iter().find(|(s, _)| s == f).map(|(_, c)| c.clone()).unwrap_or_default();
                        let before = cur.clone();
                        column_combo(ui, &format!("match-{f}"), &cols, &mut cur, Some("(not matched)"));
                        if cur != before {
                            map.retain(|(s, _)| s != f);
                            if !cur.is_empty() {
                                map.push((f.to_string(), cur));
                            }
                        }
                        ui.end_row();
                    }
                });
            });
            if let Some(b) = buttons(ui, &["OK", "Cancel"]) {
                if b == 0 {
                    cmds.push(Cmd::Mail(MailCmd::SetMapping(map.clone())));
                }
                close = true;
            }
        }),
        Dlg::Find { text, col } => modal("find-rcpt", 400.0, "Find Entry", &mut |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("Find:"));
                ui.add(egui::TextEdit::singleline(text).desired_width(280.0));
            });
            ui.horizontal(|ui| {
                ui.radio_value(col, None, tr("All fields"));
                if ui.radio(col.is_some(), tr("This field:")).clicked() && col.is_none() {
                    *col = Some(0);
                }
                let mut name = col.and_then(|c| cols.get(c).cloned()).unwrap_or_default();
                column_combo(ui, "find-col", &cols, &mut name, None);
                if !name.is_empty() {
                    *col = cols.iter().position(|c| *c == name);
                }
            });
            if let Some(b) = buttons(ui, &["Find Next", "Cancel"]) {
                if b == 0
                    && let Some(r) = &app.mail.recipients
                {
                    let order = r.included_rows();
                    let n = order.len();
                    let t = text.to_lowercase();
                    let hit = (1..=n).map(|d| (app.mail.record + d) % n.max(1)).find(|&i| {
                        let row = &r.rows[order[i]];
                        match col {
                            Some(c) => row.get(*c).is_some_and(|v| v.to_lowercase().contains(&t)),
                            None => row.iter().any(|v| v.to_lowercase().contains(&t)),
                        }
                    });
                    match hit {
                        Some(i) => cmds.push(Cmd::Mail(MailCmd::GoToRecord(i))),
                        None => app.dialog = Dialog::Message(tr("Find Entry").into(), tr("No matching recipient was found.").into()),
                    }
                } else {
                    close = true;
                }
            }
        }),
        Dlg::Finish(what, o) => {
            let titles = ["Merge to New Document", "Merge to Printer", "Merge to Separate Files", "Merge to E-mail Files"];
            let n = app.mail.recipients.as_ref().map(|r| r.included_rows().len()).unwrap_or(0);
            let w = *what as usize;
            modal("finish", 420.0, titles[w], &mut |ui| {
                ui.label(egui::RichText::new(tr("Merge records")).strong());
                ui.radio_value(&mut o.which, 0, tf("All ({})", &[&n]));
                ui.radio_value(&mut o.which, 1, tr("Current record"));
                ui.horizontal(|ui| {
                    ui.radio_value(&mut o.which, 2, tr("From:"));
                    ui.add(egui::DragValue::new(&mut o.from).range(1..=n.max(1)));
                    ui.label(tr("To:"));
                    ui.add(egui::DragValue::new(&mut o.to).range(1..=n.max(1)));
                });
                if w == 2 {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(tr("Name files after:"));
                        column_combo(ui, "fin-name", &cols, &mut o.name_col, Some("(numbered)"));
                    });
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut o.pdf, false, tr("Word documents (.docx)"));
                        ui.radio_value(&mut o.pdf, true, "PDF");
                    });
                }
                if w == 3 {
                    ui.add_space(6.0);
                    egui::Grid::new("fin-mail").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                        ui.label(tr("To:"));
                        column_combo(ui, "fin-to", &cols, &mut o.to_col, None);
                        ui.end_row();
                        ui.label(tr("Subject line:"));
                        ui.add(egui::TextEdit::singleline(&mut o.subject).desired_width(200.0));
                        ui.end_row();
                    });
                    ui.label(egui::RichText::new(tr("Each message is saved as an .eml file that your e-mail program can open and send.")).small().color(pal().text_dim));
                }
                if let Some(b) = buttons(ui, &["OK", "Cancel"]) {
                    if b == 0 {
                        cmds.push(Cmd::Mail(MailCmd::DoFinish(*what, o.clone())));
                    }
                    close = true;
                }
            })
        }
    }
    if !close && app.mail.dlg.is_none() {
        app.mail.dlg = Some(dlg);
    }
}

/// A rule field with a merge field nested in its instructions: `{ IF { MERGEFIELD X } = "a" "b" "c" }`.
fn nested_xml(kw: &str, field: &str, tail: &str, shown: &str) -> String {
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let r = |inner: String| format!("<w:r>{inner}</w:r>");
    let mut x = String::new();
    x.push_str(&r(r#"<w:fldChar w:fldCharType="begin"/>"#.into()));
    x.push_str(&r(format!(r#"<w:instrText xml:space="preserve"> {kw} </w:instrText>"#)));
    x.push_str(&r(r#"<w:fldChar w:fldCharType="begin"/>"#.into()));
    x.push_str(&r(format!(r#"<w:instrText xml:space="preserve"> {} </w:instrText>"#, esc(&mailmerge::mergefield_instr(field)))));
    x.push_str(&r(r#"<w:fldChar w:fldCharType="separate"/>"#.into()));
    x.push_str(&r(format!(r#"<w:t>«{}»</w:t>"#, esc(field))));
    x.push_str(&r(r#"<w:fldChar w:fldCharType="end"/>"#.into()));
    x.push_str(&r(format!(r#"<w:instrText xml:space="preserve">{}</w:instrText>"#, esc(tail))));
    x.push_str(&r(r#"<w:fldChar w:fldCharType="separate"/>"#.into()));
    if !shown.is_empty() {
        x.push_str(&r(format!(r#"<w:t xml:space="preserve">{}</w:t>"#, esc(shown))));
    }
    x.push_str(&r(r#"<w:fldChar w:fldCharType="end"/>"#.into()));
    x
}
