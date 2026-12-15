//! RustyDocumentWriter — a word processor built around faithful DOCX layout.
//!
//! * `xml` / `opc`   — lossless package & XML handling
//! * `model`         — editable document tree (paragraphs, runs, tables)
//! * `props`         — the DOCX formatting cascade (styles, themes, numbering)
//! * `document`      — a loaded DOCX: load / save / new
//! * `convert`       — other formats (.doc, .odt, .rtf…) via LibreOffice
//! * `design`        — page borders, line numbers, watermarks, cover pages, drop caps, themes
//! * `pdf`           — PDF export of the laid-out pages
//! * `fonts`         — system fonts with GDI-compatible metrics
//! * `layout`        — faithful DOCX pagination & line layout
//! * `render`        — rasterizer for laid-out pages
//! * `edit`          — editing operations on the model
//! * `shapes`        — built-in 3D shape library (rendered with Blender)
//! * `texttheme`     — one-click text theme presets (formatting + effects)
//! * `wordart`       — WordArt text boxes with Word 2010 text effects
//! * `inspect`       — Inspect Document: find and remove hidden or personal information

pub mod charts;
pub mod clipboard;
pub mod citations;
pub mod convert;
pub mod design;
pub mod document;
pub mod edit;
pub mod envelopes;
pub mod find;
pub mod fonts;
pub mod html_import;
pub mod inserts;
pub mod inspect;
pub mod layout;
pub mod math;
pub mod model;
pub mod objects;
pub mod opc;
pub mod pagenum;
pub mod pagestyle;
pub mod paint;
pub mod serpents;
pub mod ornaments;
pub mod chapters;
pub mod pdf;
pub mod print;
pub mod mailmerge;
pub mod proofing;
pub mod props;
pub mod references;
pub mod render;
pub mod review;
pub mod shapes;
pub mod template;
pub mod texttheme;
pub mod wordart;
pub mod xml;
