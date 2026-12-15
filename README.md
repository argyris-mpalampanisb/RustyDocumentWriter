<div align="center">

# 📜 RustyDocumentWriter

### *The open-source word processor built for pixel-faithful DOCX layout.*

[![Release builds](https://github.com/argyris-mpalampanisb/RustyDocumentWriter/actions/workflows/release.yml/badge.svg)](https://github.com/argyris-mpalampanisb/RustyDocumentWriter/actions/workflows/release.yml)
![Rust](https://img.shields.io/badge/Rust-2024_edition-DEA584?logo=rust&logoColor=white)
![License: MIT](https://img.shields.io/badge/License-MIT-22C55E)
![Platforms](https://img.shields.io/badge/platforms-Windows%20·%20macOS%20·%20Linux-0EA5E9)
![Architectures](https://img.shields.io/badge/arch-x64%20·%20ARM64-8B5CF6)
![Layout fidelity](https://img.shields.io/badge/layout_fidelity-0_page_mismatches-F59E0B)

**Same line breaks. Same page breaks. Nothing lost on save.** ✨

<img src="docs/screenshot.png" alt="RustyDocumentWriter editing a document, with its dark ribbon interface" width="900">

[⬇️ Download](#download) · [🎯 Fidelity](#fidelity) · [✨ Features](#features) · [🛠️ Build](#build) · [🗺️ Roadmap](#roadmap)

</div>

---

## 🤔 Why RustyDocumentWriter?

Open a `.docx` in most alternatives and pages drift: a heading jumps to the next page, a table splits in the wrong place, a list renumbers. 😩 That happens because they convert the document into their own model and lay it out with **their** rules.

RustyDocumentWriter takes the opposite approach:

- 🧬 **It keeps the DOCX document tree.** Paragraphs, runs and tables are editable, and every property bag stays as the original XML.
- 📐 **It follows the format's real-world layout rules**, including the undocumented ones, found by careful measurement.
- 💾 **It round-trips losslessly.** Parts it doesn't understand (custom XML, VBA, comments, charts…) are written back **byte-for-byte**.

---

<a id="fidelity"></a>

## 🎯 Measured, not guessed

We open the test documents in a **reference word processor**, record where every paragraph lands, and compare with RustyDocumentWriter's layout. The measurements are stored in `testdata/`, and `cargo test` checks them on every machine, with no Word needed.

| 📄 Test document | Paragraphs | Pages different from reference | Mean vertical error |
|---|:---:|:---:|:---:|
| Formatting, lists, tabs, table, image | 37 | **0** ✅ | 0.65 pt |
| Same document after RustyDocumentWriter's editing API | 38 | **0** ✅ | 0.26 pt |
| Spacing rules, widows, 2 columns, landscape | 44 | **0** ✅ | 0.28 pt |
| 80 justified paragraphs in a narrow column | 80 | **identical line counts** ✅ | — |

> 💡 For scale: 1 pt is about 1/3 of a millimetre.

<details>
<summary><b>🔬 Layout rules RustyDocumentWriter reproduces (click to expand)</b></summary>
<br>

| Rule | Reference behaviour |
|---|---|
| 📏 Line height | GDI metrics: `winAscent + winDescent + max(0, hhea.lineGap − (win − hhea))` |
| ↕️ Paragraph spacing | **max**(space-after, space-before), *not* the sum |
| 📃 Top of page | space-before dropped after page breaks; at a next-page **section** break the reference keeps `before − previous after` |
| ⏎ Page breaks | in compatibility mode 15 the ¶ stays on the page-break line |
| ↔️ Justification | compatibility mode 15 **shrinks spaces by up to 25 %** to fit a line (calibrated: 0.25 matches 80/80, 0.20 and 0.30 don't) |
| 🔤 Kerning | OpenType GPOS `kern` pairs, applied only when `w:kern` is on |
| 👶 Widows & orphans | the 2-line rule, keep-with-next chains (even into tables), keep-lines |
| 🧮 Tables | grid from `w:tblGrid`, half border widths added to row height, repeating headers, no header-only page bottoms, merged rows kept together |
| 🎨 Styles | docDefaults → table style (with banding) → paragraph style → numbering → direct; toggle properties XOR |
| 🌈 Theme colours | `themeShade`/`themeTint` in RGB (accent1 × BF = `#0F4761`) |
| ⇥ Tabs | default stops from the column edge, hanging-indent stop, right/center/decimal tabs, leaders |
| 🔢 Numbering | overrides, `numStyleLink`, `isLgl`, `lvlRestart`, shared counters, Symbol/Wingdings bullets |

</details>

---

<a id="features"></a>

## ✨ Features

<table>
<tr>
<td width="50%" valign="top">

### 📄 Documents
- 📚 Sections: size, orientation, margins, columns, section breaks
- 🔝 Headers & footers with `PAGE` / `NUMPAGES`
- 📝 Footnotes and endnotes: insert, edit in place, next/previous, show notes
- 🖼️ Inline & floating images, with wrapping
- 🗃️ Tables: merges, shading, borders, style banding
- 🔖 Lists, bullets, multilevel numbering
- 🧾 Text boxes, borders, shading, highlights
- ✏️ Track changes: typing, deleting and formatting are recorded as Word revisions; Simple, All, No Markup and Original views; accept/reject one, a selection or all; Reviewing pane; Compare two documents
- 💬 Comments in balloons beside the page: add, edit, delete, previous/next, show/hide
- 📚 References: table of contents (gallery, custom levels and leaders, update), captions with automatic numbering, table of figures, cross-references (headings, bookmarks, notes, captions; text, number, page, above/below), index (mark entry / mark all, two-column index), table of authorities, citations and bibliography (APA, Chicago, Harvard, IEEE, MLA; sources stored like Word's), links and bookmarks
- 🔤 Proofing: spell checking as you type with the system's Hunspell or LibreOffice dictionaries, plus built-in English (en_US) and Greek (el_GR) dictionaries that work everywhere; each word is checked in its own alphabet's language, so Greek and English mixed in one document are both checked correctly (suggestions, Ignore All, Add to Dictionary into a plain portable custom dictionary that also reads Word's CUSTOM.DIC, Recheck Document; every opened document is checked afresh), simple grammar checks, the Editor pane, a thesaurus (MyThes), proofing language per selection, Read Aloud (espeak-ng / the system voice), and an accessibility checker that can add alt text
- 🔒 Restrict editing (read only, comments, tracked changes) with a SHA-512 password, as Word does
- 🀄 East Asian document grids
- 🖼️ Page design: page borders (9 line styles, shadow, from the page edge or the text, first page only…), text and picture watermarks (diagonal or horizontal, semitransparent, washout) that render rotated on screen and in PDF, cover pages (6 designs), drop caps (dropped or in the margin), line numbers and automatic hyphenation (Knuth–Liang patterns for 80 languages, picked from each run's language)
- 📖 Chapter themes (Design ▸ Chapters): four original book-style packs (Explorer's Journal, Clockwork, Seafarer, Keys & Doors), each with its own emblem, flourishes, page-number band, fonts and ink. Insert Chapter adds a chapter opener: at the top of the chapter's first page (section break, emblem, automatically numbered "Chapter N", title, sunk start, drop cap) or a full-page "found document" (aged paper with stains and faint handwriting, ornamental corners, a typewriter label taped onto the page, a large emblem; the text starts on the next page); running heads show the current chapter's title on odd pages (a real `STYLEREF` field, updated by Word and LibreOffice too) and the emblem on even pages; decorated page numbers, book typography, tinted paper and a paper texture on every page. A chapter can keep its own emblem (also in its running heads); a themed contents page (taped typewriter label, "Ch. 1.", dotted leaders, real `PAGEREF` page numbers) follows the chapters as they're added; Tape Picture turns a picture into a taped-in snapshot (white border, slight tilt, shadow, two strips of tape)
- 🎨 Document themes: 12 themes, 14 colour schemes, 14 font pairs, 7 effect styles and 7 paragraph-spacing presets, with Set as Default for new documents
- 📥 Opens .docx, .docm, .dotx and .dotm natively, and .doc, .odt, .rtf, .html and .txt by converting them with [LibreOffice](https://www.libreoffice.org) when it's installed
- 📤 Exports to PDF exactly as laid out on screen, with real, searchable text in embedded (subsetted) fonts and pictures in their own format (no LibreOffice needed), and to .odt, .doc, .rtf, .html and .txt
- 💾 Save as document, template or macro-enabled; saving copies every untouched part straight from the original file, still compressed
- 🛟 AutoRecover: while a document has unsaved changes, a copy is kept on your computer (every minute by default, File ▸ Options ▸ Save). After a crash or power cut, the next start offers it back in a Document Recovery window. Nothing is ever uploaded
- 👋 Welcome back: reopen a document and a banner offers to continue where you left off (page, caret and zoom). The place is kept on your computer, never in the document, and follows the recent-documents privacy option
- ⏱️ AutoSave (the switch in the title bar): saves the document to its own file a few seconds after you stop typing
- 🕵️ Inspect Document (File ▸ Info ▸ Check for Issues): before sharing, find and remove comments and tracked changes, author/company and other properties, revision ids, template and data-source paths from your computer, custom XML data and document variables, hidden text, picture metadata (camera, **GPS location**, EXIF/XMP/IPTC, comments; stripped without re-encoding, the photo stays upright) and macros
- 🖨️ Printing (File ▸ Print, Ctrl+P): printer, copies, all / current / custom pages, one- or two-sided, collation, pages per sheet, and a page-by-page preview (CUPS on Linux and macOS, the system's PDF handler on Windows)
- ✉️ Mailings: envelopes (8 sizes, added to the document or printed) and labels (11 Avery products, a full page or a single label); mail merge for letters, e-mail, envelopes, labels and directories, from CSV/TSV, Excel (.xlsx) or a Word table, or a list typed in; Edit Recipient List (include, filter, sort), Address Block, Greeting Line, merge fields, Rules (Ask, Fill-in, If…Then…Else, Merge Record/Sequence #, Next Record (If), Set Bookmark, Skip Record If), Match Fields, Update Labels, Highlight Merge Fields, Preview Results with record navigation and Find Recipient, Check for Errors, and Finish & Merge to a new document, the printer, separate .docx/PDF files or .eml e-mail files. The data source is linked as Word links it

</td>
<td width="50%" valign="top">

### ⌨️ Editing
- ✍️ Typing, IME, selection by mouse & keyboard
- ↩️ Undo / redo, cut / copy / paste with formatting: tables, pictures, WordArt and styles come along, between documents and windows too. Pasting from a browser, Word or LibreOffice keeps headings, bold/italic, colours, lists, links, tables and embedded pictures (nothing is downloaded). Paste Options: Keep Source Formatting, Merge Formatting, Keep Text Only (Ctrl+Shift+V)
- 🅱️ Bold, italic, underline, strike, sub/superscript
- 🔠 WordArt: 12 styles with gradient fills, outlines, glow, shadow, reflection and 3D bevel/extrusion, stored as standard Word 2010 text effects; double-click a WordArt to edit it. Those effects also render in documents made in Word
- 🧊 Built-in library of 18 3D shapes (cube, gem, heart, crown…) in any colour, rendered with Blender and inserted as ordinary pictures (`tools/shapes/` regenerates them)
- ✨ Text themes: 12 one-click presets, plus outline, shadow, emboss, engrave, small/all caps, double strike and 11 underline styles (wave, dot-dash…) with underline colour, all saved as standard DOCX properties
- 🎨 App themes: 23 colour themes for the ribbon, menus and canvas: Word's Black and White, 14 converted from VS Code (Dark/Light Modern, Monokai, Solarized, Night Owl, Abyss…) and 7 from Zed (One, Ayu, Gruvbox). Night Owl is the default (Word's classic Black is one click away); pick one under File ▸ Theme or View ▸ App Theme; `tools/themes/generate.sh` converts more
- 🇬🇷 Interface in English or Greek (Ελληνικά), following the system language or chosen under File ▸ Options; terms follow the Greek edition of Word
- ⚙️ File ▸ Options: interface language, follow the system's light/dark mode with a theme for each, any accent colour, interface size (80–150%), a collapsible ribbon (Ctrl+F1 or double-click a tab), a status bar you can trim (right-click it), cursor blink and width, the starting zoom, and privacy: turn off the Recent list so no record of opened documents is kept
- 🎨 Font, size, colour, highlight, case
- 📐 Alignment, indents, spacing, borders, shading
- 🏷️ Style gallery
- 🔍 Find & replace with Match case and Whole words, Find All, Go To a page, heading or bookmark (Ctrl+G); Select All, Select Objects, Select Paragraph
- ❓ Help (F1) with every keyboard shortcut, and a guided tour of the ribbon (Help ▸ Show Training)
- ➕ Insert tables, pictures, symbols, breaks, dates
- 🧭 Navigation pane, ruler, zoom, dark page mode
- 👓 Views: Read Mode (pages fitted to the screen, page turning, column width, sepia/inverse), Print Layout, Web Layout (text wraps to the window), Outline (promote/demote, move, expand/collapse, show level, first line only) and Draft; Multiple Pages, gridlines, Split, New Window, Arrange All and Switch Windows
- 🔷 Objects: text boxes, SmartArt (6 layouts, built from shapes every reader shows), charts (column, bar, line, area, pie, doughnut) with a data sheet, equations typed in LaTeX and stored as Office Math, icons, screenshots, signature lines, Quick Parts (fields, document properties, saved snippets), text from another file, header & footer designs
- 📌 Arrange: click an object to select it, drag to move, resize from the handles, turn it with the rotation handle; wrap text, 9-place positioning, bring forward/send backward, align, group/ungroup, rotate/flip and a Selection Pane to rename or hide objects
- 🖌️ Format Painter (double-click to keep it on) and Sort (paragraphs or table rows, as text or numbers)

</td>
</tr>
</table>

### 🖥️ A familiar home
The UI is a **modern dark ribbon**: **File · Home · Insert · Design · Layout · References · Mailings · Review · View · Help**, with a custom title bar, style gallery, backstage view and zoom slider. 🌙

### 🔠 Fonts that just work
RustyDocumentWriter embeds **Liberation Sans** (SIL OFL), which is **metric-compatible with Arial**: every glyph has Arial's width and line height, so Arial documents paginate identically even where Arial isn't installed. ✅ A test checks this against the real Arial.

> 🅰️ The default font of recent DOCX templates, **Aptos**, is delivered as a cloud font rather than installed on disk. Install it (a free download) for exact results on new documents; until then RustyDocumentWriter falls back to Calibri.

---

<a id="download"></a>

## ⬇️ Download

Portable, single-file builds with **no installer and no runtime**. Unzip and run! 🚀

| | 🪟 Windows 10/11 | 🍎 macOS 11+ | 🐧 Linux (glibc 2.35+) |
|---|:---:|:---:|:---:|
| **x64** | `rusty-document-writer-windows-x64.zip` | `rusty-document-writer-macos-x64.zip` | `rusty-document-writer-linux-x64.tar.gz` |
| **ARM64** | `rusty-document-writer-windows-arm64.zip` | `rusty-document-writer-macos-arm64.zip` | `rusty-document-writer-linux-arm64.tar.gz` |
| **Both** | | `rusty-document-writer-macos-universal.zip` | |

Grab them from the **[Releases](https://github.com/argyris-mpalampanisb/RustyDocumentWriter/releases)** page.

<details>
<summary>🍎 <b>macOS first launch</b></summary>

The app is ad-hoc signed but not notarized. Right-click **RustyDocumentWriter.app → Open** the first time, or run:

```bash
xattr -dr com.apple.quarantine RustyDocumentWriter.app
```
</details>

---

<a id="build"></a>

## 🛠️ Building from source

You need the stable [Rust toolchain](https://rustup.rs). Then:

```bash
cargo run --release                      # 🖊️  launch the editor
cargo run --release -- my-file.docx      # 📂 open a document
cargo test                               # 🧪 unit + layout-fidelity tests
```

Convert files from the command line with the editor's own import, layout and export:

```bash
rusty-document-writer-convert report.docx report.pdf            # 📄 PDF, exactly as laid out (--raster: pages as pictures)
rusty-document-writer-convert --to docx *.doc *.odt *.rtf       # 📥 batch-convert to .docx (LibreOffice)
rusty-document-writer-convert notes.docx notes.txt --dpi 200    # also .png pages, .odt, .doc, .rtf, .html
```

Render pages to PNG without a window, which is handy for comparing against a reference renderer:

```bash
cargo run --release --bin rusty-document-writer-render -- my-file.docx out_dir --dpi 110
```

Check files against the Office schemas with Microsoft's Open XML SDK validator (needs the .NET SDK), and build a document that exercises every editing path for checking in Word, LibreOffice and OpenOffice:

```bash
cargo run --release --example make_compat -- compat.docx
dotnet run -c Release --project tools/validate -- compat.docx                     # current Word
dotnet run -c Release --project tools/validate -- --format Office2007 compat.docx # Word 2007
```

Check that documents survive a save unchanged, and time each stage:

```bash
cargo run --release --example io_check -- *.docx
```

🤖 **CI:** `.github/workflows/release.yml` builds all six targets on GitHub's runners. Trigger it from **Actions → Release → Run workflow**, or push a `v*` tag to publish a release.

---

## 🏗️ Architecture

```
src/
├── 🧩 xml.rs        lossless XML DOM, tailored to OOXML
├── 📦 opc.rs        zip package; untouched parts copied still compressed
├── 🔄 convert.rs    format detection; .doc/.odt/.rtf… through LibreOffice
├── 🖨️ pdf.rs        PDF export: embedded fonts, vector text and shapes
├── 🖨️ print.rs      printing through CUPS / the system print service
├── ✉️ mailmerge.rs  recipient lists, merge fields and rules, the merge itself
├── 📮 envelopes.rs  envelopes and label sheets
├── 🌳 model.rs      editable paragraphs / runs / tables
├── 🎨 props.rs      the DOCX formatting cascade, themes, numbering
├── 📄 document.rs   load · save · new (modern Normal template)
├── 🖼️ design.rs     page borders, watermarks, cover pages, drop caps, themes
├── 📖 chapters.rs   chapter theme packs, chapter openers, running heads
├── 📚 references.rs notes, bookmarks, links, fields, TOC, captions, index, authorities
├── 📖 citations.rs  sources, citations and bibliography (5 styles)
├── 🔍 review.rs     tracked changes, comments, compare, restrict editing
├── 🕵️ inspect.rs    Inspect Document: find and remove hidden / personal information
├── 🔤 proofing.rs   Hunspell-compatible spelling, thesaurus, accessibility
├── 🔷 objects.rs    wrapping, position, order, rotation, grouping of drawings
├── ➕ inserts.rs    text boxes, SmartArt, charts, equations, icons, fields, sort…
├── 📊 charts.rs     DrawingML charts: read, draw, write
├── ➗ math.rs       Office Math layout, LaTeX ⇄ OMML
├── 🔠 fonts.rs      font index, GDI metrics, GPOS kerning, bundled fonts
├── 📐 layout/       pagination · lines · tables · drawings
├── 🖌️ render.rs     own rasterizer: what you see = what was measured
├── ✏️ edit.rs       positions, typing, formatting, insertions
└── 🖥️ app/          egui UI: ribbon, canvas, backstage, icons, i18n (English/Greek)
```

🧪 **Fidelity tooling** lives in `tools/`: PowerShell scripts that ask the reference word processor for paragraph positions, line counts and exact line breaks.

---

<a id="roadmap"></a>

## 🗺️ Roadmap

- [ ] 🌍 Complex scripts (Arabic, Hebrew, Indic) via shaping + BiDi
- [x] 📋 Rich clipboard (paste with formatting)
- [x] 🖨️ Printing
- [x] ⚡ Incremental layout for huge documents
- [ ] 🧮 Table editing (rows, columns, resizing)
- [ ] 🌀 WordArt text warps (arch, wave, circle) and 3D rotation
- [x] 🇬🇷 Localization, starting with Greek
- [x] 🖼️ Page & Design: borders, watermarks, cover pages, drop caps, line numbers, hyphenation, themes
- [x] 📚 References & Review: notes, captions, citations, index, comments, track changes, spelling, compare, protect
- [x] 🔷 Objects & Arrange: text boxes, positioning, grouping, rotation, icons, charts, SmartArt, equations
- [x] ✉️ Mailings & View: envelopes, labels, mail merge, read mode, web layout, outline, draft, split view, new window
- [x] 📖 Chapter themes: theme packs, chapter openers, running heads, decorated page numbers
- [x] 📜 Full-page "found document" chapter openers and paper textures
- [x] 🗂️ Themed contents page, taped-in pictures, an emblem per chapter

---

## 🤝 Contributing

Issues and pull requests are welcome! 🎉 The best contribution of all is a **document RustyDocumentWriter lays out differently from the reference**. Run `tools/reference-positions.ps1` on it and you have a regression test. 🐛➡️✅

## 📜 License

**MIT**: see [LICENSE](LICENSE). The bundled Liberation Sans fonts (`assets/fonts/`) are under the SIL Open Font License 1.1. The built-in Greek spelling dictionary (`assets/dictionaries/`, from [elspell.gr](http://elspell.math.upatras.gr)) is used unmodified under the Mozilla Public License 1.1 (it is also available under the GPL 2.0 or the LGPL 2.1); its notice is `README_el_GR.txt`. The built-in English dictionary (SCOWL, [wordlist.aspell.net](https://wordlist.aspell.net)) is used unmodified under the SCOWL and Geoff Kuenning (BSD) licences; its notice is `README_en_US.txt`. The chapter theme art (`assets/chapters/`: emblems, flourishes, page-number bands, paper textures, found-document pages, tape) is original work made for this project by `tools/chapters/make_art.py` and `make_paper.py` and is under the same MIT License. The app theme colours converted from VS Code are from Visual Studio Code's built-in themes (MIT, © Microsoft Corporation) and [Night Owl](https://github.com/sdras/night-owl-vscode-theme) (MIT, © 2018 Sarah Drasner).

📦 Every release archive also includes **`THIRD-PARTY-LICENSES.html`**, which lists the copyright notices and licenses of all the open-source crates RustyDocumentWriter is built with. It is generated by [cargo-about](https://github.com/EmbarkStudios/cargo-about) (`about.toml`):

```bash
cargo install cargo-about --locked --features cli
cargo about generate about.hbs -o THIRD-PARTY-LICENSES.html
```

## ™️ Trademarks

Aptos is a trademark of the Microsoft group of companies. Arial is a trademark of The Monotype Corporation. RustyDocumentWriter is an independent open-source project and is **not affiliated with, endorsed by or sponsored by Microsoft or Monotype**. These names are used only to describe file-format compatibility.

<div align="center">
<br>

Made with 🦀 and ❤️, one point at a time.

</div>
