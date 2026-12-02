//! Writes a document that uses every Objects & Arrange feature: text boxes, SmartArt,
//! charts, equations, icons, a signature line, fields, document properties, a header
//! design, wrapping/position/rotation/flip/order, a group and a sorted list.
//! `cargo run --release --example make_objects -- out.docx`

use rusty_document_writer::charts::{Chart, ChartKind};
use rusty_document_writer::document::Document;
use rusty_document_writer::edit::{self, Pos};
use rusty_document_writer::fonts::FontDb;
use rusty_document_writer::inserts::{self, SortBy};
use rusty_document_writer::layout::Story;
use rusty_document_writer::objects::{self, Order, Wrap};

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

fn last_obj(doc: &Document) -> (Vec<usize>, usize) {
    let o = objects::all_objects(doc);
    let l = o.last().expect("object");
    (l.0.clone(), l.1)
}

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "objects.docx".into());
    let fonts = FontDb::load_system();
    let mut doc = Document::new_blank();
    doc.set_header_design(false, "accent");
    doc.set_header_design(true, "three");

    para(&mut doc, "Objects and Arrange", Some("Heading1"));
    let p = para(&mut doc, "This paragraph holds a floating text box that the text wraps around. ", None);
    let p = edit::insert_text(&mut doc, &p, &"Filler text keeps going so there is something to wrap. ".repeat(4), None);
    doc.insert_text_box(&Pos { off: 0, ..p.clone() }, 150.0, 60.0, "A text box\nwith two lines");
    let (bp, bo) = (p.path.clone(), 0);
    doc.set_position_preset(&bp, bo, 0, 2);

    para(&mut doc, "Inline SmartArt (basic process):", None);
    let p = para(&mut doc, "", None);
    doc.insert_smartart(&p, "process", &["Plan".into(), "Build".into(), "Test".into(), "Ship".into()]);
    let p = para(&mut doc, "", None);
    doc.insert_smartart(&p, "hierarchy", &["Board".into(), "  CEO".into(), "  CFO".into(), "Advisors".into(), "  Legal".into()]);

    para(&mut doc, "A column chart and a pie chart:", None);
    let p = para(&mut doc, "", None);
    let mut c = Chart::default();
    c.title = "Quarterly Sales".into();
    doc.insert_chart(&p, &c);
    let p = para(&mut doc, "", None);
    let mut c = Chart { kind: ChartKind::Pie, ..Default::default() };
    c.series.truncate(1);
    c.title = "Share".into();
    doc.insert_chart(&p, &c);

    para(&mut doc, "Equations", Some("Heading1"));
    let p = para(&mut doc, "Inline: ", None);
    let at = Pos { off: edit::para_len(&doc, &Story::Body, &p.path), ..p };
    doc.insert_equation(&at, r"E=mc^{2}", false);
    for (_, latex) in rusty_document_writer::math::GALLERY.iter().take(4) {
        let p = para(&mut doc, "", None);
        doc.insert_equation(&p, latex, true);
    }

    para(&mut doc, "Icons, rotated and flipped", Some("Heading1"));
    let p = para(&mut doc, "", None);
    for ch in ['★', '☎', '✈'] {
        let png = inserts::icon_png(&fonts, ch, rusty_document_writer::props::Color(0x15, 0x60, 0x82), 256).expect("icon");
        let at = Pos { off: edit::para_len(&doc, &Story::Body, &p.path), ..p.clone() };
        let rid = doc.add_image(png, "png");
        let id = doc.next_drawing_id();
        let d = edit::image_drawing(&rid, 48.0, 48.0, id, &format!("Icon {id}"));
        edit::insert_item(&mut doc, &at, rusty_document_writer::model::RunItem::Drawing(d), None);
    }
    let icons: Vec<_> = objects::all_objects(&doc).into_iter().filter(|o| o.0 == p.path).collect();
    doc.transform_object(&icons[1].0, icons[1].1, Some(30.0), None, None);
    doc.transform_object(&icons[2].0, icons[2].1, None, Some(true), None);

    para(&mut doc, "Two shapes grouped, one in front", Some("Heading1"));
    let p = para(&mut doc, "Floating boxes: ", None);
    doc.insert_text_box(&Pos { off: 0, ..p.clone() }, 90.0, 40.0, "Back");
    doc.insert_text_box(&Pos { off: 0, ..p.clone() }, 90.0, 40.0, "Front");
    let mut objs: Vec<_> = objects::all_objects(&doc).into_iter().filter(|o| o.0 == p.path).collect();
    objs.sort_by_key(|o| o.1);
    doc.move_object(&objs[0].0, objs[0].1, 100.0, 520.0);
    doc.move_object(&objs[1].0, objs[1].1, 140.0, 540.0);
    doc.reorder_object(&objs[0].0, objs[0].1, Order::Front);
    let l = rusty_document_writer::layout::layout_document(&doc, &fonts, &Default::default());
    let boxes: Vec<_> = objs
        .iter()
        .filter_map(|(path, off, _)| l.pages.iter().find_map(|pg| pg.objects.iter().find(|x| x.path == *path && x.off == *off)).map(|b| (path.clone(), *off, (b.x, b.y, b.w, b.h))))
        .collect();
    doc.group_objects(&boxes);
    let (gp, go) = last_obj(&doc);
    let _ = (gp, go);

    para(&mut doc, "Fields and properties", Some("Heading1"));
    let p = para(&mut doc, "Pages: ", None);
    let at = Pos { off: edit::para_len(&doc, &Story::Body, &p.path), ..p };
    let r = doc.field_result("NUMPAGES", 1, 2);
    let at = doc.insert_field(&at, "NUMPAGES", &r);
    let at = edit::insert_text(&mut doc, &at, "; title: ", None);
    doc.insert_property(&at, "Title", "title", "dc");

    para(&mut doc, "Sorted list", Some("Heading1"));
    let a = para(&mut doc, "pear", None);
    para(&mut doc, "apple", None);
    para(&mut doc, "mango", None);
    let b = para(&mut doc, "banana", None);
    doc.sort(&a, &b, SortBy::Text, false, 0, false);

    para(&mut doc, "Signature", Some("Heading1"));
    let p = para(&mut doc, "", None);
    doc.insert_signature_line(&p, &fonts, "Ann Smith", "Director", "ann@example.com");

    // Wrapping variants on the first text box.
    let first = objects::all_objects(&doc).into_iter().find(|o| o.2.kind == "Text Box").expect("text box");
    doc.set_wrap(&first.0, first.1, Wrap::Tight, None);
    let _ = bo;
    let _ = bp;

    doc.save_as(std::path::Path::new(&out)).expect("save");
    println!("wrote {out}");
}
