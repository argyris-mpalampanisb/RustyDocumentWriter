//! Writes a document that uses every Page & Design feature: cover page, page border,
//! watermark, line numbers, automatic hyphenation, drop cap, theme colours/fonts and
//! paragraph spacing. `cargo run --release --example make_design -- out.docx`

use rusty_document_writer::design::{ApplyTo, PageBorder, Watermark};
use rusty_document_writer::document::Document;
use rusty_document_writer::edit;
use rusty_document_writer::fonts::FontDb;

const TEXT: &str = "Typography is the art and technique of arranging type to make written language legible, readable and appealing when displayed. \
The arrangement of type involves selecting typefaces, point sizes, line lengths, line spacing and letter spacing, and adjusting the space between pairs of letters. \
Characteristically, internationalization considerations and extraordinarily long words demonstrate automatic hyphenation.";

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "design.docx".into());
    let fonts = FontDb::load_system();
    let mut doc = Document::new_blank();
    let mut at = edit::start_of_doc(&doc);
    for i in 0..4 {
        if i > 0 {
            at = edit::split_paragraph(&mut doc, &at);
        }
        at = edit::insert_text(&mut doc, &at, TEXT, None);
    }
    doc.set_drop_cap(0, Some("drop"), 3, 0.0, &fonts);
    doc.apply_theme(3);
    doc.set_paragraph_spacing(0, 120, 264);
    doc.set_auto_hyphenation(true);
    doc.set_line_numbers(0, Some("newPage"));
    doc.set_page_border(0, Some(&PageBorder { style: "thinThickSmallGap".into(), sz: 12, color: "1F6FB2".into(), ..Default::default() }), ApplyTo::Document);
    doc.set_watermark(Some(&Watermark::Text { text: "DRAFT".into(), font: "Arial".into(), size: None, color: "C0C0C0".into(), semitransparent: true, diagonal: true }), &fonts);
    doc.insert_cover_page("band");
    doc.save_as(std::path::Path::new(&out)).expect("save");
    println!("wrote {out}");

    // Variant: picture watermark (washout), drop cap in the margin, continuous line
    // numbers, a dotted border on the first page only.
    if let Some(out2) = std::env::args().nth(2) {
        let mut doc = Document::new_blank();
        let mut at = edit::start_of_doc(&doc);
        for i in 0..3 {
            if i > 0 {
                at = edit::split_paragraph(&mut doc, &at);
            }
            at = edit::insert_text(&mut doc, &at, TEXT, None);
        }
        doc.set_drop_cap(1, Some("margin"), 2, 4.0, &fonts);
        doc.set_line_numbers(0, Some("continuous"));
        doc.set_page_border(0, Some(&PageBorder { style: "dotted".into(), sz: 8, from_page: false, space: [1, 4, 1, 4], ..Default::default() }), ApplyTo::SectionFirstPage);
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_fn(120, 80, |x, y| image::Rgba([(x * 2) as u8, (y * 3) as u8, 160, 255])).write_to(&mut png, image::ImageFormat::Png).unwrap();
        doc.set_watermark(Some(&Watermark::Picture { bytes: png.into_inner(), ext: "png".into(), scale: None, washout: true }), &fonts);
        doc.save_as(std::path::Path::new(&out2)).expect("save");
        println!("wrote {out2}");
    }
}
