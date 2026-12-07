//! Layout timing on a long document: `cargo run --release --example layout_bench -- [paragraphs] [file.docx]`
//! Builds (or loads) a document, lays it out, then edits one paragraph in the middle and lays it out again,
//! the way the editor does after each keystroke. `BENCH_SAVE=out.docx` also saves the built document.

use rusty_document_writer::document::Document;
use rusty_document_writer::fonts::FontDb;
use rusty_document_writer::layout::{layout_document, layout_document_reusing, LayoutOptions};
use rusty_document_writer::model;
use rusty_document_writer::xml;
use std::time::Instant;

const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;

fn build(n: usize) -> Document {
    let mut doc = Document::new_blank();
    let words = "The quick brown fox jumps over the lazy dog while seven wizards quietly box jumping frogs near a hazy riverbank at dawn";
    let w: Vec<&str> = words.split(' ').collect();
    let mut seed = 7u32;
    let mut b = String::new();
    for i in 0..n {
        let mut s = String::new();
        let len = 40 + (i * 37) % 90;
        for k in 0..len {
            seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
            if k > 0 {
                s.push(' ');
            }
            s.push_str(w[(seed >> 16) as usize % w.len()]);
        }
        if i % 25 == 0 {
            b.push_str(&format!(r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Chapter {}</w:t></w:r></w:p>"#, i / 25 + 1));
        }
        let ppr = if i % 7 == 3 { r#"<w:pPr><w:jc w:val="both"/></w:pPr>"# } else { "" };
        b.push_str(&format!(r#"<w:p>{ppr}<w:r><w:t xml:space="preserve">{s}. </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>Bold ending {i}.</w:t></w:r></w:p>"#));
    }
    let x = format!("<w:body {W}>{b}</w:body>");
    doc.body = model::parse_blocks(&xml::parse_str(&x).unwrap().root);
    doc
}

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(3000);
    let mut doc = match std::env::args().nth(2) {
        Some(f) => Document::open(std::path::Path::new(&f)).expect("open"),
        None => build(n),
    };
    if let Some(out) = std::env::var_os("BENCH_SAVE") {
        doc.save_as(std::path::Path::new(&out)).expect("save");
    }
    let fonts = FontDb::load_system();
    let opts = LayoutOptions::default();
    let t = Instant::now();
    let mut l = layout_document(&doc, &fonts, &opts);
    println!("blocks {}, pages {}: first layout {:.0} ms", doc.body.len(), l.pages.len(), t.elapsed().as_secs_f64() * 1000.0);
    // Type into a paragraph in the middle, re-laying out after each keystroke.
    let mid = doc.body.len() / 2;
    let (mut full, mut inc) = (Vec::new(), Vec::new());
    for c in "edit".chars() {
        let pos = rusty_document_writer::edit::Pos { story: rusty_document_writer::layout::Story::Body, path: vec![mid], off: 0 };
        rusty_document_writer::edit::insert_text(&mut doc, &pos, &c.to_string(), None);
        let t = Instant::now();
        let f = layout_document(&doc, &fonts, &opts);
        full.push(t.elapsed().as_secs_f64() * 1000.0);
        assert!(!f.pages.is_empty());
        let t = Instant::now();
        l = layout_document_reusing(&doc, &fonts, &opts, Some(l));
        inc.push(t.elapsed().as_secs_f64() * 1000.0);
        println!("  laid out {} of {} blocks", l.laid_out_blocks(), doc.body.len());
    }
    let r = |v: &[f64]| v.iter().map(|t| format!("{t:.1}")).collect::<Vec<_>>().join(", ");
    println!("full layout after an edit:   {} ms", r(&full));
    println!("reusing the previous layout: {} ms", r(&inc));
}
