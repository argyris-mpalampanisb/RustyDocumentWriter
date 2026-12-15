//! The RustyDocumentWriter desktop application (egui/eframe).

mod backstage;
mod canvas;
mod cmds2;
mod refs_ui;
mod review_ui;
mod design_ui;
mod objects_ui;
mod icons;
mod ribbon;
mod wordart_ui;
mod views;
mod mailings_ui;
mod print_ui;
pub mod theme;
mod files;
mod inspect_ui;
mod recovery;
mod places;
mod chapters_ui;
mod brush_ui;
mod help;
pub mod i18n;
pub mod settings;

pub use i18n::{tf, tr};

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use rusty_document_writer::document::{Document, HeaderFooter};
use rusty_document_writer::edit::{self, Pos};
use rusty_document_writer::fonts::FontDb;
use rusty_document_writer::layout::{self, Layout, LayoutOptions, Story};
use rusty_document_writer::model::{Block, Paragraph, RunItem};
use rusty_document_writer::props::{Align, LineRule};
use rusty_document_writer::render::Renderer;
use rusty_document_writer::xml::Element;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Tab {
    Home,
    Insert,
    Design,
    Layout,
    References,
    Mailings,
    Review,
    View,
    Help,
    /// Shown first while in the Outline view.
    Outlining,
}

impl Tab {
    pub const ALL: [Tab; 9] = [Tab::Home, Tab::Insert, Tab::Design, Tab::Layout, Tab::References, Tab::Mailings, Tab::Review, Tab::View, Tab::Help];
    pub fn label(self) -> &'static str {
        match self {
            Tab::Home => "Home",
            Tab::Insert => "Insert",
            Tab::Design => "Design",
            Tab::Layout => "Layout",
            Tab::References => "References",
            Tab::Mailings => "Mailings",
            Tab::Review => "Review",
            Tab::View => "View",
            Tab::Help => "Help",
            Tab::Outlining => "Outlining",
        }
    }
}

#[derive(Clone, Debug)]
pub enum Cmd {
    New,
    /// Title bar AutoSave switch.
    ToggleAutoSave,
    /// File ▸ Info ▸ Inspect Document.
    InspectDocument,
    Open,
    OpenPath(PathBuf),
    Export,
    ToggleRibbon,
    RemoveRecent(PathBuf),
    ClearRecent,
    Save,
    SaveAs,
    CloseDoc,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    /// Home ▸ Paste ▸ Paste Options.
    PasteAs(rusty_document_writer::clipboard::PasteMode),
    Toggle(&'static str),
    Underline,
    UnderlineStyle(&'static str),
    UnderlineColor(Option<String>),
    /// Toggle a character effect (`w:outline`, `w:shadow`, `w:emboss`, `w:imprint`,
    /// `w:caps`, `w:smallCaps`, `w:dstrike`), clearing the ones it excludes.
    Effect(&'static str),
    ClearEffects,
    TextTheme(usize),
    VertAlign(&'static str),
    GrowFont,
    ShrinkFont,
    ClearFormat,
    ChangeCase(u8),
    FontFamily(String),
    FontSize(f32),
    FontColor(Option<String>),
    Highlight(Option<String>),
    Align(&'static str),
    Bullets,
    Numbering,
    IndentInc,
    IndentDec,
    LineSpacing(f32),
    ParaShading(Option<String>),
    ParaBorder(bool),
    ShowMarks,
    Style(String),
    Find,
    /// Home ▸ Find ▸ Advanced Find (the Find dialog with its options shown).
    FindAdvanced,
    /// Home ▸ Find ▸ Go To (Ctrl+G).
    GoToDialog,
    SelectAll,
    /// Home ▸ Select ▸ Select Objects: every floating object in the body.
    SelectObjects,
    /// Home ▸ Select ▸ Select Paragraph.
    SelectParagraph,
    PageBreak,
    BlankPage,
    InsertTable(usize, usize),
    InsertPicture,
    /// Insert shape `i` of the built-in 3D shape library, in the current shape colour.
    InsertShape(usize),
    /// Set the colour new shapes are inserted in (`None` = neutral silver).
    ShapeColor(Option<String>),
    /// Open the WordArt dialog for a new WordArt in style `i`.
    NewWordArt(usize),
    /// Open the WordArt dialog for the drawing at (body paragraph path, offset).
    /// Open the WordArt dialog on the drawing at (story, paragraph path, offset).
    EditWordArt(Story, Vec<usize>, usize),
    /// Insert or update the WordArt from the open dialog.
    ApplyWordArt,
    InsertSymbol(char),
    InsertDateTime,
    PageNumber(&'static str, rusty_document_writer::pagenum::Place),
    PageNumberFormat(&'static str),
    /// Restart the caret's section's page numbers at a value, or continue from the previous section.
    PageNumberStart(Option<i32>),
    RemovePageNumbers,
    ApplyPageStyle(&'static str),
    /// Design ▸ Styling Brush on or off.
    ToggleBrush,
    /// A finished brush stroke on a page (page coordinates, points).
    BrushStroke { page: usize, erase: bool, pts: Vec<(f32, f32)>, size: f32 },
    LayerEffect { page: usize, layer: usize, effect: Option<&'static str> },
    RemoveLayer { page: usize, layer: usize },
    /// Insert ▸ Page Number ▸ template page number: an ornament layer around this page's number.
    TemplatePageNumber(&'static str),
    RemovePageStyle,
    Margins(f32, f32, f32, f32),
    Orientation(bool),
    PageSize(f32, f32),
    Columns(usize),
    ColumnBreak,
    SectionBreak(&'static str),
    IndentLeft(f32),
    IndentRight(f32),
    SpaceBefore(f32),
    SpaceAfter(f32),
    PageColor(Option<String>),
    Zoom(f32),
    ZoomOnePage,
    ZoomPageWidth,
    ToggleRuler,
    ToggleNav,
    DarkPage,
    WordCount,
    About,
    /// Help ▸ Help (F1): the Help window.
    HelpWindow,
    /// Help ▸ Contact Support: a new GitHub issue in the browser.
    ContactSupport,
    /// Help ▸ Show Training: the guided tour.
    StartTour,
    Unsupported(&'static str),
    // Objects & Arrange
    SelectObject(Option<(Vec<usize>, usize)>),
    EditObject(Vec<usize>, usize),
    ObjWrap(rusty_document_writer::objects::Wrap),
    ObjPosition(usize, usize),
    ObjOrder(rusty_document_writer::objects::Order),
    ObjAlign(rusty_document_writer::objects::AlignTo),
    ObjAlignTarget(bool),
    ObjRotate(f32),
    ObjRotateTo(f32),
    ObjFlip(bool),
    ObjMove(f32, f32),
    ObjResize(f32, f32),
    ObjMoveInline(Pos),
    ObjGroup(bool),
    ObjDelete,
    ObjRename(Vec<usize>, usize, String),
    ObjHide(Vec<usize>, usize, bool),
    SelectionPane,
    InsertTextBox,
    ApplyObjectText(Vec<usize>, usize, String),
    InsertIcon(char),
    /// Insert a picture from memory: (bytes, extension, name, width pt, height pt).
    InsertPictureBytes(Vec<u8>, String, String, f32, f32),
    SmartArt,
    ApplySmartArt(Option<(Vec<usize>, usize)>, String, Vec<String>),
    InsertChart(rusty_document_writer::charts::ChartKind),
    ApplyChart(Option<(Vec<usize>, usize)>, rusty_document_writer::charts::Chart),
    Screenshot(bool),
    InsertProperty(usize),
    FieldDialog,
    ApplyField(String),
    SaveQuickPart,
    ApplySaveQuickPart(String),
    InsertQuickPart(String),
    DeleteQuickPart(String),
    SignatureLine,
    ApplySignature(String, String, String),
    TextFromFile,
    InsertEquation(Option<String>),
    ApplyEquation(Option<(Vec<usize>, usize)>, String, bool),
    HeaderDesign(bool, &'static str),
    EditHeader(bool),
    RemoveHeader(bool),
    /// Format Painter (sticky = double-click).
    FormatPainter(bool),
    ApplyPainter,
    SortDialog,
    ApplySort(rusty_document_writer::inserts::SortBy, bool, usize, bool),
    // Page & Design
    Theme(usize),
    ThemeColors(usize),
    ThemeFonts(usize),
    ThemeEffects(usize),
    /// Paragraph spacing preset (`None` = the style set's default).
    ParagraphSpacing(Option<usize>),
    SetAsDefault,
    /// Watermark gallery entry.
    Watermark(Option<usize>),
    CustomWatermark,
    ApplyWatermark(Option<rusty_document_writer::design::Watermark>),
    PageBordersDialog,
    ApplyPageBorder(Option<rusty_document_writer::design::PageBorder>, rusty_document_writer::design::ApplyTo),
    LineNumbers(Option<&'static str>),
    SuppressLineNumbers(bool),
    Hyphenation(bool),
    CoverPage(Option<&'static str>),
    /// Drop cap kind (`drop`, `margin` or none), lines, distance from text (pt).
    DropCap(Option<&'static str>, u32, f32),
    DropCapOptions,
    /// Design ▸ Chapters: apply a theme pack (id), open Insert Chapter, insert one.
    ApplyChapterTheme(&'static str),
    InsertChapterDialog,
    InsertChapter(&'static str, rusty_document_writer::chapters::ChapterOptions),
    ChapterContents,
    TapePicture,
    // References
    InsertToc(Option<rusty_document_writer::references::TocOptions>),
    ApplyToc(rusty_document_writer::references::TocOptions),
    RemoveToc,
    UpdateTables,
    AddText(usize),
    InsertFootnote,
    InsertEndnote,
    /// Next/previous (forward?) footnote/endnote (endnote?).
    NextNote(bool, bool),
    ShowNotes,
    InsertCitation(String),
    NewSource(bool),
    ManageSources,
    SaveSource(rusty_document_writer::citations::Source, bool),
    DeleteSource(String),
    CitationStyle(usize),
    InsertBibliography(Option<&'static str>),
    InsertCaption,
    ApplyCaption(String, String, bool, bool),
    TableOfFigures,
    ApplyTableOfFigures(String),
    CrossReference,
    ApplyCrossRef(rusty_document_writer::references::XrefKind, String, rusty_document_writer::references::XrefShow, bool),
    MarkEntry,
    ApplyMarkEntry(String, String, bool),
    InsertIndex,
    ApplyIndex(usize),
    MarkCitation,
    ApplyMarkCitation(String, String, usize),
    InsertToa,
    ApplyToa(Option<usize>),
    Link,
    ApplyLink(String, rusty_document_writer::references::LinkTarget, bool),
    RemoveLink,
    Bookmark,
    ApplyBookmark(String),
    DeleteBookmark(String),
    GoToBookmark(String),
    GoTo(Pos),
    // Review
    Spelling,
    SpellChange(String, bool),
    SpellIgnore(bool),
    SpellAdd(String),
    RecheckDocument,
    Thesaurus,
    ReplaceWord(String),
    ReadAloud,
    Accessibility,
    SetAltText(Vec<usize>, usize, String),
    LanguageDialog,
    ApplyLanguage(String, bool),
    NewComment,
    SetCommentText(String, String),
    DeleteComment(Option<String>),
    DeleteAllComments,
    PrevComment,
    NextComment,
    GoToComment(String),
    ToggleComments,
    TrackChanges(bool),
    SetMarkup(rusty_document_writer::layout::Markup),
    ReviewingPane,
    /// Accept?, how: 0 = and move to next, 1 = this one, 2 = all, 3 = all and stop tracking.
    Resolve(bool, u8),
    ResolveOne(rusty_document_writer::review::Revision, bool),
    NextChange(bool),
    CompareDialog,
    ApplyCompare(PathBuf, PathBuf, String),
    ProtectDialog,
    ApplyProtection(Option<(String, String)>),
    // View
    SetView(views::ViewMode),
    MultiPage,
    ToggleGridlines,
    NewWindow,
    ArrangeAll,
    Split,
    /// Bring a window to the front (0 = the main one).
    FocusWindow(usize),
    /// Outline level (`None` = body text) for the selection; `true` = demote to body text.
    OutlineLevel(Option<u8>),
    /// Promote (true) or demote one level.
    OutlinePromote(bool),
    OutlineMove(bool),
    OutlineExpand(bool),
    OutlineShowLevel(u8),
    // Print
    Print,
    // Mailings
    Mail(mailings_ui::MailCmd),
}

/// A paragraph's spelling results are keyed by (story, path, hash of its text).
pub type SpellKey = (Story, Vec<usize>, u64);
/// Where a text position is on screen: (page index, y, x).
pub type ScreenPos = Option<(usize, f32, f32)>;

struct Snapshot {
    body: Vec<Block>,
    final_sectpr: Element,
    header_footers: HashMap<String, HeaderFooter>,
    numbering: rusty_document_writer::props::Numbering,
    numbering_dirty: bool,
    shell: Element,
    /// Styles, settings and theme parts (shared bytes, so cheap to keep).
    aux: Vec<(String, std::sync::Arc<Vec<u8>>)>,
    notes: (rusty_document_writer::document::Notes, rusty_document_writer::document::Notes, rusty_document_writer::document::Comments),
    caret: Pos,
    anchor: Pos,
}

#[derive(Default)]
pub struct Toolbar {
    pub font: String,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    /// The underline style at the caret (`single`, `double`, `wave`...), if any.
    pub underline_style: Option<String>,
    pub strike: bool,
    pub dstrike: bool,
    pub caps: bool,
    pub small_caps: bool,
    pub outline: bool,
    pub shadow: bool,
    pub emboss: bool,
    pub imprint: bool,
    pub sub: bool,
    pub sup: bool,
    pub align: Option<Align>,
    pub style: String,
    pub ind_left: f32,
    pub ind_right: f32,
    pub before: f32,
    pub after: f32,
    pub line: f32,
    pub list: Option<bool>,
}

pub enum Dialog {
    None,
    Message(String, String),
    ConfirmClose { then: Box<Cmd> },
    WordCount,
    Find,
    Help,
    /// Go To: 0 = page, 1 = heading, 2 = bookmark; the page number typed.
    GoTo { what: u8, page: String },
    /// Documents recovered after a crash.
    Recovered(Vec<recovery::Orphan>),
}

pub struct App {
    pub fonts: Arc<FontDb>,
    pub doc: Document,
    pub layout: Option<Layout>,
    pub layout_dirty: bool,
    pub layout_version: u64,
    pub renderer: Renderer,
    pub textures: HashMap<usize, (egui::TextureHandle, u32, u64)>,
    pub caret: Pos,
    pub anchor: Pos,
    pub pending_rpr: Option<Element>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    last_edit: Option<(&'static str, Instant)>,
    pub zoom: f32,
    pub tab: Tab,
    pub show_marks: bool,
    pub show_ruler: bool,
    pub show_nav: bool,
    pub dark_page: bool,
    /// Colour for inserted library shapes (hex), `None` for the neutral render.
    pub shape_color: Option<String>,
    /// Gallery thumbnails of the shape library, tinted for the given colour.
    pub shape_thumbs: Option<(Option<String>, Vec<egui::TextureHandle>)>,
    /// WordArt gallery tiles, rendered on first use.
    pub wordart_tiles: Option<Vec<egui::TextureHandle>>,
    /// The open WordArt dialog, if any.
    pub wordart_edit: Option<wordart_ui::WordArtEdit>,
    /// The open Page & Design dialog, if any.
    pub design_dlg: Option<design_ui::Dlg>,
    pub refs_dlg: Option<refs_ui::Dlg>,
    pub objects_dlg: Option<objects_ui::Dlg>,
    /// The selected object (body paragraph path, offset; equations: `MATH_OFF + n`).
    pub sel_obj: Option<(Vec<usize>, usize)>,
    /// More objects Ctrl+clicked for grouping.
    pub multi_sel: Vec<(Vec<usize>, usize)>,
    pub obj_drag: Option<objects_ui::ObjDrag>,
    pub align_to_page: bool,
    pub icon_tiles: Option<Vec<(char, egui::TextureHandle)>>,
    /// Format Painter: (run props, paragraph props, sticky).
    pub painter: Option<(Option<Element>, Option<Element>, bool)>,
    /// How the next clipboard paste treats formatting (set by Paste Options; Ctrl+V = keep source).
    pub paste_mode: Option<rusty_document_writer::clipboard::PasteMode>,
    pub review_dlg: Option<review_ui::Dlg>,
    /// How tracked changes are shown, and whether comments are.
    pub markup: layout::Markup,
    pub show_comments: bool,
    /// The pane on the right (Editor, Thesaurus, Accessibility, Reviewing).
    pub side: Option<review_ui::Side>,
    pub speller: rusty_document_writer::proofing::Speller,
    /// Misspellings per paragraph (story, path, text hash).
    pub spell_cache: HashMap<SpellKey, Vec<(usize, usize)>>,
    pub editor_issue: Option<rusty_document_writer::proofing::Issue>,
    pub thesaurus: Option<(String, Option<rusty_document_writer::proofing::Thesaurus>)>,
    pub thes_word: String,
    pub a11y: Vec<rusty_document_writer::proofing::A11yIssue>,
    pub a11y_version: u64,
    /// The comment being edited in its balloon: (id, text).
    pub comment_edit: Option<(String, String)>,
    pub comment_focus: bool,
    pub comment_cancel: bool,
    pub anchor_cache: (u64, Vec<(String, Pos, Pos)>),
    /// The running speech process (Read Aloud).
    pub tts: Option<std::process::Child>,
    /// Spelling suggestions for the word under a right-click.
    pub ctx_issue: Option<(Pos, Pos, String, Vec<String>)>,
    pub backstage: bool,
    pub modified: bool,
    pub desired_x: Option<f32>,
    pub scroll_to_caret: bool,
    pub caret_time: Instant,
    pub font_names: Vec<String>,
    pub tb: Toolbar,
    pub dialog: Dialog,
    pub text_focus: bool,
    pub find_text: String,
    /// The guided tour's current step (Help ▸ Show Training).
    pub tour: Option<usize>,
    pub find_opts: rusty_document_writer::find::FindOpts,
    /// The Find dialog shows its options (Advanced Find).
    pub find_more: bool,
    /// Put the keyboard in Find what (set when the dialog opens).
    pub find_focus: bool,
    /// The Find dialog's last result ("Found 3 matches"...).
    pub find_status: String,
    pub replace_text: String,
    pub recent: Vec<PathBuf>,
    /// (layout_version, words): the word count is only recomputed when the document changes.
    word_cache: std::cell::Cell<(u64, usize)>,
    pub dragging: bool,
    pub pending_scroll: Option<f32>,
    pub view_width: f32,
    pub icon_font: bool,
    pub frame_count: u64,
    pub last_zoom: f32,
    pub zoom_changed: Instant,
    /// A conversion running in the background (see `files`).
    pub job: Option<files::Job>,
    pub settings: settings::Settings,
    /// Ribbon shown temporarily while collapsed (a tab was clicked).
    pub ribbon_peek: bool,
    // View
    pub view: views::ViewMode,
    pub read: views::ReadState,
    pub outline: layout::OutlineView,
    pub multi_page: bool,
    pub gridlines: bool,
    pub grid_spacing: (f32, f32),
    /// Split: where the panes meet (fraction of the height).
    pub split: Option<f32>,
    /// The pane that follows the caret (0/1 = split panes, 10+ = other windows).
    pub active_pane: usize,
    /// Other windows on this document (View ▸ New Window).
    pub windows: Vec<u32>,
    pub next_window: u32,
    pub view_height: f32,
    /// The view geometry the current layout was made for.
    pub geom: Option<layout::ViewGeom>,
    /// Page textures used this frame (the others are freed).
    pub tex_keep: std::collections::HashSet<usize>,
    pub print: print_ui::PrintState,
    pub mail: mailings_ui::MailState,
    /// Counts document changes (AutoRecover writes a copy when it moves).
    pub doc_gen: u64,
    /// When the document last changed (AutoSave waits for a pause in typing).
    pub last_change: Instant,
    pub recovery: recovery::Recovery,
    /// The file a recovered document came from (Save As starts in its folder).
    pub recovered_from: Option<PathBuf>,
    pub inspect: Option<inspect_ui::InspectState>,
    /// The "Welcome back!" banner offering the place this document was left at (see `places`).
    pub welcome: Option<places::Welcome>,
    /// Design ▸ Chapter Theme options, the gallery's emblem thumbnails and the Insert Chapter dialog.
    pub chapter_opts: rusty_document_writer::chapters::ThemeOptions,
    pub chapter_tiles: Option<Vec<egui::TextureHandle>>,
    /// Design ▸ Page Style thumbnails (None for styles without a texture).
    pub page_style_tiles: Option<Vec<Option<egui::TextureHandle>>>,
    /// Design ▸ Styling Brush, while it is the tool in use (None = the pointer).
    pub brush: Option<brush_ui::BrushTool>,
    /// Highlights of the painted areas, per page.
    pub overlay_cache: brush_ui::OverlayCache,
    pub chapter_dlg: Option<chapters_ui::ChapterDlg>,
}

fn recent_path() -> Option<PathBuf> {
    std::env::var("LOCALAPPDATA").or_else(|_| std::env::var("HOME")).ok().map(|b| PathBuf::from(b).join("RustyDocumentWriter").join("recent.txt"))
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, open: Option<PathBuf>, untitled: bool, recovered: bool) -> App {
        let icon_font = theme::install(&cc.egui_ctx);
        let fonts = Arc::new(FontDb::load_system());
        let mut font_names: Vec<String> = fonts.family_names().iter().map(|f| fonts.display_family(f)).collect();
        font_names.sort();
        font_names.dedup();
        let doc = design_ui::new_document();
        let caret = edit::start_of_doc(&doc);
        let settings = settings::Settings::load();
        let mut recent: Vec<PathBuf> = Vec::new();
        let stored = if settings.remember_recent { recent_path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default() } else { String::new() };
        for p in stored.lines() {
            // Canonical form so "docs/a.docx" and "/home/me/docs/a.docx" are one entry.
            if let Ok(p) = std::fs::canonicalize(p) {
                if !recent.contains(&p) {
                    recent.push(p);
                }
            }
        }
        let mut app = App {
            fonts,
            doc,
            layout: None,
            layout_dirty: true,
            layout_version: 0,
            renderer: Renderer::new(),
            textures: HashMap::new(),
            anchor: caret.clone(),
            caret,
            pending_rpr: None,
            undo: Vec::new(),
            redo: Vec::new(),
            last_edit: None,
            zoom: settings.start_zoom,
            tab: Tab::Home,
            show_marks: false,
            show_ruler: settings.show_ruler,
            show_nav: settings.show_nav,
            dark_page: false,
            shape_color: Some("156082".into()),
            shape_thumbs: None,
            wordart_tiles: None,
            wordart_edit: None,
            design_dlg: None,
            refs_dlg: None,
            objects_dlg: None,
            sel_obj: None,
            multi_sel: Vec::new(),
            obj_drag: None,
            align_to_page: false,
            icon_tiles: None,
            painter: None,
            paste_mode: None,
            review_dlg: None,
            markup: layout::Markup::Simple,
            show_comments: true,
            side: None,
            speller: {
                let mut sp = rusty_document_writer::proofing::Speller::default();
                sp.custom = cmds2::load_custom_words();
                sp
            },
            spell_cache: HashMap::new(),
            editor_issue: None,
            thesaurus: None,
            thes_word: String::new(),
            a11y: Vec::new(),
            a11y_version: u64::MAX,
            comment_edit: None,
            comment_focus: false,
            comment_cancel: false,
            anchor_cache: (u64::MAX, Vec::new()),
            tts: None,
            ctx_issue: None,
            backstage: false,
            modified: false,
            desired_x: None,
            scroll_to_caret: false,
            caret_time: Instant::now(),
            font_names,
            tb: Toolbar::default(),
            dialog: Dialog::None,
            text_focus: false,
            find_text: String::new(),
            tour: None,
            find_opts: Default::default(),
            find_more: false,
            find_focus: false,
            find_status: String::new(),
            replace_text: String::new(),
            recent,
            word_cache: std::cell::Cell::new((u64::MAX, 0)),
            dragging: false,
            pending_scroll: None,
            view_width: 1000.0,
            icon_font,
            frame_count: 0,
            last_zoom: settings.start_zoom,
            zoom_changed: Instant::now(),
            job: None,
            settings,
            ribbon_peek: false,
            view: views::ViewMode::Print,
            read: views::ReadState::default(),
            outline: layout::OutlineView::default(),
            multi_page: false,
            gridlines: false,
            grid_spacing: (9.0, 9.0),
            split: None,
            active_pane: 0,
            windows: Vec::new(),
            next_window: 1,
            view_height: 700.0,
            geom: None,
            tex_keep: std::collections::HashSet::new(),
            print: print_ui::PrintState::default(),
            mail: mailings_ui::MailState::default(),
            doc_gen: 0,
            last_change: Instant::now(),
            recovery: recovery::Recovery::new(),
            recovered_from: None,
            inspect: None,
            welcome: None,
            chapter_opts: Default::default(),
            chapter_tiles: None,
            page_style_tiles: None,
            brush: None,
            overlay_cache: Default::default(),
            chapter_dlg: None,
        };
        app.settings.apply(&cc.egui_ctx);
        if recovered && let Some(p) = &open {
            // A recovered document handed over by another window (see `open_recovered`).
            match app.recovery.orphan_at(p) {
                Some(o) => app.open_recovered(&o),
                None => app.dialog = Dialog::Message(tr("Couldn't open the document").into(), tr("The recovered document is no longer there.").into()),
            }
        } else if let Some(p) = open {
            app.open_path(&p);
            if untitled {
                // A merged document or label sheet from another window: a new, unsaved document.
                app.doc.path = None;
                app.modified = true;
                app.welcome = None;
                app.remove_recent(&std::fs::canonicalize(&p).unwrap_or(p.clone()));
                let _ = std::fs::remove_file(&p);
                if let Some(dir) = p.parent() {
                    let _ = std::fs::remove_dir(dir);
                }
            }
        }
        if !recovered && matches!(app.dialog, Dialog::None) {
            let orphans = app.recovery.orphans();
            if !orphans.is_empty() {
                app.dialog = Dialog::Recovered(orphans);
            }
        }
        app
    }

    // ----------------------------------------------------------------- layout

    pub fn ensure_layout(&mut self) {
        if !self.layout_dirty && self.layout.is_some() {
            return;
        }
        let geom = self.view_geom();
        let opts = LayoutOptions {
            show_marks: self.show_marks,
            markup: self.markup,
            show_comments: self.show_comments,
            view: geom.clone(),
            outline: (self.view == views::ViewMode::Outline).then(|| self.outline.clone()),
            highlight_merge: self.mail.highlight && !self.mail.preview,
        };
        self.doc.author = self.settings.user_name.clone();
        // Mailings ▸ Preview Results shows the merged text of the current recipient.
        let preview = if self.mail.preview { self.mail.preview_doc(&self.doc) } else { None };
        // Reuses what the edit didn't change from the previous layout (see layout::reuse).
        self.layout = Some(layout::layout_document_reusing(preview.as_ref().unwrap_or(&self.doc), &self.fonts, &opts, self.layout.take()));
        // Painted page art stays on its page: move its anchors where the text moved, then lay out again.
        if preview.is_none()
            && let Some(l) = self.layout.as_ref()
        {
            let shifts = self.doc.sync_paint(l);
            if !shifts.is_empty() {
                for sh in &shifts {
                    for pos in [&mut self.caret, &mut self.anchor] {
                        if pos.story == layout::Story::Body && pos.path == sh.path && (pos.off > sh.off || (sh.delta > 0 && pos.off == sh.off)) {
                            pos.off = (pos.off as isize + sh.delta).max(0) as usize;
                        }
                    }
                }
                self.doc_gen += 1;
                self.layout = Some(layout::layout_document_reusing(&self.doc, &self.fonts, &opts, self.layout.take()));
            }
        }
        self.geom = geom;
        self.layout_dirty = false;
        self.layout_version += 1;
        self.caret = edit::clamp(&self.doc, &self.caret);
        self.anchor = edit::clamp(&self.doc, &self.anchor);
        self.update_toolbar();
        views::outline_visible_caret(self);
    }

    /// The document's name as shown: the library's names for new documents ("Document1",
    /// "Compare Result") in the interface language, anything else as it is.
    pub fn doc_title(&self) -> String {
        let t = self.doc.title();
        if self.doc.path.is_none() && matches!(self.doc.name_hint.as_deref(), None | Some("Compare Result")) { tr(&t).to_string() } else { t }
    }

    pub fn invalidate(&mut self) {
        self.layout_dirty = true;
        self.modified = true;
        self.doc_gen += 1;
        self.last_change = Instant::now();
    }

    /// Find the (page, line) showing a position.
    pub fn locate(&self, pos: &Pos) -> Option<(usize, &layout::LineInfo)> {
        let l = self.layout.as_ref()?;
        let mut best: Option<(usize, &layout::LineInfo)> = None;
        for (pi, p) in l.pages.iter().enumerate() {
            for li in &p.lines {
                if li.story != pos.story || li.path != pos.path {
                    continue;
                }
                if pos.off >= li.start && (pos.off < li.end || (pos.off == li.end && li.end == li.para_len)) {
                    return Some((pi, li));
                }
                if li.start <= pos.off {
                    best = Some((pi, li));
                }
                if best.is_none() {
                    best = Some((pi, li));
                }
            }
            // Headers repeat on every page: stop at the first page that has the story.
            if pos.story != Story::Body && best.is_some() {
                break;
            }
        }
        best
    }

    // ----------------------------------------------------------------- undo

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            body: self.doc.body.clone(),
            final_sectpr: self.doc.final_sectpr.clone(),
            header_footers: self.doc.header_footers.clone(),
            numbering: self.doc.numbering.clone(),
            numbering_dirty: self.doc.numbering_dirty,
            shell: self.doc.shell.clone(),
            aux: self.doc.aux_state(),
            notes: (self.doc.footnotes.clone(), self.doc.endnotes.clone(), self.doc.comments.clone()),
            caret: self.caret.clone(),
            anchor: self.anchor.clone(),
        }
    }

    fn restore(&mut self, s: Snapshot) {
        self.doc.body = s.body;
        self.doc.final_sectpr = s.final_sectpr;
        self.doc.header_footers = s.header_footers;
        self.doc.numbering = s.numbering;
        self.doc.numbering_dirty = s.numbering_dirty;
        self.doc.shell = s.shell;
        self.doc.restore_aux(&s.aux);
        (self.doc.footnotes, self.doc.endnotes, self.doc.comments) = s.notes;
        self.caret = s.caret;
        self.anchor = s.anchor;
        self.invalidate();
        self.scroll_to_caret = true;
    }

    /// Record an undo point. Consecutive edits of the same kind within 1.5s are merged.
    pub fn checkpoint(&mut self, kind: &'static str) {
        let merge = matches!(self.last_edit, Some((k, t)) if k == kind && (kind == "type" || kind == "delete") && t.elapsed().as_secs_f32() < 1.5);
        if !merge {
            let s = self.snapshot();
            self.undo.push(s);
            if self.undo.len() > 200 {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.last_edit = Some((kind, Instant::now()));
    }

    pub fn undo(&mut self) {
        if let Some(s) = self.undo.pop() {
            let cur = self.snapshot();
            self.redo.push(cur);
            self.restore(s);
            self.last_edit = None;
            self.spell_cache.clear();
        }
    }

    pub fn redo(&mut self) {
        if let Some(s) = self.redo.pop() {
            let cur = self.snapshot();
            self.undo.push(cur);
            self.restore(s);
            self.last_edit = None;
            self.spell_cache.clear();
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    // ----------------------------------------------------------------- selection

    pub fn has_sel(&self) -> bool {
        self.caret != self.anchor
    }

    pub fn sel(&self) -> (Pos, Pos) {
        if self.anchor.cmp_doc(&self.caret) == std::cmp::Ordering::Greater {
            (self.caret.clone(), self.anchor.clone())
        } else {
            (self.anchor.clone(), self.caret.clone())
        }
    }

    pub fn set_caret(&mut self, p: Pos, extend: bool) {
        self.caret = edit::clamp(&self.doc, &p);
        if !extend {
            self.anchor = self.caret.clone();
        }
        self.caret_time = Instant::now();
        self.scroll_to_caret = true;
        self.pending_rpr = None;
        self.update_toolbar();
    }

    fn delete_selection(&mut self) {
        if self.has_sel() {
            let (a, b) = self.sel();
            let p = edit::delete_range(&mut self.doc, &a, &b);
            self.caret = p.clone();
            self.anchor = p;
            self.invalidate();
        }
    }

    pub fn current_rpr(&self) -> Option<Element> {
        if let Some(p) = &self.pending_rpr {
            return Some(p.clone());
        }
        edit::para(&self.doc, &self.caret).and_then(|p| p.rpr_at(self.caret.off)).map(|mut r| {
            // Typing after a hyperlink doesn't continue the Hyperlink character style.
            if r.child("w:rStyle").and_then(|s| s.attr("w:val")) == Some("Hyperlink") {
                r.remove_child("w:rStyle");
            }
            r
        })
    }

    // ----------------------------------------------------------------- typing

    /// Copy the selection (or the selected object) with its formatting: plain text goes on the
    /// system clipboard, the formatted copy stays in the app (`clipboard`).
    fn copy_to_clipboard(&mut self, ctx: &egui::Context) {
        use rusty_document_writer::clipboard;
        // A selected object wins: the click that selected it can leave a caret selection
        // around its anchor.
        let frag = if let Some((path, off)) = self.sel_obj.clone() {
            self.doc.copy_object(&Story::Body, &path, off)
        } else if self.has_sel() {
            let (a, b) = self.sel();
            Some(self.doc.copy_fragment(&a, &b))
        } else {
            None
        };
        if let Some(f) = frag {
            ctx.copy_text(f.text.clone());
            clipboard::set(f);
        }
    }

    /// Paste clipboard text: our own formatted copy when the text is still the one we copied,
    /// otherwise (or with Keep Text Only / Ctrl+Shift+V) as typed text.
    pub fn paste_text(&mut self, text: &str, text_only: bool) {
        use rusty_document_writer::clipboard::{self, PasteMode};
        let mode = if text_only { PasteMode::TextOnly } else { self.paste_mode.take().unwrap_or(PasteMode::KeepSource) };
        // Our own copy, else another program's formatted copy (its clipboard HTML).
        let frag = if mode == PasteMode::TextOnly { None } else { clipboard::matching(text).or_else(|| system_html().and_then(|h| clipboard::Fragment::from_html(&h))) };
        let Some(frag) = frag else {
            let t = text.replace("\r\n", "\n").replace('\r', "\n");
            // A copied object has no text of its own.
            if t != clipboard::OBJECT_TEXT {
                self.type_text(&t);
            }
            return;
        };
        if self.blocked(None) {
            return;
        }
        self.checkpoint("paste");
        self.delete_selection();
        let at = self.caret.clone();
        let p = self.doc.paste_fragment(&at, &frag, mode);
        self.caret = edit::clamp(&self.doc, &p);
        self.anchor = self.caret.clone();
        self.sel_obj = None;
        self.pending_rpr = None;
        self.invalidate();
        self.after_edit();
    }

    pub fn type_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if self.blocked(None) {
            return;
        }
        self.checkpoint("type");
        let rpr = self.current_rpr();
        self.delete_selection();
        let p = edit::insert_text(&mut self.doc, &self.caret.clone(), text, rpr);
        self.caret = p.clone();
        self.anchor = p;
        self.pending_rpr = None;
        self.invalidate();
        self.after_edit();
    }

    pub fn enter(&mut self) {
        if self.blocked(None) {
            return;
        }
        self.checkpoint("enter");
        self.delete_selection();
        let p = edit::split_paragraph(&mut self.doc, &self.caret.clone());
        self.caret = p.clone();
        self.anchor = p;
        self.invalidate();
        self.after_edit();
    }

    pub fn insert_break(&mut self, kind: Option<&str>) {
        if self.blocked(None) {
            return;
        }
        self.checkpoint("break");
        self.delete_selection();
        let rpr = self.current_rpr();
        let p = edit::insert_item(&mut self.doc, &self.caret.clone(), RunItem::Break { kind: kind.map(str::to_string), clear: None }, rpr);
        self.caret = p.clone();
        self.anchor = p;
        self.invalidate();
        self.after_edit();
    }

    pub fn backspace(&mut self, word: bool) {
        if self.blocked(None) {
            return;
        }
        self.checkpoint("delete");
        if self.has_sel() {
            self.delete_selection();
        } else if word {
            let start = edit::para(&self.doc, &self.caret).map(|p| edit::word_left(p, self.caret.off)).unwrap_or(0);
            let a = Pos { off: start, ..self.caret.clone() };
            let b = self.caret.clone();
            let p = edit::delete_range(&mut self.doc, &a, &b);
            self.caret = p.clone();
            self.anchor = p;
        } else {
            let p = edit::backspace(&mut self.doc, &self.caret.clone());
            self.caret = p.clone();
            self.anchor = p;
        }
        self.invalidate();
        self.after_edit();
    }

    pub fn delete(&mut self, word: bool) {
        if self.blocked(None) {
            return;
        }
        self.checkpoint("delete");
        if self.has_sel() {
            self.delete_selection();
        } else if word {
            let end = edit::para(&self.doc, &self.caret).map(|p| edit::word_right(p, self.caret.off)).unwrap_or(0);
            let b = Pos { off: end, ..self.caret.clone() };
            let a = self.caret.clone();
            edit::delete_range(&mut self.doc, &a, &b);
        } else {
            edit::delete_forward(&mut self.doc, &self.caret.clone());
        }
        self.invalidate();
        self.after_edit();
    }

    fn after_edit(&mut self) {
        self.caret_time = Instant::now();
        self.scroll_to_caret = true;
        self.desired_x = None;
    }

    // ----------------------------------------------------------------- formatting helpers

    /// Insert a picture at the caret, `w_pt` x `h_pt`, shrunk to fit the text column.
    fn insert_picture(&mut self, bytes: Vec<u8>, ext: &str, name: &str, mut w_pt: f32, mut h_pt: f32) {
        self.checkpoint("picture");
        let sect = self.doc.sections();
        let s = &sect.last().unwrap().1;
        let max_w = s.page_w - s.margin_left - s.margin_right;
        if w_pt > max_w {
            h_pt *= max_w / w_pt;
            w_pt = max_w;
        }
        let rid = self.doc.add_image(bytes, ext);
        let id = self.doc.next_drawing_id();
        let d = edit::image_drawing(&rid, w_pt, h_pt, id, name);
        self.delete_selection();
        let p = edit::insert_item(&mut self.doc, &self.caret.clone(), RunItem::Drawing(d), None);
        self.caret = p.clone();
        self.anchor = p;
        self.invalidate();
    }

    fn format_run(&mut self, f: &dyn Fn(&mut Element)) {
        if self.has_sel() {
            self.checkpoint("format");
            let (a, b) = self.sel();
            edit::format_runs(&mut self.doc, &a, &b, f);
            self.invalidate();
        } else {
            // Apply to the next typed text (standard behaviour), or the paragraph mark if empty.
            let mut r = self.current_rpr().unwrap_or_else(|| Element::new("w:rPr"));
            f(&mut r);
            let empty = edit::para(&self.doc, &self.caret).is_some_and(|p| p.char_len() == 0);
            if empty {
                self.checkpoint("format");
                let c = self.caret.clone();
                edit::format_runs(&mut self.doc, &c, &c, f);
                if let Some(p) = edit::para_mut(&mut self.doc, &c.story, &c.path) {
                    let mark = p.ppr_mut().ensure_child("w:rPr", rusty_document_writer::props::PPR_ORDER);
                    f(mark);
                }
                self.invalidate();
            }
            self.pending_rpr = Some(r);
        }
        self.update_toolbar();
    }

    fn format_para(&mut self, f: &dyn Fn(&mut Element)) {
        self.checkpoint("para");
        let (a, b) = self.sel();
        edit::format_paras(&mut self.doc, &a, &b, f);
        self.invalidate();
        self.update_toolbar();
    }

    /// A Page & Design edit of the whole document, as one undo step.
    fn design_edit(&mut self, f: impl FnOnce(&mut Document)) {
        self.checkpoint("design");
        f(&mut self.doc);
        self.invalidate();
    }

    fn section_edit(&mut self, f: &dyn Fn(&mut Element)) {
        self.checkpoint("section");
        let idx = self.caret.path.first().copied().unwrap_or(0);
        let s = self.doc.sectpr_for_block_mut(idx);
        f(s);
        self.invalidate();
    }

    pub fn update_toolbar(&mut self) {
        let res = self.doc.resolver();
        let p = edit::para(&self.doc, &self.caret);
        let ppr = p.and_then(|p| p.ppr.as_ref());
        let pp = res.para(ppr, None);
        let rpr = self.pending_rpr.clone().or_else(|| p.and_then(|p| p.rpr_at(self.caret.off)));
        let rp = res.run(&pp.style_id, rpr.as_ref(), None);
        let theme = &self.doc.theme;
        self.tb.font = if rp.font_ascii == theme.minor_latin {
            tf("{} (Body)", &[&rp.font_ascii])
        } else if rp.font_ascii == theme.major_latin {
            tf("{} (Headings)", &[&rp.font_ascii])
        } else {
            rp.font_ascii.clone()
        };
        self.tb.size = rp.size;
        self.tb.bold = rp.bold;
        self.tb.italic = rp.italic;
        self.tb.underline = rp.underline.is_some();
        self.tb.underline_style = rp.underline.clone();
        self.tb.strike = rp.strike;
        self.tb.dstrike = rp.dstrike;
        self.tb.caps = rp.caps;
        self.tb.small_caps = rp.small_caps;
        self.tb.outline = rp.outline;
        self.tb.shadow = rp.shadow;
        self.tb.emboss = rp.emboss;
        self.tb.imprint = rp.imprint;
        self.tb.sub = rp.vert_align == rusty_document_writer::props::VertAlign::Sub;
        self.tb.sup = rp.vert_align == rusty_document_writer::props::VertAlign::Super;
        self.tb.align = Some(pp.align);
        self.tb.style = pp.style_id.clone();
        self.tb.ind_left = pp.ind_left;
        self.tb.ind_right = pp.ind_right;
        self.tb.before = pp.space_before;
        self.tb.after = pp.space_after;
        self.tb.line = match pp.line {
            LineRule::Auto(m) => m,
            _ => 1.0,
        };
        self.tb.list = pp.num.as_ref().and_then(|(id, l)| self.doc.numbering.level(id, *l, &self.doc.styles)).map(|l| l.num_fmt == "bullet");
    }

    // ----------------------------------------------------------------- files

    fn after_load(&mut self) {
        self.doc.ensure_nonempty();
        self.caret = edit::start_of_doc(&self.doc);
        self.anchor = self.caret.clone();
        self.undo.clear();
        self.redo.clear();
        self.layout_dirty = true;
        self.layout = None;
        self.textures.clear();
        self.modified = false;
        self.backstage = false;
        self.pending_scroll = Some(0.0);
        self.pending_rpr = None;
        self.mail_after_load();
        self.outline.collapsed.clear();
        self.doc_gen += 1;
        self.recovered_from = None;
        self.inspect = None;
        self.welcome = None;
        // A newly opened document is checked from scratch: Ignore All applies to one document
        // (as in Word), and no squiggles are carried over from the previous one.
        self.speller.recheck();
        self.spell_cache.clear();
        self.editor_issue = None;
    }

    fn push_recent(&mut self, p: &Path) {
        // File ▸ Options ▸ Privacy: don't remember what was opened.
        if !self.settings.remember_recent {
            return;
        }
        let p = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        self.recent.retain(|x| x != &p);
        self.recent.insert(0, p);
        self.recent.truncate(15);
        self.save_recent();
    }

    pub fn remove_recent(&mut self, p: &Path) {
        self.recent.retain(|x| x != p);
        self.save_recent();
    }

    fn save_recent(&self) {
        if let Some(rp) = recent_path() {
            // An empty list leaves no file behind.
            if self.recent.is_empty() {
                let _ = std::fs::remove_file(rp);
                return;
            }
            let _ = std::fs::create_dir_all(rp.parent().unwrap());
            let _ = std::fs::write(rp, self.recent.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\n"));
        }
    }

    fn save(&mut self, force_dialog: bool) -> bool {
        let Some(path) = self.save_target(force_dialog) else { return false };
        let dropped_macros = files::drops_macros(&self.doc, &path);
        match self.doc.save_as(&path) {
            Ok(()) => {
                self.modified = false;
                self.push_recent(&path);
                // A crash later still knows where this file was left.
                self.remember_place();
                if dropped_macros {
                    self.dialog = Dialog::Message(
                        tr("Macros were removed").into(),
                        tr("This type of file can't contain macros, so they were left out. To keep them, save as a Word Macro-Enabled Document (.docm).").into(),
                    );
                }
                true
            }
            Err(e) => {
                self.dialog = Dialog::Message(tr("Couldn't save the document").into(), e);
                false
            }
        }
    }

    // ----------------------------------------------------------------- commands

    pub fn run(&mut self, cmd: Cmd, ctx: &egui::Context) {
        if self.blocked(Some(&cmd)) {
            return;
        }
        let Some(cmd) = self.run_refs_review(cmd) else { return };
        let Some(cmd) = self.run_objects(cmd) else { return };
        match cmd {
            Cmd::New => {
                if self.modified {
                    self.dialog = Dialog::ConfirmClose { then: Box::new(Cmd::New) };
                    return;
                }
                self.remember_place();
                self.doc = design_ui::new_document();
                self.after_load();
            }
            Cmd::Open => {
                if self.modified {
                    self.dialog = Dialog::ConfirmClose { then: Box::new(Cmd::Open) };
                    return;
                }
                let all: Vec<&str> = files::WORD_EXTS.iter().chain(files::IMPORT_EXTS).copied().collect();
                let picked = rfd::FileDialog::new()
                    .add_filter(tr("All Documents"), &all)
                    .add_filter(tr("Word Documents"), files::WORD_EXTS)
                    .add_filter(tr("Other Documents (converted with LibreOffice)"), files::IMPORT_EXTS)
                    .pick_file();
                if let Some(p) = picked {
                    self.open_path(&p);
                }
            }
            Cmd::OpenPath(p) => {
                if self.modified {
                    self.dialog = Dialog::ConfirmClose { then: Box::new(Cmd::OpenPath(p)) };
                    return;
                }
                self.open_path(&p);
            }
            Cmd::RemoveRecent(p) => {
                places::forget(&p);
                self.remove_recent(&p);
            }
            Cmd::ClearRecent => {
                places::forget_all();
                self.recent.clear();
                self.save_recent();
            }
            Cmd::Save => {
                self.save(false);
            }
            Cmd::ToggleAutoSave => self.toggle_autosave(),
            Cmd::InspectDocument => self.inspect = Some(inspect_ui::InspectState::new()),
            Cmd::SaveAs => {
                self.save(true);
            }
            Cmd::Export => self.export(),
            Cmd::CloseDoc => {
                if self.modified {
                    self.dialog = Dialog::ConfirmClose { then: Box::new(Cmd::CloseDoc) };
                    return;
                }
                self.remember_place();
                self.doc = design_ui::new_document();
                self.after_load();
            }
            Cmd::Undo => self.undo(),
            Cmd::Redo => self.redo(),
            Cmd::Copy => {
                self.copy_to_clipboard(ctx);
            }
            Cmd::Cut => {
                if self.has_sel() {
                    self.copy_to_clipboard(ctx);
                    self.backspace(false);
                } else if self.sel_obj.is_some() {
                    self.copy_to_clipboard(ctx);
                    self.run(Cmd::ObjDelete, ctx);
                }
            }
            Cmd::Paste => {
                // egui delivers clipboard contents as an Event::Paste handled by the canvas.
                self.paste_mode = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            }
            Cmd::PasteAs(mode) => {
                self.paste_mode = Some(mode);
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            }
            Cmd::Toggle(name) => {
                let on = match name {
                    "w:b" => !self.tb.bold,
                    "w:i" => !self.tb.italic,
                    "w:strike" => !self.tb.strike,
                    _ => true,
                };
                if name == "w:strike" {
                    self.format_run(&move |r| edit::set_effect(r, name, on));
                } else {
                    self.format_run(&move |r| edit::set_toggle(r, name, on));
                }
            }
            Cmd::Effect(name) => {
                let on = !match name {
                    "w:dstrike" => self.tb.dstrike,
                    "w:caps" => self.tb.caps,
                    "w:smallCaps" => self.tb.small_caps,
                    "w:outline" => self.tb.outline,
                    "w:shadow" => self.tb.shadow,
                    "w:emboss" => self.tb.emboss,
                    "w:imprint" => self.tb.imprint,
                    _ => false,
                };
                self.format_run(&move |r| edit::set_effect(r, name, on));
            }
            Cmd::ClearEffects => self.format_run(&edit::clear_effects),
            Cmd::TextTheme(i) => {
                if let Some(t) = rusty_document_writer::texttheme::THEMES.get(i).copied() {
                    self.format_run(&move |r| t.apply(r));
                }
            }
            Cmd::UnderlineStyle(style) => {
                // Picking the style already applied turns the underline off, like the toolbar toggle.
                let off = style == "none" || self.tb.underline_style.as_deref() == Some(style);
                self.format_run(&move |r| edit::set_underline_style(r, if off { None } else { Some(style) }));
            }
            Cmd::UnderlineColor(c) => self.format_run(&move |r| edit::set_underline_color(r, c.as_deref())),
            Cmd::Underline => {
                let on = !self.tb.underline;
                self.format_run(&move |r| edit::set_underline(r, on));
            }
            Cmd::VertAlign(v) => {
                let cur = if v == "subscript" { self.tb.sub } else { self.tb.sup };
                self.format_run(&move |r| edit::set_vert_align(r, if cur { None } else { Some(v) }));
            }
            Cmd::GrowFont | Cmd::ShrinkFont => {
                const SIZES: [f32; 16] = [8.0, 9.0, 10.0, 10.5, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0, 36.0, 48.0, 72.0, 96.0];
                let cur = self.tb.size;
                let n = if matches!(cmd, Cmd::GrowFont) {
                    SIZES.iter().copied().find(|s| *s > cur + 0.01).unwrap_or(cur + 10.0)
                } else {
                    SIZES.iter().rev().copied().find(|s| *s < cur - 0.01).unwrap_or((cur - 1.0).max(1.0))
                };
                self.format_run(&move |r| edit::set_size(r, n));
            }
            Cmd::FontSize(s) => self.format_run(&move |r| edit::set_size(r, s)),
            Cmd::FontFamily(f) => self.format_run(&move |r| edit::set_font(r, &f)),
            Cmd::FontColor(c) => self.format_run(&move |r| edit::set_color(r, c.as_deref())),
            Cmd::Highlight(c) => self.format_run(&move |r| edit::set_highlight(r, c.as_deref())),
            Cmd::ClearFormat => {
                self.checkpoint("format");
                let (a, b) = self.sel();
                edit::format_runs(&mut self.doc, &a, &b, &|r| r.children.clear());
                edit::format_paras(&mut self.doc, &a, &b, &|p| {
                    let keep: Vec<Element> = ["w:numPr", "w:sectPr"].iter().filter_map(|n| p.child(n).cloned()).collect();
                    p.children.clear();
                    for k in keep {
                        p.set_child(k, rusty_document_writer::props::PPR_ORDER);
                    }
                });
                self.pending_rpr = None;
                self.invalidate();
                self.update_toolbar();
            }
            Cmd::ChangeCase(mode) => {
                if self.has_sel() {
                    let (a, b) = self.sel();
                    let text = edit::selected_text(&self.doc, &a, &b);
                    let new = match mode {
                        0 => text.to_uppercase(),
                        1 => text.to_lowercase(),
                        _ => text
                            .split(' ')
                            .map(|w| {
                                let mut c = w.chars();
                                c.next().map(|f| f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase()).unwrap_or_default()
                            })
                            .collect::<Vec<_>>()
                            .join(" "),
                    };
                    if new.chars().count() == text.chars().count() && !text.contains('\n') {
                        self.checkpoint("format");
                        let rpr = edit::para(&self.doc, &a).and_then(|p| p.rpr_at(a.off + 1));
                        edit::delete_range(&mut self.doc, &a, &b);
                        let end = edit::insert_text(&mut self.doc, &a, &new, rpr);
                        self.anchor = a;
                        self.caret = end;
                        self.invalidate();
                    }
                }
            }
            Cmd::Align(jc) => self.format_para(&move |p| edit::set_jc(p, jc)),
            Cmd::Style(id) => {
                let id2 = id.clone();
                self.format_para(&move |p| edit::set_style(p, &id2));
            }
            Cmd::Bullets | Cmd::Numbering => {
                let bullet = matches!(cmd, Cmd::Bullets);
                if self.tb.list == Some(bullet) {
                    self.format_para(&|p| edit::set_numbering(p, None, 0));
                } else {
                    self.checkpoint("list");
                    let id = self.doc.add_list(bullet);
                    let (a, b) = self.sel();
                    edit::format_paras(&mut self.doc, &a, &b, &|p| edit::set_numbering(p, Some(&id), 0));
                    self.invalidate();
                    self.update_toolbar();
                }
            }
            Cmd::IndentInc | Cmd::IndentDec => {
                let inc = matches!(cmd, Cmd::IndentInc);
                // In a list, change level; otherwise move the left indent by 0.5".
                let in_list = self.tb.list.is_some();
                if in_list {
                    self.format_para(&move |p| {
                        if let Some(np) = p.child_mut("w:numPr") {
                            let il = np.child("w:ilvl").and_then(|e| e.attr("w:val")).and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
                            let nl = (il + if inc { 1 } else { -1 }).clamp(0, 8);
                            np.set_child(Element::new("w:ilvl").with_attr("w:val", nl.to_string()), &["w:ilvl", "w:numId"]);
                        }
                    });
                } else {
                    let cur = self.tb.ind_left;
                    let n = if inc { ((cur / 36.0).floor() + 1.0) * 36.0 } else { ((cur / 36.0).ceil() - 1.0).max(0.0) * 36.0 };
                    self.format_para(&move |p| edit::set_indent(p, Some(n), None));
                }
            }
            Cmd::LineSpacing(m) => self.format_para(&move |p| edit::set_spacing(p, None, None, Some((m, "auto")))),
            Cmd::SpaceBefore(v) => self.format_para(&move |p| edit::set_spacing(p, Some(v), None, None)),
            Cmd::SpaceAfter(v) => self.format_para(&move |p| edit::set_spacing(p, None, Some(v), None)),
            Cmd::IndentLeft(v) => self.format_para(&move |p| edit::set_indent(p, Some(v), None)),
            Cmd::IndentRight(v) => self.format_para(&move |p| edit::set_indent(p, None, Some(v))),
            Cmd::ParaShading(c) => self.format_para(&move |p| match &c {
                Some(h) => p.set_child(Element::new("w:shd").with_attr("w:val", "clear").with_attr("w:color", "auto").with_attr("w:fill", h.as_str()), rusty_document_writer::props::PPR_ORDER),
                None => p.remove_child("w:shd"),
            }),
            Cmd::ParaBorder(on) => self.format_para(&move |p| {
                if on {
                    let b = |n: &str| Element::new(n).with_attr("w:val", "single").with_attr("w:sz", "4").with_attr("w:space", "1").with_attr("w:color", "auto");
                    p.set_child(Element::new("w:pBdr").with_child(b("w:top")).with_child(b("w:left")).with_child(b("w:bottom")).with_child(b("w:right")), rusty_document_writer::props::PPR_ORDER);
                } else {
                    p.remove_child("w:pBdr");
                }
            }),
            Cmd::ShowMarks => {
                self.show_marks = !self.show_marks;
                self.layout_dirty = true;
            }
            Cmd::Find => {
                self.find_focus = true;
                self.find_status.clear();
                self.dialog = Dialog::Find;
            }
            Cmd::FindAdvanced => {
                self.find_focus = true;
                self.find_more = true;
                self.find_status.clear();
                self.dialog = Dialog::Find;
            }
            Cmd::GoToDialog => {
                let page = self.locate(&self.caret).map(|(pi, _)| (pi + 1).to_string()).unwrap_or_default();
                self.dialog = Dialog::GoTo { what: 0, page };
            }
            Cmd::SelectObjects => {
                let objs = rusty_document_writer::objects::all_objects(&self.doc);
                self.multi_sel = objs.iter().map(|(p, o, _)| (p.clone(), *o)).collect();
                self.sel_obj = self.multi_sel.first().cloned();
                self.anchor = self.caret.clone();
                if self.multi_sel.is_empty() {
                    self.dialog = Dialog::Message(tr("Select Objects").into(), tr("This document has no floating objects (pictures, shapes, text boxes or WordArt in front of or behind text).").into());
                }
            }
            Cmd::SelectParagraph => {
                let len = edit::para_len(&self.doc, &self.caret.story, &self.caret.path);
                self.anchor = Pos { off: 0, ..self.caret.clone() };
                self.caret = Pos { off: len, ..self.caret.clone() };
            }
            Cmd::SelectAll => {
                let s = edit::start_of_doc(&self.doc);
                let e = edit::end_of_doc(&self.doc);
                self.anchor = s;
                self.caret = e;
            }
            Cmd::PageBreak => self.insert_break(Some("page")),
            Cmd::ColumnBreak => self.insert_break(Some("column")),
            Cmd::BlankPage => {
                self.insert_break(Some("page"));
                self.insert_break(Some("page"));
                let mut p = self.caret.clone();
                p.off -= 1;
                self.set_caret(p, false);
            }
            Cmd::SectionBreak(kind) => {
                self.checkpoint("section");
                let c = self.caret.clone();
                let next = edit::split_paragraph(&mut self.doc, &c);
                // The current section's properties move to the paragraph before the break.
                let sect_idx = c.path[0];
                let mut sp = self.doc.sectpr_for_block_mut(next.path[0]).clone();
                sp.set_child(Element::new("w:type").with_attr("w:val", kind), rusty_document_writer::props::SECTPR_ORDER);
                let cur = self.doc.sectpr_for_block_mut(next.path[0]);
                cur.set_child(Element::new("w:type").with_attr("w:val", kind), rusty_document_writer::props::SECTPR_ORDER);
                sp.remove_child("w:type");
                if let Some(Block::Paragraph(p)) = self.doc.body.get_mut(sect_idx) {
                    p.ppr_mut().set_child(sp, rusty_document_writer::props::PPR_ORDER);
                }
                self.caret = next.clone();
                self.anchor = next;
                self.invalidate();
            }
            Cmd::InsertTable(r, c) => {
                self.checkpoint("table");
                let sect = self.doc.sections();
                let s = &sect.iter().find(|(end, _)| *end >= self.caret.path[0]).unwrap_or(sect.last().unwrap()).1;
                let w = ((s.page_w - s.margin_left - s.margin_right) * 20.0) as i32;
                let t = edit::new_table(r, c, w);
                let p = edit::insert_block_at(&mut self.doc, &self.caret.clone(), Block::Table(t));
                self.caret = p.clone();
                self.anchor = p;
                self.invalidate();
            }
            Cmd::InsertPicture => {
                if let Some(path) = rfd::FileDialog::new().add_filter(tr("Pictures"), &["png", "jpg", "jpeg", "gif", "bmp", "tif", "tiff"]).pick_file() {
                    match std::fs::read(&path) {
                        Ok(bytes) => match image::load_from_memory(&bytes).map(|i| (i.width(), i.height())) {
                            Ok((w, h)) => {
                                let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("png").to_string();
                                let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                                self.insert_picture(bytes, &ext, &name, w as f32 * 0.75, h as f32 * 0.75);
                            }
                            Err(e) => self.dialog = Dialog::Message(tr("Unsupported picture").into(), e.to_string()),
                        },
                        Err(e) => self.dialog = Dialog::Message(tr("Couldn't read the picture").into(), e.to_string()),
                    }
                }
            }
            Cmd::InsertShape(i) => {
                use rusty_document_writer::shapes;
                if let Some(shape) = shapes::SHAPES.get(i) {
                    let color = self.shape_color.as_deref().and_then(rusty_document_writer::props::Color::from_hex);
                    let png = shapes::tinted_png(shape, color);
                    if let Ok(img) = image::load_from_memory(&png) {
                        // 1.5 inches on the longer side.
                        let k = 108.0 / img.width().max(img.height()) as f32;
                        let (w, h) = (img.width() as f32 * k, img.height() as f32 * k);
                        self.insert_picture(png, "png", shape.name, w, h);
                    }
                }
            }
            Cmd::ShapeColor(c) => self.shape_color = c,
            Cmd::NewWordArt(style) => {
                let theme_font = self.doc.theme.major_latin.clone();
                let font = if theme_font.is_empty() { "Arial".to_string() } else { theme_font };
                let art = rusty_document_writer::wordart::WordArt { style, text: tr("Your text here").into(), font, size: 40.0, ..Default::default() };
                self.wordart_edit = Some(wordart_ui::WordArtEdit::new(None, art));
            }
            Cmd::EditWordArt(story, path, off) => {
                let art = edit::drawing_at_mut(&mut self.doc, &story, &path, off).and_then(|d| rusty_document_writer::wordart::read(d));
                if let Some(art) = art {
                    self.wordart_edit = Some(wordart_ui::WordArtEdit::new(Some((story, path, off)), art));
                }
            }
            Cmd::ApplyWordArt => {
                use rusty_document_writer::wordart;
                if let Some(ed) = self.wordart_edit.take() {
                    self.checkpoint("wordart");
                    let fonts = self.fonts.clone();
                    match ed.target {
                        Some((story, path, off)) => {
                            if let Some(item) = edit::drawing_item_mut(&mut self.doc, &story, &path, off) {
                                let old = match item {
                                    RunItem::Drawing(d) | RunItem::Other(d) => d.clone(),
                                    _ => unreachable!(),
                                };
                                let id = old.find_local("docPr").and_then(|e| e.attr("id")).and_then(|v| v.parse().ok()).unwrap_or(1);
                                // Replace the whole item so the fallback copy never goes stale.
                                *item = wordart::run_item(&ed.art, &fonts, id, Some(&old));
                            }
                        }
                        None => {
                            let id = self.doc.next_drawing_id();
                            let item = wordart::run_item(&ed.art, &fonts, id, None);
                            self.delete_selection();
                            // Anchor it in its own paragraph after the caret's, so it never lands on top of
                            // another float anchored in the same paragraph (they would share a position).
                            let mut at = self.caret.clone();
                            let len = edit::para(&self.doc, &at).map(|p| p.char_len()).unwrap_or(0);
                            if len > 0 {
                                at.off = len;
                                at = edit::split_paragraph(&mut self.doc, &at);
                            }
                            let p = edit::insert_item(&mut self.doc, &at, item, None);
                            self.caret = p.clone();
                            self.anchor = p;
                        }
                    }
                    self.invalidate();
                }
            }
            Cmd::InsertSymbol(c) => self.type_text(&c.to_string()),
            Cmd::PageNumber(id, place) => {
                if let Some(st) = rusty_document_writer::pagenum::style(id) {
                    self.checkpoint("pagenum");
                    let words = rusty_document_writer::pagenum::Words { page: tr("Page").to_string(), of: tr("of").to_string() };
                    self.doc.insert_page_number_with(st, place, &words);
                    self.invalidate();
                }
            }
            Cmd::PageNumberFormat(fmt) => {
                self.checkpoint("pagenum");
                self.doc.set_page_number_format(fmt);
                self.invalidate();
            }
            Cmd::PageNumberStart(start) => {
                self.checkpoint("pagenum");
                let idx = self.caret.path.first().copied().unwrap_or(0);
                self.doc.set_page_number_start(idx, start);
                self.invalidate();
            }
            Cmd::ApplyPageStyle(id) => {
                if let Some(ps) = rusty_document_writer::pagestyle::style(id) {
                    self.checkpoint("design");
                    let words = rusty_document_writer::pagenum::Words { page: tr("Page").to_string(), of: tr("of").to_string() };
                    self.doc.apply_page_style(ps, &words);
                    self.invalidate();
                }
            }
            Cmd::ToggleBrush => {
                self.brush = match self.brush {
                    Some(_) => None,
                    None => Some(brush_ui::BrushTool::new(self.locate(&self.caret).map(|(p, _)| p).unwrap_or(0))),
                };
            }
            Cmd::BrushStroke { page, erase, pts, size } => {
                if let Some(pb) = brush_ui::page_box(self, page) {
                    self.checkpoint("paint");
                    let stroke = rusty_document_writer::paint::Stroke { erase, r: size, pts };
                    if erase {
                        self.doc.erase_stroke(page, stroke, &pb);
                    } else {
                        let target = self.brush.as_ref().and_then(|b| b.layer.filter(|_| b.page == page));
                        let k = self.doc.paint_stroke(page, target, stroke, &pb);
                        // Keep painting into the layer just made only when a layer was chosen.
                        if let Some(b) = self.brush.as_mut()
                            && b.layer.is_some()
                        {
                            b.layer = Some(k);
                        }
                    }
                    if let Some(b) = self.brush.as_mut() {
                        b.page = page;
                    }
                    self.invalidate();
                }
            }
            Cmd::LayerEffect { page, layer, effect } => {
                if let Some(pb) = brush_ui::page_box(self, page) {
                    self.checkpoint("paint");
                    self.doc.set_layer_effect(page, layer, effect, &pb);
                    self.invalidate();
                }
            }
            Cmd::TemplatePageNumber(id) => {
                self.checkpoint("paint");
                if !self.doc.has_page_numbers() {
                    let words = rusty_document_writer::pagenum::Words { page: tr("Page").to_string(), of: tr("of").to_string() };
                    if let Some(st) = rusty_document_writer::pagenum::style("plain_center") {
                        self.doc.insert_page_number_with(st, rusty_document_writer::pagenum::Place::Bottom, &words);
                    }
                    self.invalidate();
                }
                self.ensure_layout();
                let page = self.locate(&self.caret).map(|(p, _)| p).unwrap_or(0);
                // Where the number is: the middle of the footer's (or header's) text on this page.
                let spot = self.layout.as_ref().and_then(|l| l.pages.get(page)).and_then(|pg| {
                    // A page number is a field: its digits have no caret stops, so use the line's extent.
                    let hf: Vec<&layout::LineInfo> = pg.lines.iter().filter(|li| matches!(li.story, layout::Story::HeaderFooter(_)) && li.right > li.left + 0.5).collect();
                    let footer: Vec<&&layout::LineInfo> = hf.iter().filter(|li| li.top > pg.height / 2.0).collect();
                    let li = footer.last().copied().or(hf.first())?;
                    // Centre on the digits actually drawn on that line (the line's own extent runs
                    // to the margin).
                    let (mut x0, mut x1) = (f32::MAX, f32::MIN);
                    for it in &pg.items {
                        if let layout::Item::Glyphs { y, glyphs, chars, size, .. } = it
                            && *y >= li.top - 0.5
                            && *y <= li.bottom + 0.5
                        {
                            for ((_, gx), ch) in glyphs.iter().zip(chars) {
                                if ch.is_alphanumeric() {
                                    x0 = x0.min(*gx);
                                    x1 = x1.max(*gx + size * 0.55);
                                }
                            }
                        }
                    }
                    let x = if x1 > x0 { (x0 + x1) / 2.0 } else { (li.left + li.right) / 2.0 };
                    Some((x, (li.top + li.bottom) / 2.0))
                });
                if let (Some(spot), Some(pb)) = (spot, brush_ui::page_box(self, page)) {
                    // A new template replaces the page's earlier page-number ornament.
                    let mut layers = self.doc.page_layers(page);
                    layers.retain(|l| !l.effect.as_deref().is_some_and(|e| e.starts_with("orn:")));
                    self.doc.set_page_layers(page, layers, &pb);
                    let stroke = rusty_document_writer::paint::Stroke { erase: false, r: 28.0, pts: vec![spot] };
                    let k = self.doc.paint_stroke(page, None, stroke, &pb);
                    self.doc.set_layer_effect(page, k, Some(id), &pb);
                    self.invalidate();
                }
            }
            Cmd::RemoveLayer { page, layer } => {
                if let Some(pb) = brush_ui::page_box(self, page) {
                    self.checkpoint("paint");
                    self.doc.remove_layer(page, layer, &pb);
                    if let Some(b) = self.brush.as_mut() {
                        b.layer = None;
                    }
                    self.invalidate();
                }
            }
            Cmd::RemovePageStyle => {
                self.checkpoint("design");
                self.doc.remove_page_style();
                self.invalidate();
            }
            Cmd::RemovePageNumbers => {
                self.checkpoint("pagenum");
                self.doc.remove_page_numbers();
                self.invalidate();
            }
            Cmd::InsertDateTime => {
                let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
                let (y, m, d) = civil_from_days(secs / 86400);
                self.type_text(&format!("{}/{}/{}", m, d, y));
            }
            Cmd::Margins(t, r, b, l) => self.section_edit(&move |s| edit::set_margins(s, t, r, b, l)),
            Cmd::Orientation(landscape) => {
                let sect = self.doc.sections();
                let idx = self.caret.path[0];
                let s = sect.iter().find(|(end, _)| *end >= idx).map(|x| x.1.clone()).unwrap_or_default();
                if s.landscape != landscape || (landscape != (s.page_w > s.page_h)) {
                    let (w, h) = if landscape { (s.page_w.max(s.page_h), s.page_w.min(s.page_h)) } else { (s.page_w.min(s.page_h), s.page_w.max(s.page_h)) };
                    self.section_edit(&move |sp| edit::set_page_size(sp, w, h, landscape));
                }
            }
            Cmd::PageSize(w, h) => {
                let landscape = self.doc.sections().last().map(|s| s.1.landscape).unwrap_or(false);
                let (w, h) = if landscape { (h, w) } else { (w, h) };
                self.section_edit(&move |sp| edit::set_page_size(sp, w, h, landscape));
            }
            Cmd::Columns(n) => self.section_edit(&move |sp| edit::set_columns(sp, n)),
            Cmd::PageColor(c) => {
                self.checkpoint("design");
                match c {
                    Some(h) => {
                        self.doc.shell.set_child(Element::new("w:background").with_attr("w:color", h.as_str()), &["w:background", "w:body"]);
                        // Word shows a page colour only with this setting.
                        let mut st = self.doc.aux_root(rusty_document_writer::opc::REL_SETTINGS);
                        st.set_child(Element::new("w:displayBackgroundShape"), rusty_document_writer::props::SETTINGS_ORDER);
                        self.doc.set_aux_root(rusty_document_writer::opc::REL_SETTINGS, &st);
                    }
                    None => self.doc.shell.remove_child("w:background"),
                }
                self.invalidate();
            }
            Cmd::Zoom(z) => self.zoom = z.clamp(0.1, 5.0),
            Cmd::ZoomOnePage | Cmd::ZoomPageWidth => {
                self.multi_page = false;
                if let Some(p) = self.layout.as_ref().and_then(|l| l.pages.first()) {
                    let k = 96.0 / 72.0;
                    self.zoom = if matches!(cmd, Cmd::ZoomPageWidth) {
                        ((self.view_width - 40.0) / (p.width * k)).clamp(0.1, 5.0)
                    } else {
                        (((self.view_width - 40.0) / (p.width * k)).min(700.0 / (p.height * k))).clamp(0.1, 5.0)
                    };
                }
            }
            Cmd::ToggleRuler => {
                self.show_ruler = !self.show_ruler;
                let on = self.show_ruler;
                self.change_settings(|s| s.show_ruler = on);
            }
            Cmd::ToggleNav => {
                self.show_nav = !self.show_nav;
                let on = self.show_nav;
                self.change_settings(|s| s.show_nav = on);
            }
            Cmd::ToggleRibbon => {
                self.ribbon_peek = false;
                self.change_settings(|s| s.ribbon_collapsed = !s.ribbon_collapsed);
            }
            Cmd::DarkPage => {
                self.dark_page = !self.dark_page;
                self.textures.clear();
            }
            Cmd::Theme(i) => self.design_edit(|d| d.apply_theme(i)),
            Cmd::ThemeColors(i) => self.design_edit(|d| d.apply_color_scheme(i)),
            Cmd::ThemeFonts(i) => self.design_edit(|d| d.apply_font_scheme(i)),
            Cmd::ThemeEffects(i) => self.design_edit(|d| d.apply_effects(i)),
            Cmd::ParagraphSpacing(p) => {
                let (b, a, l) = match p.and_then(|i| rusty_document_writer::design::SPACING_PRESETS.get(i)) {
                    Some(&(_, b, a, l)) => (b, a, l),
                    None => rusty_document_writer::design::DEFAULT_SPACING,
                };
                self.design_edit(|d| d.set_paragraph_spacing(b, a, l));
            }
            Cmd::SetAsDefault => self.design_dlg = Some(design_ui::Dlg::SetDefault),
            Cmd::Watermark(i) => {
                if let Some(wm) = i.and_then(|i| design_ui::preset_watermark(self, i)) {
                    let fonts = self.fonts.clone();
                    self.design_edit(|d| d.set_watermark(Some(&wm), &fonts));
                }
            }
            Cmd::CustomWatermark => self.open_watermark(),
            Cmd::ApplyWatermark(wm) => {
                let fonts = self.fonts.clone();
                self.design_edit(|d| d.set_watermark(wm.as_ref(), &fonts));
            }
            Cmd::PageBordersDialog => self.open_page_borders(),
            Cmd::ApplyPageBorder(b, apply) => {
                let block = self.caret.path.first().copied().unwrap_or(0);
                self.design_edit(|d| d.set_page_border(block, b.as_ref(), apply));
            }
            Cmd::LineNumbers(mode) => {
                let block = if self.caret.story == Story::Body { self.caret.path.first().copied().unwrap_or(0) } else { 0 };
                self.design_edit(|d| d.set_line_numbers(block, mode));
            }
            Cmd::SuppressLineNumbers(on) => {
                self.checkpoint("format");
                let (a, b) = self.sel();
                edit::format_paras(&mut self.doc, &a, &b, &|ppr| {
                    if on {
                        ppr.set_child(Element::new("w:suppressLineNumbers"), rusty_document_writer::props::PPR_ORDER);
                    } else {
                        ppr.remove_child("w:suppressLineNumbers");
                    }
                });
                self.invalidate();
            }
            Cmd::Hyphenation(on) => self.design_edit(|d| d.set_auto_hyphenation(on)),
            Cmd::CoverPage(id) => {
                self.design_edit(|d| match id {
                    Some(id) => d.insert_cover_page(id),
                    None => {
                        d.remove_cover_page();
                    }
                });
                self.caret = edit::start_of_doc(&self.doc);
                self.anchor = self.caret.clone();
                self.scroll_to_caret = true;
            }
            Cmd::DropCap(kind, lines, dist) => {
                if self.caret.story != Story::Body || self.caret.path.len() != 1 {
                    self.dialog = Dialog::Message(tr("Drop Cap").into(), tr("Drop caps can only be added to paragraphs in the main text.").into());
                } else {
                    let idx = self.caret.path[0];
                    let fonts = self.fonts.clone();
                    let mut text = idx;
                    self.design_edit(|d| text = d.set_drop_cap(idx, kind, lines, dist, &fonts));
                    self.caret = edit::clamp(&self.doc, &Pos::body(vec![text], 0));
                    self.anchor = self.caret.clone();
                }
            }
            Cmd::DropCapOptions => self.open_drop_cap(),
            Cmd::ApplyChapterTheme(id) => self.apply_chapter_theme(id),
            Cmd::InsertChapterDialog => self.open_insert_chapter(),
            Cmd::InsertChapter(id, opts) => self.insert_chapter(id, &opts),
            Cmd::ChapterContents => self.chapter_contents(),
            Cmd::TapePicture => self.tape_picture(),
            Cmd::WordCount => self.dialog = Dialog::WordCount,
            Cmd::HelpWindow => self.dialog = Dialog::Help,
            Cmd::ContactSupport => refs_ui::open_url(&help::support_url()),
            Cmd::StartTour => {
                self.dialog = Dialog::None;
                help::start_tour(self);
            }
            Cmd::About => {
                self.dialog = Dialog::Message(
                    tr("About RustyDocumentWriter").into(),
                    tr("RustyDocumentWriter — an open-source word processor built around faithful DOCX layout.\n\nWritten in Rust. Layout follows the format's real-world rules (GDI line metrics, tab, spacing, widow/orphan and table conventions) and documents round-trip without losing unknown content.").into(),
                )
            }
            Cmd::InsertPictureBytes(bytes, ext, name, w, h) => self.insert_picture(bytes, &ext, &name, w, h),
            Cmd::SetView(v) => self.set_view(v),
            Cmd::MultiPage => {
                self.multi_page = !self.multi_page;
                if self.multi_page {
                    // Two pages side by side.
                    if let Some(p) = self.layout.as_ref().and_then(|l| l.pages.first()) {
                        let k = 96.0 / 72.0;
                        self.zoom = (((self.view_width - 40.0 - PAGE_GAP_PX) / 2.0) / (p.width * k)).min((self.view_height - 40.0) / (p.height * k)).clamp(0.1, 5.0);
                    }
                    if self.view != views::ViewMode::Print {
                        self.set_view(views::ViewMode::Print);
                    }
                }
            }
            Cmd::ToggleGridlines => {
                self.gridlines = !self.gridlines;
                if self.gridlines {
                    self.read_grid_spacing();
                }
            }
            Cmd::NewWindow => {
                self.windows.push(self.next_window);
                self.next_window += 1;
            }
            Cmd::ArrangeAll => self.arrange_all(ctx),
            Cmd::Split => {
                self.split = if self.split.is_some() { None } else { Some(0.5) };
                self.active_pane = 0;
            }
            Cmd::FocusWindow(w) => {
                let id = if w == 0 { egui::ViewportId::ROOT } else { window_id(w as u32) };
                ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Focus);
            }
            Cmd::OutlineLevel(l) => self.outline_set_level(&move |_| l),
            Cmd::OutlinePromote(up) => self.outline_set_level(&move |cur| match (cur, up) {
                (Some(l), true) => Some(l.saturating_sub(1)),
                (None, true) => Some(8),
                (Some(l), false) if l < 8 => Some(l + 1),
                (Some(_), false) => None,
                (None, false) => None,
            }),
            Cmd::OutlineMove(up) => self.outline_move(up),
            Cmd::OutlineExpand(on) => self.outline_expand(on),
            Cmd::OutlineShowLevel(l) => {
                self.outline.level = l;
                self.layout_dirty = true;
            }
            Cmd::Print => self.print_now(),
            Cmd::Mail(m) => self.run_mail(m, ctx),
            Cmd::Unsupported(what) => {
                self.dialog = Dialog::Message(tr("Not available yet").into(), tf("“{}” isn't implemented in this version of RustyDocumentWriter yet. Any existing content of this kind in your documents is preserved when you save.", &[&tr(what)]))
            }
            // Handled by `run_refs_review`.
            _ => {}
        }
    }

    /// Change preferences and remember them (they take effect on the next frame).
    pub fn change_settings(&mut self, f: impl FnOnce(&mut settings::Settings)) {
        let before = self.settings.clone();
        f(&mut self.settings);
        if self.settings != before {
            self.settings.save();
        }
        if before.remember_recent && !self.settings.remember_recent {
            // Forget what's already listed, too.
            self.recent.clear();
            self.welcome = None;
            places::forget_all();
            self.save_recent();
        }
        if self.settings.language != before.language {
            // Labels built from document state ("Aptos (Body)") are refreshed in the new language.
            i18n::set(i18n::resolve(&self.settings.language));
            self.update_toolbar();
        }
    }

    /// Word count, cached per layout version (the status bar asks for it every frame).
    pub fn word_count(&self) -> usize {
        let (v, n) = self.word_cache.get();
        if v == self.layout_version && !self.layout_dirty {
            return n;
        }
        let n = self.doc.word_count();
        self.word_cache.set((self.layout_version, n));
        n
    }
}

/// Space between pages side by side (screen pixels), as in the page view.
const PAGE_GAP_PX: f32 = 16.0;

fn window_id(n: u32) -> egui::ViewportId {
    egui::ViewportId::from_hash_of(("doc-window", n))
}

impl App {
    /// View ▸ New Window: every other window shows the same document, editable.
    fn other_windows(&mut self, ctx: &egui::Context, title: &str, cmds: &mut Vec<Cmd>) {
        let mut closed = Vec::new();
        let total = self.windows.len() + 1;
        for (n, w) in self.windows.clone().into_iter().enumerate() {
            let name = format!("{}:{} - RustyDocumentWriter", title.trim_end_matches(" - RustyDocumentWriter"), n + 2);
            let builder = egui::ViewportBuilder::default().with_title(name).with_inner_size([900.0, 720.0]).with_min_inner_size([320.0, 240.0]);
            let pane = 10 + w as usize;
            ctx.show_viewport_immediate(window_id(w), builder, |ui, _class| {
                egui::Frame::new().fill(theme::pal().canvas).show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    canvas::window_area(self, ui, pane, cmds);
                });
                if ui.ctx().input(|i| i.viewport().close_requested()) {
                    closed.push(w);
                }
            });
        }
        self.windows.retain(|w| !closed.contains(w));
        if closed.iter().any(|w| self.active_pane == 10 + *w as usize) {
            self.active_pane = 0;
        }
        let _ = total;
    }

    /// View ▸ Arrange All: the windows one above the other, filling the screen.
    fn arrange_all(&mut self, ctx: &egui::Context) {
        let Some(size) = ctx.input(|i| i.viewport().monitor_size) else { return };
        let ids: Vec<egui::ViewportId> = std::iter::once(egui::ViewportId::ROOT).chain(self.windows.iter().map(|w| window_id(*w))).collect();
        let h = (size.y / ids.len() as f32).floor();
        for (i, id) in ids.iter().enumerate() {
            ctx.send_viewport_cmd_to(*id, egui::ViewportCommand::Maximized(false));
            ctx.send_viewport_cmd_to(*id, egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd_to(*id, egui::ViewportCommand::OuterPosition(egui::pos2(0.0, h * i as f32)));
            ctx.send_viewport_cmd_to(*id, egui::ViewportCommand::InnerSize(egui::vec2(size.x, (h - 40.0).max(200.0))));
        }
    }
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.frame_count += 1;
        // Window close with unsaved changes.
        if ctx.input(|i| i.viewport().close_requested()) && self.modified && !matches!(self.dialog, Dialog::ConfirmClose { .. }) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.dialog = Dialog::ConfirmClose { then: Box::new(Cmd::Unsupported("__quit")) };
        }
        // Dropped files.
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        if let Some(p) = dropped.into_iter().find(|p| files::is_openable(p)) {
            self.run(Cmd::OpenPath(p), &ctx);
        }
        let title = format!("{}{} - RustyDocumentWriter", self.doc_title(), if self.modified { "*" } else { "" });
        if self.frame_count % 30 == 1 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
        }

        self.ensure_layout();
        let mut cmds: Vec<Cmd> = Vec::new();
        // Theme (it may follow the system's appearance), accent and interface size.
        self.settings.apply(&ctx);
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::F1)) {
            cmds.push(Cmd::ToggleRibbon);
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F1)) {
            cmds.push(Cmd::HelpWindow);
        }
        // Esc ends the guided tour (before the document takes the key).
        if self.tour.is_some() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.tour = None;
        }
        // Ctrl+P: File ▸ Print.
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::P)) {
            self.backstage = true;
            self.print.open = true;
            self.print.printers = None;
        }

        egui::Frame::new().fill(theme::pal().canvas).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ribbon::window_chrome(self, ui, &title, &mut cmds);
            if self.backstage {
                backstage::show(self, ui, &mut cmds);
            } else if self.view == views::ViewMode::Read {
                views::read_bar(self, ui, &mut cmds);
                if self.settings.show_status_bar {
                    ribbon::status_bar(self, ui, &mut cmds);
                }
                canvas::document_area(self, ui, &mut cmds);
            } else {
                ribbon::tabs_row(self, ui, &mut cmds);
                if !self.settings.ribbon_collapsed || self.ribbon_peek {
                    ribbon::ribbon(self, ui, &mut cmds);
                }
                if self.settings.show_status_bar {
                    ribbon::status_bar(self, ui, &mut cmds);
                }
                canvas::document_area(self, ui, &mut cmds);
            }
        });
        brush_ui::panel(self, &ctx, &mut cmds);
        ribbon::resize_edges(&ctx);
        self.other_windows(&ctx, &title, &mut cmds);
        // Free page pictures no view used this frame.
        let keep = std::mem::take(&mut self.tex_keep);
        if !self.backstage || self.print.preview_used {
            self.textures.retain(|i, _| keep.contains(i));
        }
        self.print.preview_used = false;
        self.poll_job(&ctx);
        if !self.backstage {
            help::tour_overlay(self, &ctx);
        }
        self.dialogs(&ctx, &mut cmds);
        wordart_ui::dialog(self, &ctx, &mut cmds);
        design_ui::dialog(self, &ctx, &mut cmds);
        chapters_ui::dialog(self, &ctx, &mut cmds);
        refs_ui::dialog(self, &ctx, &mut cmds);
        objects_ui::dialog(self, &ctx, &mut cmds);
        review_ui::dialog(self, &ctx, &mut cmds);
        mailings_ui::dialog(self, &ctx, &mut cmds);
        inspect_ui::dialog(self, &ctx);
        if review_ui::reading(self) {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }

        for c in cmds {
            self.run(c, &ctx);
        }
        self.autosave_tick(&ctx);
        if self.layout_dirty {
            ctx.request_repaint();
        }
    }

    fn on_exit(&mut self) {
        self.remember_place();
        if self.modified {
            // Closed without asking (logging out, shutting down): keep the latest changes.
            let (pkg, ext, meta) = self.recovery_snapshot();
            self.recovery.write_blocking(pkg, &ext, meta);
        } else {
            self.recovery.close();
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        theme::pal().canvas.to_normalized_gamma_f32()
    }
}

/// The HTML another program put on the clipboard (browsers, Word, LibreOffice), if any.
fn system_html() -> Option<String> {
    let html = arboard::Clipboard::new().ok()?.get().html().ok()?;
    (!html.trim().is_empty()).then_some(html)
}

impl App {
    fn dialogs(&mut self, ctx: &egui::Context, cmds: &mut Vec<Cmd>) {
        let mut close = false;
        match &self.dialog {
            Dialog::None => {}
            Dialog::Message(title, body) => {
                let (title, body) = (title.clone(), body.clone());
                egui::Modal::new(egui::Id::NULL.with("msg")).show(ctx, |ui| {
                    ui.set_width(380.0);
                    ui.heading(title);
                    ui.add_space(6.0);
                    // Bodies can carry the library's (or the system's) English messages.
                    ui.label(i18n::tr_msg(&body));
                    ui.add_space(10.0);
                    if ui.button(format!("  {}  ", tr("OK"))).clicked() {
                        close = true;
                    }
                });
            }
            Dialog::WordCount => {
                let text = self.doc.plain_text();
                let words = self.word_count();
                let chars = text.chars().filter(|c| *c != '\n').count();
                let chars_ns = text.chars().filter(|c| !c.is_whitespace()).count();
                let paras = text.lines().filter(|l| !l.trim().is_empty()).count();
                let pages = self.layout.as_ref().map(|l| l.pages.len()).unwrap_or(1);
                egui::Modal::new(egui::Id::NULL.with("wc")).show(ctx, |ui| {
                    ui.set_width(300.0);
                    ui.heading(tr("Word Count"));
                    ui.add_space(6.0);
                    egui::Grid::new("wcg").num_columns(2).spacing([40.0, 6.0]).show(ui, |ui| {
                        for (k, v) in [("Pages", pages), ("Words", words), ("Characters (no spaces)", chars_ns), ("Characters (with spaces)", chars), ("Paragraphs", paras)] {
                            ui.label(tr(k));
                            ui.label(v.to_string());
                            ui.end_row();
                        }
                    });
                    ui.add_space(10.0);
                    if ui.button(format!("  {}  ", tr("Close"))).clicked() {
                        close = true;
                    }
                });
            }
            Dialog::ConfirmClose { then } => {
                let then = (**then).clone();
                let name = self.doc_title();
                egui::Modal::new(egui::Id::NULL.with("confirm")).show(ctx, |ui| {
                    ui.set_width(380.0);
                    ui.heading("RustyDocumentWriter");
                    ui.add_space(6.0);
                    ui.label(tf("Do you want to save changes to “{}”?", &[&name]));
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if ui.button(format!("  {}  ", tr("Save"))).clicked() && self.save(false) {
                            self.modified = false;
                            close = true;
                            cmds.push(then.clone());
                        }
                        if ui.button(format!("  {}  ", tr("Don't Save"))).clicked() {
                            self.modified = false;
                            close = true;
                            cmds.push(then.clone());
                        }
                        if ui.button(format!("  {}  ", tr("Cancel"))).clicked() {
                            close = true;
                        }
                    });
                });
                if close {
                    if let Some(Cmd::Unsupported("__quit")) = cmds.last() {
                        cmds.pop();
                        if !self.modified {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                }
            }
            Dialog::Find => {
                let mut open = true;
                egui::Window::new(tr("Find and Replace")).open(&mut open).collapsible(false).resizable(false).default_pos([500.0, 220.0]).show(ctx, |ui| {
                    egui::Grid::new("fr").num_columns(2).show(ui, |ui| {
                        ui.label(tr("Find what:"));
                        let r = ui.add(egui::TextEdit::singleline(&mut self.find_text).desired_width(240.0));
                        if std::mem::take(&mut self.find_focus) {
                            r.request_focus();
                        }
                        if r.changed() {
                            self.find_status.clear();
                        }
                        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            self.find_step(false);
                        }
                        ui.end_row();
                        ui.label(tr("Replace with:"));
                        ui.add(egui::TextEdit::singleline(&mut self.replace_text).desired_width(240.0));
                        ui.end_row();
                    });
                    ui.add_space(4.0);
                    let more = if self.find_more { tr("<< Less") } else { tr("More >>") };
                    if ui.small_button(more).clicked() {
                        self.find_more = !self.find_more;
                    }
                    if self.find_more {
                        ui.checkbox(&mut self.find_opts.match_case, tr("Match case"));
                        ui.checkbox(&mut self.find_opts.whole_words, tr("Find whole words only"));
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button(tr("Find Previous")).clicked() {
                            self.find_step(true);
                        }
                        if ui.button(tr("Find Next")).clicked() {
                            self.find_step(false);
                        }
                        if ui.button(tr("Find All")).on_hover_text(tr("Count the matches and go to the first one")).clicked() {
                            let all = rusty_document_writer::find::find_all(&self.doc, &self.find_text, self.find_opts);
                            self.find_status = tf("Found {} match(es).", &[&all.len()]);
                            if let Some((a, b)) = all.first() {
                                self.anchor = a.clone();
                                self.caret = b.clone();
                                self.scroll_to_caret = true;
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.button(tr("Replace")).clicked() {
                            self.replace_one();
                        }
                        if ui.button(tr("Replace All")).clicked() {
                            let n = self.replace_all();
                            self.find_status = tf("RustyDocumentWriter made {} replacement(s).", &[&n]);
                        }
                    });
                    if !self.find_status.is_empty() {
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new(&self.find_status).color(theme::pal().text_dim));
                    }
                });
                if !open {
                    close = true;
                }
            }
            Dialog::Help => {
                if !help::help_window(self, ctx, cmds) {
                    close = true;
                }
            }
            Dialog::GoTo { what, page } => {
                let (mut what, mut page) = (*what, page.clone());
                let mut open = true;
                let mut target: Option<Pos> = None;
                egui::Window::new(tr("Go To")).open(&mut open).collapsible(false).resizable(false).default_pos([500.0, 220.0]).show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        for (k, label) in [(0u8, "Page"), (1, "Heading"), (2, "Bookmark")] {
                            if ui.selectable_label(what == k, tr(label)).clicked() {
                                what = k;
                            }
                        }
                    });
                    ui.separator();
                    match what {
                        0 => {
                            let pages = self.layout.as_ref().map(|l| l.pages.len()).unwrap_or(0);
                            ui.label(tf("Enter page number (1 to {}):", &[&pages]));
                            let r = ui.add(egui::TextEdit::singleline(&mut page).desired_width(120.0));
                            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if (ui.button(tr("Go To")).clicked() || enter)
                                && let Ok(n) = page.trim().parse::<usize>()
                                && let Some(l) = self.layout.as_ref()
                                && n >= 1
                                && n <= l.pages.len()
                                && let Some(line) = l.pages[n - 1].lines.iter().find(|li| li.story == Story::Body)
                            {
                                target = Some(Pos::body(line.path.clone(), line.start));
                            }
                        }
                        1 => {
                            let heads = self.layout.as_ref().map(|l| l.outline.clone()).unwrap_or_default();
                            if heads.is_empty() {
                                ui.label(tr("This document has no headings."));
                            }
                            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                                for (text, level, pi, _, path) in heads {
                                    let indent = "    ".repeat(level.saturating_sub(1) as usize);
                                    if ui.selectable_label(false, format!("{indent}{text}   ({} {})", tr("page"), pi + 1)).clicked() {
                                        target = Some(Pos::body(path, 0));
                                    }
                                }
                            });
                        }
                        _ => {
                            let marks = rusty_document_writer::references::bookmarks(&self.doc, false);
                            if marks.is_empty() {
                                ui.label(tr("This document has no bookmarks."));
                            }
                            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                                for (name, pos) in marks {
                                    if ui.selectable_label(false, name).clicked() {
                                        target = Some(pos);
                                    }
                                }
                            });
                        }
                    }
                });
                if let Some(p) = target {
                    cmds.push(Cmd::GoTo(p));
                    close = true;
                }
                if !open {
                    close = true;
                }
                if !close {
                    self.dialog = Dialog::GoTo { what, page };
                }
            }
            Dialog::Recovered(_) => recovery::dialog(self, ctx),
        }
        if close {
            self.dialog = Dialog::None;
        }
    }

    /// Find Next (or Previous) from the selection, wrapping around the document.
    fn find_step(&mut self, back: bool) -> bool {
        let (a, b) = self.sel();
        let from = if back { a } else { b };
        match rusty_document_writer::find::find_next(&self.doc, &self.find_text, &from, back, self.find_opts) {
            Some((s, e)) => {
                self.anchor = s;
                self.caret = e;
                self.scroll_to_caret = true;
                self.find_status.clear();
                true
            }
            None => {
                if !self.find_text.is_empty() {
                    self.find_status = tr("RustyDocumentWriter didn't find what you're looking for.").into();
                }
                false
            }
        }
    }

    fn find_next(&mut self) -> bool {
        self.find_step(false)
    }

    fn replace_one(&mut self) {
        let (a, b) = self.sel();
        let sel: Vec<char> = edit::selected_text(&self.doc, &a, &b).chars().collect();
        let needle: Vec<char> = self.find_text.chars().collect();
        if !sel.is_empty() && sel.len() == needle.len() && rusty_document_writer::find::find_forward(&sel, &needle, 0, rusty_document_writer::find::FindOpts { whole_words: false, ..self.find_opts }) == Some(0) {
            let r = self.replace_text.clone();
            self.type_text(&r);
        }
        self.find_next();
    }

    fn replace_all(&mut self) -> usize {
        if self.find_text.is_empty() {
            return 0;
        }
        self.checkpoint("replace");
        let count = rusty_document_writer::find::replace_all(&mut self.doc, &self.find_text.clone(), &self.replace_text.clone(), self.find_opts);
        self.caret = edit::clamp(&self.doc, &self.caret);
        self.anchor = self.caret.clone();
        self.invalidate();
        count
    }
}

#[allow(dead_code)]
fn _assert_paragraph(_: &Paragraph) {}
