//! Writes a short book in a chapter theme: three chapters (in-page openers with emblem, label,
//! title and drop cap), running heads (chapter title / emblem on alternate pages) and decorated
//! page numbers. `cargo run --release --example make_chapters -- out.docx [pack] [el]`
//! (packs: explorer, clockwork, seafarer, keys; `el` = Greek text and "Κεφάλαιο"). Chapter 2 has a full-page
//! "found document" opener; every page has the paper texture.

use rusty_document_writer::chapters::{self, ChapterOptions};
use rusty_document_writer::document::Document;
use rusty_document_writer::edit;
use rusty_document_writer::fonts::FontDb;

const EN: &str = "The lighthouse keeper's notebook had been sitting in the attic for longer than anyone in the family could remember, wrapped in an oilcloth that smelled of salt and old rope. \
Mara found it on the first rainy afternoon of the summer, while looking for a lamp, and sat down on a trunk to read the first page by the grey light of the window. \
The handwriting was small and careful, and every entry began with the state of the sea, as if nothing else could be written before that was settled.";
const EL: &str = "Το σημειωματάριο του φαροφύλακα βρισκόταν στη σοφίτα περισσότερα χρόνια απ' όσα θυμόταν οποιοσδήποτε στην οικογένεια, τυλιγμένο σε ένα μουσαμά που μύριζε αλάτι και παλιό σκοινί. \
Η Μάρα το βρήκε το πρώτο βροχερό απόγευμα του καλοκαιριού, ενώ έψαχνε μια λάμπα, και κάθισε σε ένα μπαούλο να διαβάσει την πρώτη σελίδα στο γκρίζο φως του παραθύρου. \
Τα γράμματα ήταν μικρά και προσεκτικά, και κάθε σημείωση άρχιζε με την κατάσταση της θάλασσας, σαν να μην μπορούσε να γραφτεί τίποτε άλλο πριν ξεκαθαρίσει αυτό.";

fn main() {
    let mut args = std::env::args().skip(1);
    let out = args.next().unwrap_or_else(|| "chapters.docx".into());
    let pk = chapters::pack(&args.next().unwrap_or_else(|| "explorer".into())).expect("pack id");
    let greek = args.next().as_deref() == Some("el");
    let (text, label, titles) = if greek {
        (EL, "Κεφάλαιο", ["Το σημειωματάριο στη σοφίτα", "Ο χάρτης με τα αστέρια", "Το κλειδί του φάρου"])
    } else {
        (EN, "Chapter", ["The Notebook in the Attic", "The Map of Stars", "The Lighthouse Key"])
    };
    let fonts = FontDb::load_system();
    let mut doc = Document::new_blank();
    doc.apply_chapter_theme(pk, &chapters::ThemeOptions::default());
    // Each chapter: several paragraphs, then the next chapter starts at the end.
    for (c, title) in titles.iter().enumerate() {
        let end = edit::end_of_doc(&doc);
        let start = if c == 0 { end } else { edit::split_paragraph(&mut doc, &end) };
        let mut at = start.clone();
        for i in 0..16 {
            if i > 0 {
                at = edit::split_paragraph(&mut doc, &at);
            }
            at = edit::insert_text(&mut doc, &at, text, None);
        }
        // Chapter 2 opens with a found document, chapter 3 keeps the Keys & Doors emblem (or the compass).
        let own = if pk.id == "keys" { "explorer" } else { "keys" };
        let opts = ChapterOptions {
            title: title.to_string(),
            label: label.into(),
            odd_page: false,
            emblem: true,
            drop_cap: true,
            full_page: c == 1,
            emblem_pack: (c == 2).then_some(own),
        };
        doc.insert_chapter(&start, pk, &opts, &fonts);
    }
    // A taped-in picture in chapter 1 (a made-up "photo": a sky over the sea), after its third paragraph.
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_fn(480, 320, |x, y| {
        let t = y as f32 / 320.0;
        if y > 200 { image::Rgba([40, 80 + (x % 40) as u8, 120, 255]) } else { image::Rgba([(200.0 - 90.0 * t) as u8, (215.0 - 60.0 * t) as u8, 235, 255]) }
    })
    .write_to(&mut png, image::ImageFormat::Png)
    .unwrap();
    let rid = doc.add_image(png.into_inner(), "png");
    let id = doc.next_drawing_id();
    let d = edit::image_drawing(&rid, 216.0, 144.0, id, "Photo");
    let at = edit::Pos::body(vec![6], 0);
    let at = edit::split_paragraph(&mut doc, &at);
    edit::insert_item(&mut doc, &edit::Pos::body(vec![at.path[0] - 1], 0), rusty_document_writer::model::RunItem::Drawing(d), None);
    if let Some(rusty_document_writer::model::Block::Paragraph(p)) = doc.body.get_mut(at.path[0] - 1) {
        p.ppr_mut().set_child(rusty_document_writer::xml::Element::new("w:jc").with_attr("w:val", "center"), rusty_document_writer::props::PPR_ORDER);
        p.ppr_mut().set_child(rusty_document_writer::xml::Element::new("w:ind").with_attr("w:firstLine", "0"), rusty_document_writer::props::PPR_ORDER);
    }
    doc.tape_picture(&[at.path[0] - 1], 0).expect("taped picture");
    assert_eq!(doc.tape_picture(&[at.path[0] - 1], 0), Err(rusty_document_writer::chapters::TapeError::AlreadyTaped));
    // The contents at the very start.
    doc.insert_chapter_contents(&edit::start_of_doc(&doc), pk, if greek { "Περιεχόμενα" } else { "Contents" }, &fonts);
    doc.save_as(std::path::Path::new(&out)).expect("save");
    println!("wrote {out}");
}
