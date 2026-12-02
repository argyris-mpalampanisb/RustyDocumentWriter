//! Writes a document that uses every References & Review feature: table of contents,
//! footnotes and endnotes, captions with a table of figures, cross-references, an index,
//! a table of authorities, citations with a bibliography, links, bookmarks, comments and
//! tracked changes. `cargo run --release --example make_review -- out.docx [protected.docx]`

use rusty_document_writer::citations::Source;
use rusty_document_writer::document::Document;
use rusty_document_writer::edit::{self, Pos};
use rusty_document_writer::fonts::FontDb;
use rusty_document_writer::layout::Story;
use rusty_document_writer::references::{LinkTarget, TocOptions, XrefKind, XrefShow};

fn para(doc: &mut Document, text: &str, style: Option<&str>) -> Pos {
    let n = doc.body.len();
    let end = Pos::body(vec![n - 1], edit::para_len(doc, &Story::Body, &[n - 1]));
    let at = if n == 1 && edit::para_len(doc, &Story::Body, &[0]) == 0 { end } else { edit::split_paragraph(doc, &end) };
    let e = edit::insert_text(doc, &at, text, None);
    if let Some(s) = style {
        edit::format_paras(doc, &e, &e, &|ppr| edit::set_style(ppr, s));
    }
    e
}

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "review.docx".into());
    let fonts = FontDb::load_system();
    let mut doc = Document::new_blank();
    doc.author = "Reviewer".into();
    para(&mut doc, "Introduction", Some("Heading1"));
    let p = para(&mut doc, "Apples are the subject of this report, as Smith v. Jones made clear.", None);
    doc.mark_index_entry(&Pos { off: 6, ..p.clone() }, "Apples", "", None);
    doc.mark_citation(&p, "Smith v. Jones, 1 U.S. 1 (1999)", "Smith v. Jones", 1);
    let at = doc.insert_note(&Pos { off: 6, ..p.clone() }, false);
    edit::insert_text(&mut doc, &at, "Mostly red ones.", None);
    let at = doc.insert_note(&Pos { off: 20, ..p }, true);
    edit::insert_text(&mut doc, &at, "See the appendix.", None);
    para(&mut doc, "Methods", Some("Heading1"));
    para(&mut doc, "A picture would go here.", None);
    let last = doc.body.len() - 1;
    doc.insert_caption(&Pos::body(vec![last], 0), "Figure", "The orchard", false, false, &fonts);
    let p = para(&mut doc, "Results are in ", None);
    let mut src = Source { kind: "Book".into(), authors: vec![("Smith".into(), "John".into())], ..Default::default() };
    src.set("Title", "Orchards");
    src.set("Year", "2020");
    src.set("City", "London");
    src.set("Publisher", "Penguin");
    src.tag = src.make_tag(&[]);
    doc.save_source(&src);
    let p = doc.insert_citation(&p, &src.tag);
    let p = edit::insert_text(&mut doc, &p, ". See ", None);
    let target = rusty_document_writer::references::xref_targets(&doc, XrefKind::Caption, "Figure")[0].1.clone();
    let p = doc.insert_cross_reference(&p, XrefKind::Caption, &target, XrefShow::Number, true, &fonts);
    let p = edit::insert_text(&mut doc, &p, " and ", None);
    let end = doc.insert_hyperlink(&p, &p, "the website", &LinkTarget::Url("https://example.com".into()));
    edit::insert_text(&mut doc, &end, ".", None);
    let p = para(&mut doc, "This sentence has a comment.", None);
    doc.add_comment(&Pos { off: 20, ..p.clone() }, &Pos { off: 27, ..p.clone() }, "Is this right?", "RV");
    doc.add_bookmark("Conclusion", &Pos { off: 0, ..p.clone() }, &Pos { off: 4, ..p });
    // Tracked changes.
    doc.set_track_revisions(true);
    let p = para(&mut doc, "Tracked text.", None);
    let at = edit::insert_text(&mut doc, &Pos { off: 8, ..p.clone() }, "new ", None);
    edit::delete_range(&mut doc, &Pos { off: 0, ..at.clone() }, &Pos { off: 8, ..at });
    doc.set_track_revisions(false);
    let n = doc.body.len();
    doc.insert_toc(0, &TocOptions::default(), &fonts);
    doc.insert_table_of_figures(1, "Figure", &fonts);
    let _ = n;
    let end = doc.body.len();
    doc.insert_toa(end, None, &fonts);
    let end = doc.body.len();
    doc.insert_bibliography(end, Some("References"));
    let end = doc.body.len();
    doc.insert_index(end, 2, &fonts);
    doc.update_fields(&fonts);
    doc.save_as(std::path::Path::new(&out)).expect("save");
    println!("wrote {out}");
    if let Some(out2) = std::env::args().nth(2) {
        doc.set_protection(Some(("readOnly", "secret")));
        doc.save_as(std::path::Path::new(&out2)).expect("save");
        println!("wrote {out2}");
    }
}
