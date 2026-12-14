//! Test documents for the Styling Brush art pack (Part A): a page with icicles under the title
//! and a frame, one page per frame, and every page-number ornament around a live page number.
//!
//! cargo run --release --example make_ornaments -- <out_dir>
use rusty_document_writer::document::Document;
use rusty_document_writer::fonts::FontDb;
use rusty_document_writer::layout::{layout_document, LayoutOptions};
use rusty_document_writer::ornaments::KINDS;
use rusty_document_writer::pagenum;
use rusty_document_writer::pagestyle::PageBox;
use rusty_document_writer::paint::Stroke;
use rusty_document_writer::{model, xml};

const TEXT: &str = "Between the gears of the old tower clock, the keeper found a note that had not been there the night before.";

fn doc_with(title: &str) -> Document {
    let mut doc = Document::new_blank();
    let mut b = format!(r#"<w:p><w:pPr><w:pStyle w:val="Title"/></w:pPr><w:r><w:t>{title}</w:t></w:r></w:p>"#);
    for _ in 0..4 {
        b.push_str(&format!("<w:p><w:r><w:t>{TEXT}</w:t></w:r></w:p>"));
    }
    let x = format!(r#"<w:body xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{b}</w:body>"#);
    doc.body = model::parse_blocks(&xml::parse_str(&x).unwrap().root);
    doc.insert_page_number(pagenum::style("plain_center").unwrap(), pagenum::Place::Bottom);
    doc
}

fn main() {
    let out = std::path::PathBuf::from(std::env::args().nth(1).expect("usage: make_ornaments <out_dir>"));
    std::fs::create_dir_all(&out).unwrap();
    let fonts = FontDb::load_system();
    let page = PageBox { w: 612.0, h: 792.0, margins: (72.0, 72.0, 72.0, 72.0) };
    let save = |mut doc: Document, name: &str| {
        let l = layout_document(&doc, &fonts, &LayoutOptions::default());
        doc.sync_paint(&l);
        doc.save_as(&out.join(name)).unwrap();
        println!("{}", out.join(name).display());
    };
    for (id, name, group) in KINDS {
        let mut doc = doc_with(name);
        match *group {
            "Winter" => {
                // A band across the top of the page, under the title.
                let pts: Vec<(f32, f32)> = (0..=30).map(|i| (i as f32 / 30.0 * 612.0, 30.0 + (i as f32 * 0.7).sin() * 8.0)).collect();
                doc.paint_stroke(0, None, Stroke { erase: false, r: 38.0, pts }, &page);
            }
            "Frames" => {
                doc.paint_stroke(0, None, Stroke { erase: false, r: 30.0, pts: vec![(60.0, 60.0), (552.0, 60.0), (552.0, 732.0), (60.0, 732.0)] }, &page);
            }
            _ => {
                // Around the page number (bottom centre).
                doc.paint_stroke(0, None, Stroke { erase: false, r: 30.0, pts: vec![(306.0, 749.0)] }, &page);
            }
        }
        doc.set_layer_effect(0, 0, Some(id), &page);
        save(doc, &format!("{}.docx", id.replace(':', "-")));
    }
}
