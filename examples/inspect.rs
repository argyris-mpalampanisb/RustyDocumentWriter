//! Inspect Document from the command line.
//!
//! `cargo run --release --example inspect -- in.docx` prints what the document carries;
//! `cargo run --release --example inspect -- in.docx out.docx` also writes a copy with
//! every category removed.

use rusty_document_writer::document::Document;
use rusty_document_writer::inspect::{self, CATEGORIES};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(input) = args.first() else {
        eprintln!("usage: inspect in.docx [cleaned.docx]");
        std::process::exit(2);
    };
    let doc = Document::open(std::path::Path::new(input)).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1);
    });
    let report = |d: &Document| {
        for f in inspect::inspect(d) {
            println!("{} {}", if f.details.is_empty() { "  ok" } else { "  !!" }, f.category.title());
            for d in &f.details {
                println!("       {}", d.english());
            }
        }
    };
    report(&doc);
    if let Some(out) = args.get(1) {
        let mut clean = inspect::remove(&doc, &CATEGORIES).unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(1);
        });
        clean.save_as(std::path::Path::new(out)).unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(1);
        });
        println!("\nwrote {out}; inspecting it again:");
        report(&Document::open(std::path::Path::new(out)).unwrap());
    }
}
