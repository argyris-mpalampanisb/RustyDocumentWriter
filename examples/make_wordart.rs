//! Inserts one WordArt per built-in style, each followed by body text so the
//! top-and-bottom wrapping is visible, then one per Transform preset (`--transforms` for only
//! those; `--header` adds one to the page header; `--rotate DEG` turns every body WordArt):
//! `cargo run --example make_wordart -- out.docx [--transforms] [--header] [--rotate DEG]`

use rusty_document_writer::document::Document;
use rusty_document_writer::edit;
use rusty_document_writer::fonts::FontDb;
use rusty_document_writer::wordart::{self, WordArt, STYLES};

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "wordart.docx".into());
    let only_transforms = std::env::args().any(|a| a == "--transforms");
    let fonts = FontDb::load_system();
    let mut doc = Document::new_blank();
    let mut at = edit::start_of_doc(&doc);
    for (i, st) in STYLES.iter().enumerate().filter(|_| !only_transforms) {
        let art = WordArt { style: i, text: st.name.to_string(), font: "Arial".into(), size: 40.0, ..Default::default() };
        let id = doc.next_drawing_id();
        at = edit::insert_item(&mut doc, &at, wordart::run_item(&art, &fonts, id, None), None);
        at = edit::insert_text(&mut doc, &at, "Body text flows below the WordArt and never runs underneath it.", None);
        at = edit::split_paragraph(&mut doc, &at);
    }
    // Every Transform preset, in styles that show the effects bending with the text.
    for (k, (prst, name)) in rusty_document_writer::layout::warp::PRESETS.iter().enumerate() {
        let art = WordArt { style: [0, 1, 2, 4, 11][k % 5], text: name.to_string(), font: "Arial".into(), size: 32.0, warp: prst.to_string() };
        let id = doc.next_drawing_id();
        at = edit::insert_item(&mut doc, &at, wordart::run_item(&art, &fonts, id, None), None);
        at = edit::insert_text(&mut doc, &at, &format!("{prst}: body text below."), None);
        at = edit::split_paragraph(&mut doc, &at);
    }
    let args: Vec<String> = std::env::args().collect();
    if let Some(deg) = args.iter().position(|a| a == "--rotate").and_then(|i| args.get(i + 1)).and_then(|v| v.parse::<f32>().ok()) {
        // Each body WordArt starts its own paragraph.
        for p in 0..doc.body.len() {
            doc.transform_object(&[p], 0, Some(deg), None, None);
        }
    }
    if std::env::args().any(|a| a == "--header") {
        let rid = doc.header_to_edit(false);
        if let Some(hf) = doc.header_footers.get_mut(&rid)
            && hf.blocks.is_empty()
        {
            hf.blocks.push(rusty_document_writer::model::Block::Paragraph(rusty_document_writer::model::Paragraph::with_style("Header")));
        }
        let art = WordArt { style: 4, text: "Header Art".into(), font: "Arial".into(), size: 28.0, warp: "textWave1".into() };
        let id = doc.next_drawing_id();
        let at = edit::Pos { story: rusty_document_writer::layout::Story::HeaderFooter(rid), path: vec![0], off: 0 };
        edit::insert_item(&mut doc, &at, wordart::run_item(&art, &fonts, id, None), None);
    }
    doc.save_as(std::path::Path::new(&out)).expect("save");
    println!("saved {out}");
}
