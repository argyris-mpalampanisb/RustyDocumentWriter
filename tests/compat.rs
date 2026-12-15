//! Interoperability with Word, LibreOffice and OpenOffice: things that other
//! programs rely on but a schema validator doesn't check.

use rusty_document_writer::document::Document;
use rusty_document_writer::edit;
use rusty_document_writer::fonts::FontDb;
use rusty_document_writer::layout::{layout_document, LayoutOptions};
use rusty_document_writer::model::{Block, RunItem};

/// LibreOffice substitutes a theme-only font (`w:asciiTheme` without `w:ascii`)
/// with a serif, and OpenOffice ignores theme fonts entirely, so the template
/// names the font explicitly too (Word gives the theme reference priority).
#[test]
fn template_names_theme_fonts_explicitly() {
    let doc = Document::new_blank();
    let styles = String::from_utf8(doc.package.get("word/styles.xml").unwrap().to_vec()).unwrap();
    let theme_refs = styles.matches("w:asciiTheme=").count();
    assert!(theme_refs > 0);
    assert_eq!(styles.matches("<w:rFonts w:ascii=\"Aptos").count(), theme_refs, "every theme reference needs an explicit name");
    // And our own resolver still prefers the theme, like Word.
    let rp = doc.resolver().run("Heading1", None, None);
    assert_eq!(rp.font_ascii, "Aptos Display");
}

/// Drawing ids must be unique in the whole document, including ids already
/// used by drawings we only keep as raw XML.
#[test]
fn new_drawing_ids_never_collide() {
    let mut doc = Document::new_blank();
    let rid = doc.add_image(vec![0x89, b'P', b'N', b'G'], "png");
    let first = doc.next_drawing_id();
    let at = edit::start_of_doc(&doc);
    let at = edit::insert_item(&mut doc, &at, RunItem::Drawing(edit::image_drawing(&rid, 10.0, 10.0, 101, "a.png")), None);
    assert!(doc.next_drawing_id() > 101);
    let id = doc.next_drawing_id();
    edit::insert_item(&mut doc, &at, RunItem::Drawing(edit::image_drawing(&rid, 10.0, 10.0, id, "b.png")), None);
    let dir = std::env::temp_dir().join(format!("rdw-compat-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("ids.docx");
    doc.save_as(&path).unwrap();
    let xml = String::from_utf8(Document::open(&path).unwrap().package.get("word/document.xml").unwrap().to_vec()).unwrap();
    let mut ids: Vec<&str> = xml.match_indices("docPr id=\"").map(|(i, m)| xml[i + m.len()..].split('"').next().unwrap()).collect();
    let n = ids.len();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), n, "duplicate docPr ids: {xml}");
    assert!(first >= 1);
}

/// Pictures are U+FFFC placeholders while editing; exported text and the clipboard leave them out.
#[test]
fn plain_text_has_no_object_placeholders() {
    let mut doc = Document::new_blank();
    let rid = doc.add_image(vec![0x89, b'P', b'N', b'G'], "png");
    let at = edit::start_of_doc(&doc);
    let at = edit::insert_text(&mut doc, &at, "before ", None);
    let at = edit::insert_item(&mut doc, &at, RunItem::Drawing(edit::image_drawing(&rid, 10.0, 10.0, 7, "p.png")), None);
    let end = edit::insert_text(&mut doc, &at, " after", None);
    assert_eq!(doc.plain_text(), "before  after\n");
    assert_eq!(edit::selected_text(&doc, &edit::start_of_doc(&doc), &end), "before  after");
}

/// A WordArt with top-and-bottom wrapping inside a table cell pushes the cell's
/// text below it, and the cell grows (LibreOffice and Word both do this).
#[test]
fn floats_in_table_cells_take_up_room() {
    let fonts = FontDb::load_system();
    let mut doc = Document::new_blank();
    let at = edit::start_of_doc(&doc);
    let cell = edit::insert_block_at(&mut doc, &at, Block::Table(edit::new_table(1, 1, 6000)));
    let art = rusty_document_writer::wordart::WordArt { style: 0, text: "Big".into(), font: "Arial".into(), size: 48.0, ..Default::default() };
    let item = rusty_document_writer::wordart::run_item(&art, &fonts, doc.next_drawing_id(), None);
    let after_art = edit::insert_item(&mut doc, &cell, item, None);
    let next = edit::split_paragraph(&mut doc, &after_art);
    edit::insert_text(&mut doc, &next, "After", None);
    let layout = layout_document(&doc, &fonts, &LayoutOptions::default());
    let page = &layout.pages[0];
    let first = page.lines.iter().find(|l| l.path == cell.path).expect("anchor paragraph");
    let after = page.lines.iter().find(|l| l.path == next.path).expect("text after the WordArt");
    // 48 pt WordArt is well over 40 pt tall: the cell's text (even the anchor
    // paragraph's own) starts below it, and the following line comes after that.
    let top = doc.sections()[0].1.margin_top;
    assert!(first.top - top > 40.0, "text overlaps the WordArt: cell top {top}, text at {}", first.top);
    assert!(after.top > first.top);
}

/// Word draws a turned shape's text effects in the shape's frame and turns the result, so a
/// WordArt reflection turned 90° clockwise lies to the LEFT of the letters, not under them:
/// the ink of the turned WordArt is the flat one's ink box, transposed.
#[test]
fn turned_wordart_reflection_turns_with_the_text() {
    use rusty_document_writer::render::Renderer;
    use rusty_document_writer::wordart::{self, WordArt, STYLES};
    let fonts = FontDb::load_system();
    let style = STYLES.iter().position(|s| s.name == "Reflection").expect("Reflection style");
    let ink = |rot: Option<f32>| {
        let mut doc = Document::new_blank();
        let at = edit::start_of_doc(&doc);
        let art = WordArt { style, text: "Mirror".into(), font: "Arial".into(), size: 40.0, ..Default::default() };
        let id = doc.next_drawing_id();
        edit::insert_item(&mut doc, &at, wordart::run_item(&art, &fonts, id, None), None);
        if rot.is_some() {
            doc.transform_object(&[0], 0, rot, None, None);
        }
        let layout = layout_document(&doc, &fonts, &LayoutOptions::default());
        let r = Renderer::new().render(&layout.pages[0], 2.0);
        let mut b = (u32::MAX, u32::MAX, 0u32, 0u32);
        for y in 0..r.height {
            for x in 0..r.width {
                let p = &r.pixels[((y * r.width + x) * 4) as usize..][..3];
                if p.iter().any(|&c| c < 235) {
                    b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
                }
            }
        }
        assert!(b.0 <= b.2, "nothing drawn");
        ((b.2 - b.0) as f32, (b.3 - b.1) as f32)
    };
    let (w0, h0) = ink(None);
    let (w1, h1) = ink(Some(90.0));
    assert!(h0 > 0.0 && w0 > h0, "flat WordArt is wide: {w0} x {h0}");
    assert!((w1 - h0).abs() <= h0 * 0.12 && (h1 - w0).abs() <= w0 * 0.08, "turned ink {w1} x {h1}, flat {w0} x {h0}");
}

/// A signature line (a VML `w:pict`) is one character: the caret stops before and after
/// it, and Backspace or Delete removes it (it used to be zero-width: only Undo could).
#[test]
fn signature_line_can_be_deleted() {
    let fonts = FontDb::load_system();
    let mut doc = Document::new_blank();
    let at = edit::start_of_doc(&doc);
    let at = edit::insert_text(&mut doc, &at, "Signed: ", None);
    let after = doc.insert_signature_line(&at, &fonts, "Ann Smith", "Director", "ann@example.invalid");
    let para = |d: &Document| match &d.body[0] {
        Block::Paragraph(p) => p.clone(),
        _ => panic!(),
    };
    assert_eq!(para(&doc).char_len(), 9, "8 letters + the signature line");
    assert_eq!(after.off, 9);
    // Laid out, the signature line has its caret stop.
    let layout = layout_document(&doc, &fonts, &LayoutOptions::default());
    let line = layout.pages[0].lines.iter().find(|l| l.story == rusty_document_writer::layout::Story::Body).unwrap();
    assert!(line.carets.iter().any(|(o, _)| *o == 8) && line.carets.iter().any(|(o, _)| *o == 9), "{:?}", line.carets);
    // Backspace after it removes it.
    let mut d1 = doc.clone();
    let p = edit::backspace(&mut d1, &after);
    assert_eq!(p.off, 8);
    assert_eq!(para(&d1).char_len(), 8);
    assert!(!rusty_document_writer::model::block_to_xml(&d1.body[0]).to_xml().contains("signatureline"));
    // Delete before it removes it too.
    let mut d2 = doc.clone();
    edit::delete_forward(&mut d2, &at);
    assert!(!rusty_document_writer::model::block_to_xml(&d2.body[0]).to_xml().contains("signatureline"));
}

/// In a section with columns, the part of a paragraph that moves on to the next column or page
/// is placed in that column: no two lines of a page overlap, and every line lies inside one of
/// the page's columns. (Its x used to stay the column the paragraph started in, so it was
/// drawn over the other column's text.)
#[test]
fn split_paragraphs_move_to_the_next_column() {
    let fonts = FontDb::load_system();
    let mut doc = Document::new_blank();
    edit::set_columns(&mut doc.final_sectpr, 2);
    let mut at = edit::start_of_doc(&doc);
    for i in 0..30 {
        let words = 20 + (i * 7) % 45;
        let text: Vec<String> = (0..words).map(|w| format!("word{}", (w * 13 + i) % 97)).collect();
        at = edit::insert_text(&mut doc, &at, &text.join(" "), None);
        at = edit::split_paragraph(&mut doc, &at);
    }
    let layout = layout_document(&doc, &fonts, &LayoutOptions::default());
    assert!(layout.pages.len() >= 3, "the test needs several pages");
    let mut split_seen = 0;
    for (pi, page) in layout.pages.iter().enumerate() {
        let lines: Vec<_> = page.lines.iter().filter(|l| l.story == rusty_document_writer::layout::Story::Body && l.right > l.left).collect();
        // The two column bands, from the page width and margins.
        let mid = page.width / 2.0;
        for l in &lines {
            assert!(l.right <= mid + 1.0 || l.left >= mid - 1.0, "page {}: line {:?} straddles the columns ({:.1}..{:.1})", pi + 1, l.path, l.left, l.right);
            if l.start > 0 && l.top <= page.margins.0 + 1.0 {
                split_seen += 1;
            }
        }
        for (i, a) in lines.iter().enumerate() {
            for b in &lines[i + 1..] {
                let x = a.left < b.right - 0.5 && b.left < a.right - 0.5;
                let y = a.top < b.bottom - 0.5 && b.top < a.bottom - 0.5;
                assert!(!(x && y), "page {}: lines of {:?} and {:?} overlap", pi + 1, a.path, b.path);
            }
        }
    }
    assert!(split_seen > 0, "no paragraph was split across a column top");
}

/// Pictures and WordArt in table cells are page objects like body ones, so they can be
/// clicked, selected, copied and deleted (they weren't registered at all).
#[test]
fn objects_in_table_cells_can_be_selected() {
    use rusty_document_writer::wordart::{self, WordArt};
    let fonts = FontDb::load_system();
    let mut doc = Document::new_blank();
    let at = edit::start_of_doc(&doc);
    edit::insert_block_at(&mut doc, &at, Block::Table(edit::new_table(1, 2, 8000)));
    let t = doc.body.iter().position(|b| matches!(b, Block::Table(_))).expect("table");
    let cell = |c: usize| edit::Pos::body(vec![t, 0, c, 0], 0);
    let rid = doc.add_image(vec![0x89, b'P', b'N', b'G'], "png");
    let id = doc.next_drawing_id();
    edit::insert_item(&mut doc, &cell(0), RunItem::Drawing(edit::image_drawing(&rid, 40.0, 30.0, id, "Pic")), None);
    let id = doc.next_drawing_id();
    let art = WordArt { style: 1, text: "Cell".into(), font: "Arial".into(), size: 24.0, ..Default::default() };
    edit::insert_item(&mut doc, &cell(1), wordart::run_item(&art, &fonts, id, None), None);
    let layout = layout_document(&doc, &fonts, &LayoutOptions::default());
    let objs = &layout.pages[0].objects;
    assert!(objs.iter().any(|o| o.path == vec![t, 0, 0, 0] && o.off == 0 && o.inline), "inline picture in a cell: {:?}", objs.iter().map(|o| (&o.path, o.off)).collect::<Vec<_>>());
    assert!(objs.iter().any(|o| o.path == vec![t, 0, 1, 0] && o.off == 0 && !o.inline), "WordArt in a cell");
    // And they're where the cells are: inside the table, not at the page origin.
    let pic = objs.iter().find(|o| o.path == vec![t, 0, 0, 0]).unwrap();
    assert!(pic.x >= layout.pages[0].margins.3 - 1.0 && pic.y >= layout.pages[0].margins.0 - 1.0, "picture at {:.1},{:.1}", pic.x, pic.y);
}
