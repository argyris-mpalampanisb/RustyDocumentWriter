//! Test documents for Design ▸ Page Style: a two-page document per style.
//!
//! cargo run --release --example make_pagestyle -- <out_dir>
use rusty_document_writer::document::Document;
use rusty_document_writer::pagenum::Words;
use rusty_document_writer::pagestyle;
use rusty_document_writer::{model, xml};

const TEXT: &str = "The lighthouse keeper wrote every evening, whatever the weather. Some nights the entries were a single line about the wind; others ran for pages, full of ships seen far out and the colour of the water at dusk. This page shows how body text, headings and the page number sit on the chosen page style.";

fn main() {
    let out = std::path::PathBuf::from(std::env::args().nth(1).expect("usage: make_pagestyle <out_dir>"));
    std::fs::create_dir_all(&out).unwrap();
    for ps in pagestyle::STYLES {
        let mut doc = Document::new_blank();
        let mut b = String::new();
        for n in 1..=2 {
            b.push_str(&format!(r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>{} — part {n}</w:t></w:r></w:p>"#, ps.name));
            for _ in 0..4 {
                b.push_str(&format!("<w:p><w:r><w:t>{TEXT}</w:t></w:r></w:p>"));
            }
            b.push_str(r#"<w:p><w:pPr><w:pStyle w:val="Heading2"/></w:pPr><w:r><w:t>A smaller heading</w:t></w:r></w:p>"#);
            b.push_str(&format!("<w:p><w:r><w:t>{TEXT}</w:t></w:r></w:p>"));
            if n == 1 {
                b.push_str(r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#);
            }
        }
        let x = format!(r#"<w:body xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{b}</w:body>"#);
        doc.body = model::parse_blocks(&xml::parse_str(&x).unwrap().root);
        doc.apply_page_style(ps, &Words::default());
        let name = format!("{}.docx", ps.id.replace('_', "-"));
        doc.save_as(&out.join(&name)).unwrap();
        println!("{}", out.join(name).display());
    }
}
