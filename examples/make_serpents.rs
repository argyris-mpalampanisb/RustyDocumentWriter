//! Test documents for the Styling Brush serpents: one document per serpent, a long stroke from
//! the bottom-left corner up toward the title, and a coiled one on a dab at the top right.
//!
//! cargo run --release --example make_serpents -- <out_dir>
use rusty_document_writer::document::Document;
use rusty_document_writer::paint::Stroke;
use rusty_document_writer::pagestyle::PageBox;
use rusty_document_writer::serpents;
use rusty_document_writer::fonts::FontDb;
use rusty_document_writer::layout::{layout_document, LayoutOptions};
use rusty_document_writer::{model, xml};

const TEXT: &str = "The keeper of the old lighthouse swore that something long and patient lived among the rocks below the lamp room.";

fn main() {
    let out = std::path::PathBuf::from(std::env::args().nth(1).expect("usage: make_serpents <out_dir>"));
    std::fs::create_dir_all(&out).unwrap();
    let fonts = FontDb::load_system();
    let page = PageBox { w: 612.0, h: 792.0, margins: (72.0, 72.0, 72.0, 72.0) };
    for (id, name) in serpents::KINDS {
        let mut doc = Document::new_blank();
        let mut b = format!(r#"<w:p><w:pPr><w:pStyle w:val="Title"/></w:pPr><w:r><w:t>{name}</w:t></w:r></w:p>"#);
        for _ in 0..3 {
            b.push_str(&format!("<w:p><w:r><w:t>{TEXT}</w:t></w:r></w:p>"));
        }
        let x = format!(r#"<w:body xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{b}</w:body>"#);
        doc.body = model::parse_blocks(&xml::parse_str(&x).unwrap().root);
        // From the bottom-left corner, winding up toward the title.
        let pts: Vec<(f32, f32)> = (0..=40)
            .map(|i| {
                let t = i as f32 / 40.0;
                (40.0 + t * 300.0 + (t * 9.0).sin() * 30.0, 760.0 - t * 520.0)
            })
            .collect();
        doc.paint_stroke(0, None, Stroke { erase: false, r: 26.0, pts }, &page);
        doc.set_layer_effect(0, 0, Some(id), &page);
        // A coiled one (or for the Ouroboros a ring) at the top right.
        doc.paint_stroke(0, None, Stroke { erase: false, r: 62.0, pts: vec![(480.0, 560.0)] }, &page);
        doc.set_layer_effect(0, 1, Some(id), &page);
        // Anchor the painted picture on its page, as the editor does after each layout.
        let l = layout_document(&doc, &fonts, &LayoutOptions::default());
        doc.sync_paint(&l);
        let name = format!("{}.docx", id.trim_start_matches("serpent:"));
        doc.save_as(&out.join(&name)).unwrap();
        println!("{}", out.join(name).display());
    }
}
