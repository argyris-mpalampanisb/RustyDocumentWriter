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
        let opts = ChapterOptions { title: title.to_string(), label: label.into(), odd_page: false, emblem: true, drop_cap: true, full_page: c == 1 };
        doc.insert_chapter(&start, pk, &opts, &fonts);
    }
    doc.save_as(std::path::Path::new(&out)).expect("save");
    println!("wrote {out}");
}
