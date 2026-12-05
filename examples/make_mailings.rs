//! Writes documents that use every Mailings feature: a form letter linked to a CSV recipient
//! list (Address Block, Greeting Line, merge fields, an IF rule, Merge Record #), its merged
//! result, a document with an envelope added, a label sheet and a mail merge label sheet.
//! `cargo run --release --example make_mailings -- out_dir`

use rusty_document_writer::document::Document;
use rusty_document_writer::edit::{self, Pos};
use rusty_document_writer::envelopes::{self, Envelope, LabelFill};
use rusty_document_writer::layout::Story;
use rusty_document_writer::mailmerge::{self, MainType, MergeSettings, Recipients};

fn para(doc: &mut Document, text: &str) -> Pos {
    let n = doc.body.len();
    let end = Pos::body(vec![n - 1], edit::para_len(doc, &Story::Body, &[n - 1]));
    let at = if n == 1 && edit::para_len(doc, &Story::Body, &[0]) == 0 { end } else { edit::split_paragraph(doc, &end) };
    edit::insert_text(doc, &at, text, None)
}

fn field(doc: &mut Document, at: &Pos, instr: &str) -> Pos {
    doc.insert_field(at, instr, &mailmerge::placeholder(instr))
}

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| ".".into()));
    std::fs::create_dir_all(&dir).unwrap();
    let csv = dir.join("recipients.csv");
    let list = "Title,First Name,Last Name,Company,Address,City,Postal Code,Country,Balance\r\n\
                Ms.,Anna,Papadopoulou,Olive Works,12 Ermou St,Athens,10563,Greece,120\r\n\
                Mr.,Nikos,Georgiou,,4 Tsimiski Ave,Thessaloniki,54624,Greece,0\r\n\
                Dr.,Jane,Smith,Acme Ltd,1 High Street,London,SW1A 1AA,United Kingdom,45.5\r\n";
    std::fs::write(&csv, list).unwrap();
    let r = Recipients::load(&csv).unwrap();

    // The form letter.
    let mut doc = Document::new_blank();
    let p = para(&mut doc, "");
    field(&mut doc, &p, &mailmerge::addressblock_instr(0, true, true));
    para(&mut doc, "");
    let p = para(&mut doc, "");
    field(&mut doc, &p, &mailmerge::greetingline_instr("Dear", 0, ",", "Dear Sir or Madam,"));
    let p = para(&mut doc, "Thank you for your order from ");
    let p = field(&mut doc, &p, "MERGEFIELD City");
    let p = edit::insert_text(&mut doc, &p, ". ", None);
    let p = doc.insert_field_xml(&p, &if_xml());
    let p = edit::insert_text(&mut doc, &p, " (letter ", None);
    let p = field(&mut doc, &p, "MERGEREC");
    edit::insert_text(&mut doc, &p, ")", None);
    para(&mut doc, "Kind regards,");
    let ms = MergeSettings { kind: Some(MainType::Letters), source: Some(csv.clone()), mapping: mailmerge::auto_map(&r.headers) };
    doc.set_merge_settings(&ms, Some(&r));
    doc.save_as(&dir.join("letter.docx")).unwrap();

    // Its merged result.
    let (mut merged, errors) = mailmerge::merge(&doc, &r, &ms.mapping, MainType::Letters, &r.included_rows());
    assert!(errors.is_empty(), "{errors:?}");
    merged.save_as(&dir.join("letters-merged.docx")).unwrap();

    // An envelope added to a document.
    let mut withenv = Document::new_blank();
    para(&mut withenv, "The letter itself starts here, on page 2.");
    withenv.add_envelope(&Envelope { delivery: "Ms. Anna Papadopoulou\n12 Ermou St\n10563 Athens\nGreece".into(), ret: "Olive Works\n1 Market Sq\nPatras".into(), ..Default::default() });
    withenv.save_as(&dir.join("envelope.docx")).unwrap();

    // A full sheet of labels, and a mail merge label sheet (merged too).
    let specs = envelopes::label_products();
    envelopes::labels_document(&specs[0], &LabelFill::Full("Olive Works\n1 Market Sq\nPatras".into())).save_as(&dir.join("labels.docx")).unwrap();
    let mut labels = envelopes::labels_document(&specs[0], &LabelFill::Merge);
    if let Some(rusty_document_writer::model::Block::Table(t)) = labels.body.first_mut() {
        let mut first = Document::new_blank();
        let p = Pos::body(vec![0], 0);
        first.insert_field(&p, &mailmerge::addressblock_instr(0, false, false), "«AddressBlock»");
        t.rows_mut().next().unwrap().cells_mut().next().unwrap().blocks = first.body.clone();
    }
    labels.update_labels();
    labels.set_merge_settings(&MergeSettings { kind: Some(MainType::Labels), ..ms.clone() }, Some(&r));
    labels.save_as(&dir.join("labels-merge.docx")).unwrap();
    let (mut lm, _) = mailmerge::merge(&labels, &r, &ms.mapping, MainType::Labels, &r.included_rows());
    lm.save_as(&dir.join("labels-merged.docx")).unwrap();
    println!("wrote {}", dir.display());
}

/// `{ IF { MERGEFIELD Balance } > 0 "Your balance is due." "Your account is settled." }`
fn if_xml() -> String {
    let r = |inner: &str| format!("<w:r>{inner}</w:r>");
    [
        r(r#"<w:fldChar w:fldCharType="begin"/>"#),
        r(r#"<w:instrText xml:space="preserve"> IF </w:instrText>"#),
        r(r#"<w:fldChar w:fldCharType="begin"/>"#),
        r(r#"<w:instrText xml:space="preserve"> MERGEFIELD Balance </w:instrText>"#),
        r(r#"<w:fldChar w:fldCharType="separate"/>"#),
        r("<w:t>«Balance»</w:t>"),
        r(r#"<w:fldChar w:fldCharType="end"/>"#),
        r(r#"<w:instrText xml:space="preserve"> &gt; 0 "Your balance is due." "Your account is settled."</w:instrText>"#),
        r(r#"<w:fldChar w:fldCharType="separate"/>"#),
        r(r#"<w:t>Your balance is due.</w:t>"#),
        r(r#"<w:fldChar w:fldCharType="end"/>"#),
    ]
    .concat()
}
