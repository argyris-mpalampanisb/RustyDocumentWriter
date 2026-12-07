//! Incremental layout: after any edit, a layout that reuses the previous one must be exactly
//! the same as a full layout, and it must actually reuse something.

use rusty_document_writer::document::Document;
use rusty_document_writer::edit::{self, Pos};
use rusty_document_writer::fonts::FontDb;
use rusty_document_writer::layout::{layout_document, layout_document_reusing, Layout, LayoutOptions, Story};
use rusty_document_writer::model::{self, Block};
use rusty_document_writer::xml::{self, Element};

const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;

struct Rng(u32);
impl Rng {
    fn next(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(1103515245).wrapping_add(12345);
        (self.0 >> 16) as usize % n.max(1)
    }
}

fn words(r: &mut Rng, n: usize) -> String {
    let w = ["alpha", "beta", "gamma", "delta", "word", "layout", "page", "line", "break", "text", "εύρος", "σελίδα", "keep", "flow"];
    (0..n).map(|_| w[r.next(w.len())]).collect::<Vec<_>>().join(" ")
}

/// A document with most things that carry state from one block to the next.
fn rich_doc() -> Document {
    let mut r = Rng(11);
    let mut b = String::new();
    for i in 0..140 {
        let n = 20 + r.next(70);
        let text = words(&mut r, n);
        let ppr = match i % 23 {
            0 => r#"<w:pPr><w:pStyle w:val="Heading1"/><w:keepNext/></w:pPr>"#.to_string(),
            5 | 6 | 7 => r#"<w:pPr><w:keepNext/></w:pPr>"#.to_string(),
            9 => r#"<w:pPr><w:jc w:val="both"/><w:spacing w:before="240" w:after="240"/></w:pPr>"#.to_string(),
            12 => r#"<w:pPr><w:pageBreakBefore/></w:pPr>"#.to_string(),
            15 => r#"<w:pPr><w:keepLines/><w:pBdr><w:top w:val="single" w:sz="8" w:space="4" w:color="auto"/><w:bottom w:val="single" w:sz="8" w:space="4" w:color="auto"/></w:pBdr></w:pPr>"#.to_string(),
            18 => r#"<w:pPr><w:pStyle w:val="Heading2"/></w:pPr>"#.to_string(),
            _ => String::new(),
        };
        b.push_str(&format!(r#"<w:p>{ppr}<w:r><w:t xml:space="preserve">{i} {text}</w:t></w:r></w:p>"#));
        if i == 40 {
            b.push_str(r#"<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="pct"/><w:tblBorders><w:top w:val="single" w:sz="4"/><w:bottom w:val="single" w:sz="4"/><w:insideH w:val="single" w:sz="4"/></w:tblBorders></w:tblPr><w:tblGrid><w:gridCol w:w="4500"/><w:gridCol w:w="4500"/></w:tblGrid>"#);
            for row in 0..12 {
                b.push_str(&format!(r#"<w:tr><w:tc><w:p><w:r><w:t>cell {row} a {}</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>cell {row} b {}</w:t></w:r></w:p></w:tc></w:tr>"#, words(&mut r, 8), words(&mut r, 14)));
            }
            b.push_str("</w:tbl>");
        }
        if i == 90 {
            // End of a section; what follows has two columns.
            b.push_str(r#"<w:p><w:pPr><w:sectPr><w:type w:val="nextPage"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/><w:cols w:space="720"/></w:sectPr></w:pPr><w:r><w:t>End of section one.</w:t></w:r></w:p>"#);
        }
    }
    let mut doc = Document::new_blank();
    let x = format!("<w:body {W}>{b}</w:body>");
    doc.body = model::parse_blocks(&xml::parse_str(&x).unwrap().root);
    let mut cols = xml::parse_str(&format!(r#"<w:sectPr {W}><w:type w:val="continuous"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/><w:cols w:num="2" w:space="720" w:sep="1"/></w:sectPr>"#)).unwrap().root;
    cols.attrs.retain(|(k, _)| !k.starts_with("xmlns"));
    doc.final_sectpr = cols;
    // A numbered list.
    let num = doc.add_list(false);
    for i in [20usize, 21, 22, 23, 60, 61, 62] {
        if let Some(Block::Paragraph(p)) = doc.body.get_mut(i) {
            let ppr = p.ppr.get_or_insert_with(|| Element::new("w:pPr"));
            edit::set_numbering(ppr, Some(&num), 0);
        }
    }
    // Footnotes and an endnote.
    for i in [3usize, 30, 31, 75, 120] {
        doc.insert_note(&Pos { story: Story::Body, path: vec![i], off: 4 }, false);
    }
    doc.insert_note(&Pos { story: Story::Body, path: vec![50], off: 2 }, true);
    // A drop cap.
    let fonts = FontDb::load_system();
    doc.set_drop_cap(100, Some("drop"), 3, 0.0, &fonts);
    doc
}

fn check(doc: &Document, fonts: &FontDb, opts: &LayoutOptions, prev: Layout, what: &str) -> Layout {
    let inc = layout_document_reusing(doc, fonts, opts, Some(prev));
    let full = layout_document(doc, fonts, opts);
    let (a, b) = (inc.dump(), full.dump());
    if a != b {
        let line = a.lines().zip(b.lines()).position(|(x, y)| x != y).unwrap_or(0);
        let show = |s: &str| s.lines().skip(line.saturating_sub(3)).take(8).collect::<Vec<_>>().join("\n");
        panic!("after {what}: incremental layout differs from a full one at dump line {line} ({} vs {} pages)\nincremental:\n{}\nfull:\n{}", inc.pages.len(), full.pages.len(), show(&a), show(&b));
    }
    inc
}

fn body_pos(doc: &Document, r: &mut Rng) -> Pos {
    loop {
        let i = r.next(doc.body.len());
        if let Some(Block::Paragraph(p)) = doc.body.get(i) {
            let len = p.plain_text().chars().count();
            return Pos { story: Story::Body, path: vec![i], off: r.next(len + 1) };
        }
    }
}

#[test]
fn reusing_layout_matches_full_layout_after_edits() {
    let fonts = FontDb::load_system();
    let opts = LayoutOptions::default();
    let mut doc = rich_doc();
    let mut prev = layout_document(&doc, &fonts, &opts);
    let n_blocks = doc.body.len();
    let mut r = Rng(5);
    let mut reused = 0;
    for step in 0..60 {
        let what = match step % 6 {
            0 | 1 => {
                let at = body_pos(&doc, &mut r);
                let n = 1 + r.next(12);
                let text = words(&mut r, n);
                edit::insert_text(&mut doc, &at, &format!("{text} "), None);
                format!("typing at {:?}", at.path)
            }
            2 => {
                let at = body_pos(&doc, &mut r);
                edit::split_paragraph(&mut doc, &at);
                format!("Enter at {:?}", at.path)
            }
            3 => {
                let a = body_pos(&doc, &mut r);
                let mut b = a.clone();
                b.off = a.off + 3;
                if let Some(Block::Paragraph(p)) = doc.body.get(a.path[0]) {
                    b.off = b.off.min(p.plain_text().chars().count());
                }
                edit::delete_range(&mut doc, &a, &b);
                format!("deleting in {:?}", a.path)
            }
            4 => {
                // Backspace at a paragraph start: joins it with the previous one.
                let mut at = body_pos(&doc, &mut r);
                at.off = 0;
                if at.path[0] > 0 && matches!(doc.body.get(at.path[0] - 1), Some(Block::Paragraph(_))) {
                    let prev_len = match &doc.body[at.path[0] - 1] {
                        Block::Paragraph(p) => p.plain_text().chars().count(),
                        _ => 0,
                    };
                    let a = Pos { story: Story::Body, path: vec![at.path[0] - 1], off: prev_len };
                    edit::delete_range(&mut doc, &a, &at);
                }
                format!("joining at {:?}", at.path)
            }
            _ => {
                // Make a paragraph a heading (style change of one block).
                let at = body_pos(&doc, &mut r);
                if let Some(Block::Paragraph(p)) = doc.body.get_mut(at.path[0]) {
                    let ppr = p.ppr.get_or_insert_with(|| Element::new("w:pPr"));
                    edit::set_style(ppr, if step % 12 == 5 { "Heading1" } else { "Normal" });
                }
                format!("styling {:?}", at.path)
            }
        };
        prev = check(&doc, &fonts, &opts, prev, &what);
        if std::env::var_os("RDW_TEST_VERBOSE").is_some() {
            eprintln!("{step:2} {what:<24} pages {:3}  laid out {:3} of {}", prev.pages.len(), prev.laid_out_blocks(), doc.body.len());
        }
        if prev.laid_out_blocks() < doc.body.len() / 2 {
            reused += 1;
        }
    }
    assert!(reused >= 40, "only {reused} of 60 edits reused most of the layout ({n_blocks} blocks)");
    // A change outside the body (a new footnote) lays everything out again, still correctly.
    let at = body_pos(&doc, &mut r);
    doc.insert_note(&at, false);
    let l = check(&doc, &fonts, &opts, prev, "a new footnote");
    assert_eq!(l.laid_out_blocks(), doc.body.len());
}

/// A float anchored in a later paragraph but placed higher up the page (relative to the page)
/// pushes aside the lines of the paragraphs above its anchor, as in Word, also after edits.
#[test]
fn float_anchored_further_down_pushes_earlier_text() {
    let fonts = FontDb::load_system();
    let opts = LayoutOptions::default();
    let mut r = Rng(3);
    let mut b = String::new();
    for i in 0..14 {
        let text = words(&mut r, 60);
        let float = if i == 7 {
            // 200 x 120 pt, right margin, 150 pt from the top of the page, square wrapping.
            r#"<w:r><w:drawing><wp:anchor xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="2" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="margin"><wp:align>right</wp:align></wp:positionH><wp:positionV relativeFrom="page"><wp:posOffset>1905000</wp:posOffset></wp:positionV><wp:extent cx="2540000" cy="1524000"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapSquare wrapText="bothSides"/><wp:docPr id="9" name="Picture 9"/></wp:anchor></w:drawing></w:r>"#
        } else {
            ""
        };
        b.push_str(&format!(r#"<w:p><w:r><w:t xml:space="preserve">{i} {text}</w:t></w:r>{float}</w:p>"#));
    }
    let mut doc = Document::new_blank();
    let x = format!("<w:body {W}>{b}</w:body>");
    doc.body = model::parse_blocks(&xml::parse_str(&x).unwrap().root);
    let l = layout_document(&doc, &fonts, &opts);
    let o = l.pages[0].objects.iter().find(|o| !o.inline).expect("the float is on page 1");
    assert!((o.y - 150.0).abs() < 0.5, "placed relative to the page: {}", o.y);
    let anchor_line = l.pages[0].lines.iter().find(|l| l.path == vec![7]).expect("its anchor paragraph is on page 1");
    assert!(anchor_line.top > o.y + 20.0, "the test needs the anchor below the float's top");
    let beside: Vec<_> = l.pages[0].lines.iter().filter(|ln| ln.path[0] < 7 && ln.top < o.y + o.h && ln.bottom > o.y).collect();
    assert!(!beside.is_empty());
    for ln in beside {
        assert!(ln.right <= o.x + 0.5, "paragraph {} runs under the float ({} > {})", ln.path[0], ln.right, o.x);
    }
    // Edits before, at and after the anchor give the same as a full layout.
    let mut prev = l;
    for (i, off) in [(2usize, 5usize), (7, 3), (9, 0), (5, 0)] {
        edit::insert_text(&mut doc, &Pos { story: Story::Body, path: vec![i], off }, "more words here ", None);
        prev = check(&doc, &fonts, &opts, prev, &format!("typing in paragraph {i}"));
    }
}
