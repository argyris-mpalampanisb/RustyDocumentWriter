//! Copy and paste with formatting (`clipboard`): what a copy keeps and where a paste puts it.

use rusty_document_writer::clipboard::{self, PasteMode};
use rusty_document_writer::document::Document;
use rusty_document_writer::edit::{self, Pos};
use rusty_document_writer::model::{Block, RunItem};
use rusty_document_writer::xml::Element;

fn bold_red() -> Element {
    let mut r = Element::new("w:rPr");
    r.children.push(rusty_document_writer::xml::Node::Element(Element::new("w:b")));
    r.children.push(rusty_document_writer::xml::Node::Element(Element::new("w:color").with_attr("w:val", "C00000")));
    r
}

fn para_xml(doc: &Document, i: usize) -> String {
    rusty_document_writer::model::block_to_xml(&doc.body[i]).to_xml()
}

fn texts(doc: &Document) -> Vec<String> {
    doc.body.iter().map(|b| if let Block::Paragraph(p) = b { p.plain_text() } else { "<table>".into() }).collect()
}

/// "plain BOLD plain" / "second" with BOLD bold red.
fn sample() -> Document {
    let mut doc = Document::new_blank();
    let at = edit::start_of_doc(&doc);
    let at = edit::insert_text(&mut doc, &at, "plain ", None);
    let at = edit::insert_text(&mut doc, &at, "BOLD", Some(bold_red()));
    let at = edit::insert_text(&mut doc, &at, " plain", None);
    let at = edit::split_paragraph(&mut doc, &at);
    edit::insert_text(&mut doc, &at, "second", None);
    doc
}

#[test]
fn partial_copy_keeps_run_formatting() {
    let mut doc = sample();
    let f = doc.copy_fragment(&Pos::body(vec![0], 6), &Pos::body(vec![0], 10));
    assert_eq!(f.text, "BOLD");
    let end = doc.paste_fragment(&Pos::body(vec![1], 6), &f, PasteMode::KeepSource);
    assert_eq!(texts(&doc), vec!["plain BOLD plain", "secondBOLD"]);
    assert_eq!(end, Pos::body(vec![1], 10));
    let x = para_xml(&doc, 1);
    assert!(x.contains("<w:b/>") && x.contains("C00000"), "{x}");
}

#[test]
fn merge_formatting_keeps_emphasis_only() {
    let mut doc = sample();
    let f = doc.copy_fragment(&Pos::body(vec![0], 6), &Pos::body(vec![0], 10));
    doc.paste_fragment(&Pos::body(vec![1], 0), &f, PasteMode::Merge);
    let x = para_xml(&doc, 1);
    assert!(x.contains("<w:b/>") && !x.contains("C00000"), "{x}");
}

#[test]
fn multi_paragraph_paste_splits_and_rejoins() {
    let mut doc = sample();
    // "plain\nsec" pasted inside "second" after "s".
    let f = doc.copy_fragment(&Pos::body(vec![0], 11), &Pos::body(vec![1], 3));
    assert_eq!(f.text, "plain\nsec");
    let end = doc.paste_fragment(&Pos::body(vec![1], 1), &f, PasteMode::KeepSource);
    assert_eq!(texts(&doc), vec!["plain BOLD plain", "splain", "sececond"]);
    assert_eq!(end, Pos::body(vec![2], 3));
}

#[test]
fn whole_heading_brings_its_style_into_an_empty_paragraph() {
    let mut doc = sample();
    edit::format_paras(&mut doc, &Pos::body(vec![0], 0), &Pos::body(vec![0], 0), &|ppr| edit::set_style(ppr, "Heading1"));
    let f = doc.copy_fragment(&Pos::body(vec![0], 0), &Pos::body(vec![0], 16));
    let mut other = Document::new_blank();
    other.paste_fragment(&edit::start_of_doc(&other), &f, PasteMode::KeepSource);
    assert!(para_xml(&other, 0).contains("Heading1"), "{}", para_xml(&other, 0));
    // Into a paragraph that already has text, the text keeps that paragraph's style.
    let mut third = sample();
    third.paste_fragment(&Pos::body(vec![1], 2), &f, PasteMode::KeepSource);
    assert!(!para_xml(&third, 1).contains("Heading1"));
}

#[test]
fn tables_and_pictures_travel_to_another_document() {
    let mut doc = sample();
    let rid = doc.add_image(vec![0x89, b'P', b'N', b'G', 1, 2, 3], "png");
    let id = doc.next_drawing_id();
    let at = edit::insert_item(&mut doc, &Pos::body(vec![1], 0), RunItem::Drawing(edit::image_drawing(&rid, 40.0, 30.0, id, "Pic")), None);
    let _ = at;
    edit::insert_block_at(&mut doc, &Pos::body(vec![1], 7), Block::Table(edit::new_table(2, 2, 4000)));
    let n = doc.body.len();
    let last_len = if let Block::Paragraph(p) = &doc.body[n - 1] { p.char_len() } else { 0 };
    let f = doc.copy_fragment(&Pos::body(vec![1], 0), &Pos::body(vec![n - 1], last_len));
    assert!(f.blocks.iter().any(|b| matches!(b, Block::Table(_))), "the table is copied whole");
    assert_eq!(f.images.len(), 1);

    let mut other = Document::new_blank();
    other.add_image(vec![9, 9, 9], "png"); // so the new relationship id differs
    other.paste_fragment(&edit::start_of_doc(&other), &f, PasteMode::KeepSource);
    assert!(other.body.iter().any(|b| matches!(b, Block::Table(_))));
    let x = para_xml(&other, 0);
    let new_rid = x.split("r:embed=\"").nth(1).and_then(|s| s.split('"').next()).expect("picture pasted");
    let (_, data) = other.image_for(&other.main_part.clone(), new_rid).expect("picture's part was copied");
    assert_eq!(data.as_slice(), &[0x89, b'P', b'N', b'G', 1, 2, 3]);

    // Pasting twice gives each drawing its own id.
    let f2 = other.copy_fragment(&Pos::body(vec![0], 0), &Pos::body(vec![0], 1));
    let mut ids: Vec<String> = Vec::new();
    other.paste_fragment(&Pos::body(vec![0], 0), &f2, PasteMode::KeepSource);
    for i in 0..other.body.len() {
        let x = para_xml(&other, i);
        for part in x.split("docPr id=\"").skip(1) {
            ids.push(part.split('"').next().unwrap().to_string());
        }
    }
    let mut d = ids.clone();
    d.sort();
    d.dedup();
    assert!(ids.len() >= 2 && d.len() == ids.len(), "duplicate drawing ids: {ids:?}");
}

#[test]
fn bookmarks_and_tracked_deletions_stay_behind() {
    let mut doc = sample();
    doc.add_bookmark("Mark", &Pos::body(vec![0], 0), &Pos::body(vec![0], 5));
    doc.settings.track_revisions = true;
    edit::delete_range(&mut doc, &Pos::body(vec![0], 10), &Pos::body(vec![0], 16));
    doc.settings.track_revisions = false;
    let f = doc.copy_fragment(&Pos::body(vec![0], 0), &Pos::body(vec![0], 16));
    let x = rusty_document_writer::model::block_to_xml(&f.blocks[0]).to_xml();
    assert!(!x.contains("bookmark") && !x.contains("w:del") && !x.contains("delText"), "{x}");
    assert!(x.contains("BOLD"));
}

#[test]
fn only_our_own_clipboard_text_pastes_formatted() {
    let doc = sample();
    let f = doc.copy_fragment(&Pos::body(vec![0], 6), &Pos::body(vec![0], 10));
    clipboard::set(f);
    assert!(clipboard::matching("BOLD").is_some());
    assert!(clipboard::matching("something another program copied").is_none());
}

#[test]
fn a_copy_of_only_a_picture_still_has_clipboard_text() {
    let mut doc = sample();
    let rid = doc.add_image(vec![1, 2, 3], "png");
    let id = doc.next_drawing_id();
    edit::insert_item(&mut doc, &Pos::body(vec![1], 0), RunItem::Drawing(edit::image_drawing(&rid, 10.0, 10.0, id, "Pic")), None);
    // Plain text drops pictures, and empty text never reaches the system clipboard.
    let f = doc.copy_fragment(&Pos::body(vec![1], 0), &Pos::body(vec![1], 1));
    assert_eq!(f.text, clipboard::OBJECT_TEXT);
    let o = doc.copy_object(&rusty_document_writer::layout::Story::Body, &[1], 0).expect("object copy");
    assert_eq!(o.text, clipboard::OBJECT_TEXT);
    assert_eq!(o.images.len(), 1);
}

#[test]
fn html_from_other_programs_pastes_as_lists_links_and_pictures() {
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    let html = format!(
        "<h2>Notes</h2><ul><li>first <b>bold</b></li><li>second</li></ul><ol><li>step</li></ol><p>Visit <a href=\"https://example.invalid/\">the site</a>.<img src=\"data:image/png;base64,{png}\"></p>"
    );
    let f = clipboard::Fragment::from_html(&html).expect("html converts");
    let mut doc = Document::new_blank();
    doc.paste_fragment(&edit::start_of_doc(&doc), &f, PasteMode::KeepSource);
    assert_eq!(texts(&doc)[..4], ["Notes", "first bold", "second", "step"]);
    let all: String = (0..doc.body.len()).map(|i| para_xml(&doc, i)).collect();
    // Lists: real numbering ids (bullets and numbers are different lists), no placeholders.
    assert!(!all.contains("rdw-html"), "{all}");
    let ids: Vec<&str> = all.split("w:numId w:val=\"").skip(1).map(|s| s.split('"').next().unwrap()).collect();
    assert_eq!(ids.len(), 3);
    assert_eq!(ids[0], ids[1]);
    assert_ne!(ids[0], ids[2]);
    assert!(all.contains("Heading2"));
    // The link resolves to its URL in this document.
    let rid = all.split("w:hyperlink r:id=\"").nth(1).and_then(|s| s.split('"').next()).expect("link");
    assert_eq!(doc.hyperlink_target(&doc.main_part.clone(), rid).as_deref(), Some("https://example.invalid/"));
    // The picture's bytes are in this document.
    let prid = all.split("r:embed=\"").nth(1).and_then(|s| s.split('"').next()).expect("picture");
    assert!(doc.image_for(&doc.main_part.clone(), prid).is_some());
}

#[test]
fn links_copied_into_another_document_keep_their_target() {
    let html = "<p>A <a href=\"https://example.invalid/a\">link</a> here</p>";
    let f = clipboard::Fragment::from_html(html).unwrap();
    let mut src = Document::new_blank();
    src.paste_fragment(&edit::start_of_doc(&src), &f, PasteMode::KeepSource);
    // Copy it out of that document into a fresh one: the relationship is made again there.
    let n = texts(&src)[0].chars().count();
    let copy = src.copy_fragment(&Pos::body(vec![0], 0), &Pos::body(vec![0], n));
    let mut dst = Document::new_blank();
    dst.add_image(vec![1], "png"); // shifts relationship ids
    dst.paste_fragment(&edit::start_of_doc(&dst), &copy, PasteMode::KeepSource);
    let x = para_xml(&dst, 0);
    let rid = x.split("w:hyperlink r:id=\"").nth(1).and_then(|s| s.split('"').next()).expect("link");
    assert_eq!(dst.hyperlink_target(&dst.main_part.clone(), rid).as_deref(), Some("https://example.invalid/a"));
}
