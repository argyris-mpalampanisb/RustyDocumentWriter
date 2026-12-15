//! Help tab: the Help window (F1), Contact Support (a GitHub issue in the browser) and the
//! guided tour (Show Training) that walks through the ribbon, outlining one group per step.
//! Everything is built in and works offline; only Contact Support opens a web page, and
//! only when clicked.

use super::theme::pal;
use super::{tf, tr, App, Cmd, Tab};
use egui::{Id, Rect};

/// One step of the tour: the tab to show, the ribbon group to outline (its English label,
/// as passed to `ribbon::group`), a title and the text.
pub struct Step {
    pub tab: Tab,
    pub group: &'static str,
    pub title: &'static str,
    pub text: &'static str,
}

pub const STEPS: &[Step] = &[
    Step { tab: Tab::Home, group: "Clipboard", title: "Copy and paste", text: "Ctrl+C and Ctrl+V keep the formatting, pictures and tables you copy. The arrow under Paste offers Merge Formatting and Keep Text Only (Ctrl+Shift+V)." },
    Step { tab: Tab::Home, group: "Styles", title: "Styles", text: "Give titles a Heading style: they appear in the Navigation pane, the Table of Contents and Go To (Ctrl+G)." },
    Step { tab: Tab::Home, group: "Editing", title: "Find, Go To and Select", text: "Find (Ctrl+F) with Match case and Whole words, Replace, Go To a page, heading or bookmark, and Select All, Objects or a Paragraph." },
    Step { tab: Tab::Insert, group: "Pages", title: "Cover pages", text: "Start a document with a ready-made cover page, or add a blank page or a page break." },
    Step { tab: Tab::Insert, group: "Text", title: "WordArt and text boxes", text: "Insert WordArt, pick a style and a Transform to bend it. Turn it with its rotation handle: its effects turn with it." },
    Step { tab: Tab::Design, group: "Page Background", title: "Page Styles", text: "Give every page a look in one click: parchment, notebook, blueprint, watercolor, a winter landscape and more." },
    Step { tab: Tab::Design, group: "Styling Brush", title: "Styling Brush", text: "Paint areas of a page, then give each area an effect: serpents, icicles, frames or ornaments, always behind the text." },
    Step { tab: Tab::Design, group: "Chapters", title: "Chapter themes", text: "Turn headings into illustrated chapter openings with matching art and fonts." },
    Step { tab: Tab::References, group: "Table of Contents", title: "Table of Contents", text: "Build a table of contents from your headings and update it when they change." },
    Step { tab: Tab::Mailings, group: "Start Mail Merge", title: "Mail merge", text: "Write one letter, link it to a list (CSV), and make a letter, envelope or label for every person on it." },
    Step { tab: Tab::Review, group: "Tracking", title: "Track Changes", text: "Turn on Track Changes to see every edit, then accept or reject them one by one. Comments sit next to the page." },
    Step { tab: Tab::View, group: "Views", title: "Views", text: "Read Mode for reading, Outline to reorganise by headings, Web Layout and Draft for plain editing." },
    Step { tab: Tab::Help, group: "Help", title: "Help is always here", text: "Press F1 for Help and the keyboard shortcuts. Show Training starts this tour again." },
];

/// Where the ribbon drew a group this frame (recorded by `ribbon::group`).
pub fn group_rect(ctx: &egui::Context, group_en: &str) -> Option<Rect> {
    ctx.data(|d| d.get_temp::<Rect>(Id::NULL.with(("ribbon-group-rect", group_en))))
}

pub fn record_group_rect(ctx: &egui::Context, group_en: &str, rect: Rect) {
    ctx.data_mut(|d| d.insert_temp(Id::NULL.with(("ribbon-group-rect", group_en)), rect));
}

/// Start (or restart) the tour.
pub fn start_tour(app: &mut App) {
    app.tour = Some(0);
    app.tab = STEPS[0].tab;
}

/// Draw the tour's outline and its step card. Call after the ribbon.
pub fn tour_overlay(app: &mut App, ctx: &egui::Context) {
    let Some(i) = app.tour else { return };
    let Some(step) = STEPS.get(i) else {
        app.tour = None;
        return;
    };
    // The tour switches tabs on Next/Back only; on another tab it just doesn't outline anything.
    let rect = if app.tab == step.tab { group_rect(ctx, step.group) } else { None };
    if let Some(r) = rect {
        // A pulsing accent frame around the group.
        let t = ctx.input(|i| i.time) as f32;
        let a = 0.55 + 0.45 * (t * 3.0).sin().abs();
        let c = pal().accent.gamma_multiply(a);
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::NULL.with("tour-outline")));
        p.rect_stroke(r.expand(3.0), 6.0, egui::Stroke::new(3.0, c), egui::StrokeKind::Outside);
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }
    let pos = rect.map(|r| r.left_bottom() + egui::vec2(0.0, 12.0)).unwrap_or(egui::pos2(200.0, 200.0));
    let mut next: Option<Option<usize>> = None;
    egui::Window::new(tr(step.title))
        .id(Id::NULL.with("tour-card"))
        .collapsible(false)
        .resizable(false)
        .fixed_pos(pos)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.set_max_width(340.0);
            ui.label(tr(step.text));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(tf("Step {} of {}", &[&(i + 1), &STEPS.len()])).color(pal().text_dim));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let last = i + 1 == STEPS.len();
                    if ui.button(tr(if last { "Finish" } else { "Next" })).clicked() {
                        next = Some(if last { None } else { Some(i + 1) });
                    }
                    if i > 0 && ui.button(tr("Back")).clicked() {
                        next = Some(Some(i - 1));
                    }
                    if !last && ui.button(tr("End Tour")).clicked() {
                        next = Some(None);
                    }
                });
            });
        });
    if let Some(n) = next {
        app.tour = n;
        if let Some(k) = n {
            app.tab = STEPS[k].tab;
        }
    }
}

/// The web page Contact Support opens: a new issue on the project's GitHub, with the app
/// version and the operating system filled in. Nothing from the user's documents is sent.
pub fn support_url() -> String {
    let body = format!(
        "**RustyDocumentWriter version:** {}\n**Operating system:** {} ({})\n\n**What happened:**\n\n\n**What I expected:**\n\n\n**Steps to reproduce:**\n1. \n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    format!("https://github.com/argyris-mpalampanisb/RustyDocumentWriter/issues/new?body={}", url_encode(&body))
}

fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Keyboard shortcuts shown in Help: (keys, what they do).
const SHORTCUTS: &[(&str, &str)] = &[
    ("Ctrl+N", "New document"),
    ("Ctrl+O", "Open"),
    ("Ctrl+S", "Save"),
    ("F12, Ctrl+Shift+S", "Save As"),
    ("Ctrl+Z / Ctrl+Y", "Undo / Redo"),
    ("Ctrl+C / Ctrl+X / Ctrl+V", "Copy / Cut / Paste with formatting"),
    ("Ctrl+Shift+V", "Paste text only"),
    ("Ctrl+A", "Select all"),
    ("Ctrl+F, Ctrl+H", "Find and Replace"),
    ("Ctrl+G", "Go To a page, heading or bookmark"),
    ("Ctrl+B / Ctrl+I / Ctrl+U", "Bold / Italic / Underline"),
    ("Ctrl+Shift+D", "Double underline"),
    ("Ctrl+Shift+A / Ctrl+Shift+K", "All caps / Small caps"),
    ("Ctrl+= / Ctrl+Shift++", "Subscript / Superscript"),
    ("Ctrl+] / Ctrl+[", "Larger / smaller font"),
    ("Ctrl+Space", "Clear character formatting"),
    ("Ctrl+L / Ctrl+E / Ctrl+R / Ctrl+J", "Align left / center / right / justify"),
    ("Ctrl+1 / Ctrl+5 / Ctrl+2", "Single / 1.5 / double line spacing"),
    ("Ctrl+Shift+8", "Show or hide formatting marks"),
    ("Ctrl+F1", "Show or hide the ribbon"),
    ("F1", "Help"),
];

/// What each ribbon tab is for: (tab, description).
const TABS: &[(&str, &str)] = &[
    ("Home", "Fonts, paragraphs, styles, the clipboard, Find and Select."),
    ("Insert", "Cover pages, tables, pictures, shapes, charts, WordArt, headers, footers, page numbers, symbols and equations."),
    ("Design", "Themes, colours, Page Styles, watermarks, page borders, the Styling Brush and chapter themes."),
    ("Layout", "Margins, orientation, size, columns, breaks, indents, spacing and arranging objects."),
    ("References", "Table of contents, footnotes, citations and bibliography, captions and the index."),
    ("Mailings", "Envelopes, labels and mail merge from a CSV list."),
    ("Review", "Spelling, word count, comments, Track Changes, compare and protect."),
    ("View", "Read Mode, Print Layout, Outline, the ruler, zoom and windows."),
];

/// The Help window. Returns false once it is closed.
pub fn help_window(app: &mut App, ctx: &egui::Context, cmds: &mut Vec<Cmd>) -> bool {
    let mut open = true;
    egui::Window::new(tr("Help"))
        .open(&mut open)
        .collapsible(false)
        .default_size([560.0, 520.0])
        .default_pos([360.0, 140.0])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button(tr("Start the guided tour")).clicked() {
                    cmds.push(Cmd::StartTour);
                }
                if ui.button(tr("Contact Support")).on_hover_text(tr("Opens a new GitHub issue in your browser, with the app version and system filled in")).clicked() {
                    cmds.push(Cmd::ContactSupport);
                }
                if ui.button(tr("About")).clicked() {
                    cmds.push(Cmd::About);
                }
            });
            ui.separator();
            egui::ScrollArea::vertical().show(ui, |ui| {
                egui::CollapsingHeader::new(tr("Getting started")).default_open(true).show(ui, |ui| {
                    ui.label(tr("Open any Word document (.docx), or .doc, .odt, .rtf, .html and .txt files. Type on the page; the ribbon above holds every command, grouped by tab. Your work is saved as .docx, so Word and LibreOffice open it as it looks here."));
                    ui.label(tr("AutoRecover keeps a copy while you work: after a crash, RustyDocumentWriter offers it the next time it starts."));
                });
                egui::CollapsingHeader::new(tr("Keyboard shortcuts")).default_open(true).show(ui, |ui| {
                    egui::Grid::new("help-keys").num_columns(2).striped(true).show(ui, |ui| {
                        for (keys, what) in SHORTCUTS {
                            ui.label(egui::RichText::new(*keys).monospace());
                            ui.label(tr(what));
                            ui.end_row();
                        }
                    });
                });
                egui::CollapsingHeader::new(tr("What's on each tab")).show(ui, |ui| {
                    egui::Grid::new("help-tabs").num_columns(2).striped(true).show(ui, |ui| {
                        for (tab, what) in TABS {
                            ui.label(egui::RichText::new(tr(tab)).strong());
                            ui.label(tr(what));
                            ui.end_row();
                        }
                    });
                });
                egui::CollapsingHeader::new(tr("Your privacy")).show(ui, |ui| {
                    ui.label(tr("Your documents never leave this computer. RustyDocumentWriter has no telemetry and no update check, and never fetches pictures or files a document links to on the internet."));
                });
            });
        });
    let _ = app;
    open
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn support_link_carries_version_and_system_only() {
        let u = support_url();
        assert!(u.starts_with("https://github.com/argyris-mpalampanisb/RustyDocumentWriter/issues/new?body="));
        assert!(!u.contains(' ') && !u.contains('\n'), "encoded: {u}");
        assert!(u.contains(&url_encode(env!("CARGO_PKG_VERSION"))));
        assert!(u.contains(std::env::consts::OS));
        assert_eq!(url_encode("a b/é"), "a%20b%2F%C3%A9");
    }

    #[test]
    fn tour_points_at_real_groups() {
        // Every step names a group the ribbon draws (checked against the ribbon's source).
        let ribbon = include_str!("ribbon.rs");
        let mailings = include_str!("mailings_ui.rs");
        for s in STEPS {
            let needle = format!("group(ui, \"{}\"", s.group);
            assert!(ribbon.contains(&needle) || mailings.contains(&needle), "no ribbon group {:?}", s.group);
        }
    }
}
