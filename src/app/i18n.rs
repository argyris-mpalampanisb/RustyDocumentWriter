//! Interface language. The English text is the key: `tr("Paste")` returns the
//! Greek string when Greek is active and the English one otherwise (also for
//! anything not translated yet), so English needs no table at all.
//!
//! A few English words mean different things in different places ("Home" is
//! both a ribbon tab and a File page); those keys carry a context before a
//! `\u{4}` separator, e.g. `"file\u{4}Home"`, which is dropped for display.
//!
//! Terms follow the Greek version of Microsoft Word where it has one.

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    En,
    El,
}

/// Languages offered in Options: (language, settings code, name in that language).
pub const LANGS: &[(Lang, &str, &str)] = &[(Lang::En, "en", "English"), (Lang::El, "el", "Ελληνικά")];

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

pub fn current() -> Lang {
    if CURRENT.load(Ordering::Relaxed) == Lang::El as u8 { Lang::El } else { Lang::En }
}

pub fn from_code(code: &str) -> Option<Lang> {
    LANGS.iter().find(|(_, c, _)| *c == code).map(|(l, _, _)| *l)
}

/// The language the system asks for, if we have it (else English).
pub fn system() -> Lang {
    static SYSTEM: OnceLock<Lang> = OnceLock::new();
    *SYSTEM.get_or_init(detect_system)
}

fn detect_system() -> Lang {
    // LC_ALL / LC_MESSAGES win over the desktop locale on Unix, as in gettext.
    let env = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|v| std::env::var(v).ok()).find(|v| !v.is_empty() && v != "C" && v != "POSIX");
    let loc = env.or_else(sys_locale::get_locale).unwrap_or_default().to_ascii_lowercase();
    if loc.starts_with("el") { Lang::El } else { Lang::En }
}

/// Resolve the `language` setting ("system", "en", "el").
pub fn resolve(setting: &str) -> Lang {
    from_code(setting).unwrap_or_else(system)
}

fn strip_context(s: &str) -> &str {
    s.rsplit_once('\u{4}').map_or(s, |(_, text)| text)
}

fn greek() -> &'static HashMap<&'static str, &'static str> {
    static MAP: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    MAP.get_or_init(|| EL.iter().copied().collect())
}

/// Translate an interface string.
pub fn tr(s: &str) -> &str {
    match current() {
        Lang::El => greek().get(s).copied().unwrap_or_else(|| strip_context(s)),
        Lang::En => strip_context(s),
    }
}

/// Translate a template and fill it: `{}` takes the next argument, `{0}`, `{1}`… a
/// given one (so a translation can reorder them).
pub fn tf(template: &str, args: &[&dyn Display]) -> String {
    fill(tr(template), args)
}

fn fill(template: &str, args: &[&dyn Display]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut next = 0;
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) if after[..close].chars().all(|c| c.is_ascii_digit()) => {
                let idx = if close == 0 {
                    next += 1;
                    next - 1
                } else {
                    after[..close].parse().unwrap_or(usize::MAX)
                };
                if let Some(a) = args.get(idx) {
                    out.push_str(&a.to_string());
                }
                rest = &after[close + 1..];
            }
            _ => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Templates of messages the library hands to the interface in English (errors, warnings), as
/// `tf` templates: `{}` stands for a value (a file name, an error from the system…).
const MESSAGE_TEMPLATES: &[&str] = &[
    "Cannot read {}: {}",
    "Cannot open {}: {}",
    "Cannot write {}: {}",
    "Cannot create {}: {}",
    "PDF export failed: {}",
    "Not a valid DOCX (zip) file: {}",
    "Not a readable Excel workbook: {}",
    "Cannot start LibreOffice ({}): {}",
    "LibreOffice could not convert {} ({}; exit status {}).",
    "“{}” isn't a page number",
    "There's no page {} (the document has {})",
    "The recipient list has no field “{}”.",
    "The print command failed ({})",
    "Missing or invalid main document part '{}'",
    "{} is a {}, not a Word document.",
    "{} (os error {})",
];

/// The values of `msg` if it was made from `template` (`{}` matches anything, shortest first).
fn match_template<'a>(template: &str, msg: &'a str) -> Option<Vec<&'a str>> {
    let parts: Vec<&str> = template.split("{}").collect();
    let mut rest = msg.strip_prefix(parts[0])?;
    let mut vals = Vec::new();
    for (k, lit) in parts.iter().enumerate().skip(1) {
        if k == parts.len() - 1 {
            vals.push(rest.strip_suffix(lit)?);
            rest = "";
        } else {
            let at = rest.find(lit)?;
            vals.push(&rest[..at]);
            rest = &rest[at + lit.len()..];
        }
    }
    rest.is_empty().then_some(vals)
}

/// Translate a message that came from the library (or the system) in English: a known message,
/// or one made from a known template, whose values are translated in turn (an OS error inside a
/// "Cannot read" message). Anything else is returned as it is.
pub fn tr_msg(msg: &str) -> String {
    if current() == Lang::En {
        return msg.to_string();
    }
    if msg.contains('\n') {
        return msg.lines().map(tr_msg).collect::<Vec<_>>().join("\n");
    }
    if let Some(g) = greek().get(msg) {
        return g.to_string();
    }
    for t in MESSAGE_TEMPLATES {
        if let Some(vals) = match_template(t, msg) {
            let vals: Vec<String> = vals.iter().map(|v| tr_msg(v)).collect();
            let args: Vec<&dyn Display> = vals.iter().map(|v| v as &dyn Display).collect();
            return fill(tr(t), &args);
        }
    }
    msg.to_string()
}

/// English → Greek.
pub const EL: &[(&str, &str)] = &[
    // Ribbon tabs and title bar
    ("File", "Αρχείο"),
    ("Home", "Κεντρική"),
    ("Insert", "Εισαγωγή"),
    ("Design", "Σχεδίαση"),
    ("Layout", "Διάταξη"),
    ("References", "Αναφορές"),
    ("Mailings", "Στοιχεία αλληλογραφίας"),
    ("Review", "Αναθεώρηση"),
    ("View", "Προβολή"),
    ("Help", "Βοήθεια"),
    ("Share", "Κοινή χρήση"),
    ("More tabs", "Περισσότερες καρτέλες"),
    ("Save a copy to share", "Αποθήκευση αντιγράφου για κοινή χρήση"),
    ("Keep the ribbon open (Ctrl+F1)", "Μόνιμη εμφάνιση της κορδέλας (Ctrl+F1)"),
    ("Collapse the ribbon (Ctrl+F1)", "Σύμπτυξη της κορδέλας (Ctrl+F1)"),
    ("AutoSave", "Αυτόματη αποθήκευση"),
    ("Save (Ctrl+S)", "Αποθήκευση (Ctrl+S)"),
    ("Undo (Ctrl+Z)", "Αναίρεση (Ctrl+Z)"),
    ("Redo (Ctrl+Y)", "Ακύρωση αναίρεσης (Ctrl+Y)"),
    ("Search", "Αναζήτηση"),
    // Colour pickers
    ("Theme Colors", "Χρώματα θέματος"),
    ("Standard Colors", "Βασικά χρώματα"),
    ("Automatic", "Αυτόματο"),
    ("Automatic Color", "Αυτόματο χρώμα"),
    ("No Color", "Χωρίς χρώμα"),
    ("Underline Color", "Χρώμα υπογράμμισης"),
    ("No Underline", "Χωρίς υπογράμμιση"),
    ("Silver", "Ασημί"),
    // Underline styles
    ("Single", "Μονή"),
    ("Words only", "Μόνο λέξεις"),
    ("Double", "Διπλή"),
    ("Thick", "Έντονη"),
    ("Dotted", "Διάστικτη"),
    ("Dashed", "Διακεκομμένη"),
    ("Dot-dash", "Τελεία-παύλα"),
    ("Dot-dot-dash", "Τελεία-τελεία-παύλα"),
    ("Wave", "Κυματιστή"),
    ("Heavy wave", "Έντονη κυματιστή"),
    ("Double wave", "Διπλή κυματιστή"),
    // Text effects menu
    ("Text Themes", "Θέματα κειμένου"),
    ("Effects", "Εφέ"),
    ("Outline", "Περίγραμμα"),
    ("Shadow", "Σκιά"),
    ("Emboss", "Ανάγλυφο"),
    ("Engrave", "Χαρακτικό"),
    ("Small Caps    Ctrl+Shift+K", "Μικρά κεφαλαία    Ctrl+Shift+K"),
    ("All Caps    Ctrl+Shift+A", "Όλα κεφαλαία    Ctrl+Shift+A"),
    ("Double Strikethrough", "Διπλή διακριτή διαγραφή"),
    ("Remove Text Effects", "Κατάργηση εφέ κειμένου"),
    // Text theme names
    ("Headline", "Πρωτοσέλιδο"),
    ("Hollow", "Κούφιο"),
    ("Neon", "Νέον"),
    ("Embossed", "Ανάγλυφο"),
    ("Engraved", "Χαραγμένο"),
    ("Marquee", "Μαρκίζα"),
    ("Signature", "Υπογραφή"),
    ("Whisper", "Ψίθυρος"),
    ("Struck Out", "Διαγραμμένο"),
    ("Highlighter", "Μαρκαδόρος"),
    ("Typewriter", "Γραφομηχανή"),
    ("Stamp", "Σφραγίδα"),
    // 3D shapes
    ("3D Shapes", "Τρισδιάστατα σχήματα"),
    ("Shapes are inserted as pictures, so they look the same in any word processor.", "Τα σχήματα εισάγονται ως εικόνες, ώστε να εμφανίζονται ίδια σε κάθε επεξεργαστή κειμένου."),
    ("Cube", "Κύβος"),
    ("Sphere", "Σφαίρα"),
    ("Cylinder", "Κύλινδρος"),
    ("Cone", "Κώνος"),
    ("Pyramid", "Πυραμίδα"),
    ("Torus", "Τόρος"),
    ("Capsule", "Κάψουλα"),
    ("Hexagon", "Εξάγωνο"),
    ("Gem", "Πολύτιμος λίθος"),
    ("Ring", "Δαχτυλίδι"),
    ("Star", "Αστέρι"),
    ("Heart", "Καρδιά"),
    ("Arrow", "Βέλος"),
    ("Lightning", "Κεραυνός"),
    ("Plus", "Συν"),
    ("Check Mark", "Σημάδι ελέγχου"),
    ("Speech Bubble", "Συννεφάκι ομιλίας"),
    ("Crown", "Στέμμα"),
    // Home: Clipboard, Font
    ("Clipboard", "Πρόχειρο"),
    ("Paste", "Επικόλληση"),
    ("Paste Options:", "Επιλογές επικόλλησης:"),
    ("Keep Source Formatting", "Διατήρηση μορφοποίησης προέλευσης"),
    ("Merge Formatting", "Συγχώνευση μορφοποίησης"),
    ("Keep Text Only", "Διατήρηση μόνο κειμένου"),
    ("Paste with the formatting it was copied with (Ctrl+V)", "Επικόλληση με τη μορφοποίηση που είχε κατά την αντιγραφή (Ctrl+V)"),
    ("Take the formatting where it lands; keep bold, italic and underline", "Παίρνει τη μορφοποίηση του σημείου επικόλλησης· κρατά έντονα, πλάγια και υπογράμμιση"),
    ("Paste plain text (Ctrl+Shift+V)", "Επικόλληση απλού κειμένου (Ctrl+Shift+V)"),
    ("Cut (Ctrl+X)", "Αποκοπή (Ctrl+X)"),
    ("Copy (Ctrl+C)", "Αντιγραφή (Ctrl+C)"),
    ("Format Painter", "Πινέλο μορφοποίησης"),
    ("Font", "Γραμματοσειρά"),
    ("{} (Headings)", "{} (Επικεφαλίδες)"),
    ("{} (Body)", "{} (Σώμα)"),
    ("Increase Font Size (Ctrl+])", "Αύξηση μεγέθους γραμματοσειράς (Ctrl+])"),
    ("Decrease Font Size (Ctrl+[)", "Μείωση μεγέθους γραμματοσειράς (Ctrl+[)"),
    ("Change Case", "Αλλαγή πεζών-κεφαλαίων"),
    ("UPPERCASE", "ΚΕΦΑΛΑΙΑ"),
    ("lowercase", "πεζά"),
    ("Capitalize Each Word", "Κεφαλαίο το πρώτο γράμμα κάθε λέξης"),
    ("Clear All Formatting", "Απαλοιφή όλης της μορφοποίησης"),
    ("Bold (Ctrl+B)", "Έντονα (Ctrl+B)"),
    ("Italic (Ctrl+I)", "Πλάγια (Ctrl+I)"),
    ("Underline (Ctrl+U)", "Υπογράμμιση (Ctrl+U)"),
    ("Strikethrough", "Διακριτή διαγραφή"),
    ("Subscript (Ctrl+=)", "Δείκτης (Ctrl+=)"),
    ("Superscript (Ctrl+Shift++)", "Εκθέτης (Ctrl+Shift++)"),
    ("Text Effects and Themes", "Εφέ και θέματα κειμένου"),
    ("Text Highlight Color", "Χρώμα επισήμανσης κειμένου"),
    ("Font Color", "Χρώμα γραμματοσειράς"),
    // Home: Paragraph
    ("Paragraph", "Παράγραφος"),
    ("Bullets", "Κουκκίδες"),
    ("Numbering", "Αρίθμηση"),
    ("Multilevel List", "Λίστα πολλών επιπέδων"),
    ("Decrease Indent", "Μείωση εσοχής"),
    ("Increase Indent", "Αύξηση εσοχής"),
    ("Sort", "Ταξινόμηση"),
    ("Show/Hide ¶ (Ctrl+*)", "Εμφάνιση/Απόκρυψη ¶ (Ctrl+*)"),
    ("Align Left (Ctrl+L)", "Στοίχιση αριστερά (Ctrl+L)"),
    ("Center (Ctrl+E)", "Στοίχιση στο κέντρο (Ctrl+E)"),
    ("Align Right (Ctrl+R)", "Στοίχιση δεξιά (Ctrl+R)"),
    ("Justify (Ctrl+J)", "Πλήρης στοίχιση (Ctrl+J)"),
    ("Line and Paragraph Spacing", "Διάστιχο και απόσταση παραγράφων"),
    ("Remove Space After Paragraph", "Κατάργηση διαστήματος μετά από παράγραφο"),
    ("Add Space Before Paragraph", "Προσθήκη διαστήματος πριν από παράγραφο"),
    ("Shading", "Σκίαση"),
    ("Borders", "Περιγράμματα"),
    ("Outside Borders", "Εξωτερικά περιγράμματα"),
    ("No Border", "Χωρίς περίγραμμα"),
    // Home: Styles, Editing, Voice
    ("Styles", "Στυλ"),
    ("Normal", "Κανονικό"),
    ("No Spacing", "Χωρίς διάστιχο"),
    ("Heading 1", "Επικεφαλίδα 1"),
    ("Heading 2", "Επικεφαλίδα 2"),
    ("Title", "Τίτλος"),
    ("Subtitle", "Υπότιτλος"),
    ("Quote", "Απόσπασμα"),
    ("Editing", "Επεξεργασία"),
    ("Find", "Εύρεση"),
    ("Replace", "Αντικατάσταση"),
    ("Select", "Επιλογή"),
    ("Voice", "Φωνή"),
    ("Dictate", "Υπαγόρευση"),
    // Insert
    ("Pages", "Σελίδες"),
    ("Cover\nPage", "Σελίδα\nεξωφύλλου"),
    ("Blank\nPage", "Κενή\nσελίδα"),
    ("Page\nBreak", "Αλλαγή\nσελίδας"),
    ("Tables", "Πίνακες"),
    ("Table", "Πίνακας"),
    ("{}x{} Table", "Πίνακας {}x{}"),
    ("Insert Table", "Εισαγωγή πίνακα"),
    ("Insert Table… (3 x 3)", "Εισαγωγή πίνακα… (3 x 3)"),
    ("Illustrations", "Απεικονίσεις"),
    ("Pictures", "Εικόνες"),
    ("Shapes", "Σχήματα"),
    ("Icons", "Εικονίδια"),
    ("Chart", "Γράφημα"),
    ("Screenshot", "Στιγμιότυπο\nοθόνης"),
    ("Links", "Σύνδεσμοι"),
    ("Link", "Σύνδεση"),
    ("Bookmark", "Σελιδοδείκτης"),
    ("Cross-reference", "Παραπομπή"),
    ("This feature", "Αυτή η δυνατότητα"),
    ("Comments", "Σχόλια"),
    ("Comment", "Σχόλιο"),
    ("Header & Footer", "Κεφαλίδα & υποσέλιδο"),
    ("Header", "Κεφαλίδα"),
    ("Footer", "Υποσέλιδο"),
    ("Header & Footer gallery (double-click a header to edit it)", "Συλλογή κεφαλίδων και υποσέλιδων (κάντε διπλό κλικ σε μια κεφαλίδα για να την επεξεργαστείτε)"),
    ("Page\nNumber", "Αριθμός\nσελίδας"),
    ("Text", "Κείμενο"),
    ("Text\nBox", "Πλαίσιο\nκειμένου"),
    ("Quick Parts", "Γρήγορα τμήματα"),
    ("Drop Cap", "Αρχιγράμματο"),
    ("Signature Line", "Γραμμή υπογραφής"),
    ("Date & Time", "Ημερομηνία & ώρα"),
    ("Object", "Αντικείμενο"),
    ("Symbols", "Σύμβολα"),
    ("Equation", "Εξίσωση"),
    ("Symbol", "Σύμβολο"),
    // Insert ▸ Page Number
    ("Bottom of Page", "Κάτω μέρος σελίδας"),
    ("Top of Page", "Επάνω μέρος σελίδας"),
    ("Brackets", "Αγκύλες"),
    ("Thin Line", "Λεπτή γραμμή"),
    ("Thick Line", "Παχιά γραμμή"),
    ("Plain Number Left", "Απλός αριθμός αριστερά"),
    ("Plain Number Center", "Απλός αριθμός στο κέντρο"),
    ("Plain Number Right", "Απλός αριθμός δεξιά"),
    ("Dashes", "Παύλες"),
    ("Dots", "Τελείες"),
    ("Pipes", "Κάθετες γραμμές"),
    ("Page X", "Σελίδα Χ"),
    ("Side Bar", "Πλαϊνή μπάρα"),
    ("Running Title", "Τρέχων τίτλος"),
    ("Page X of Y", "Σελίδα Χ από Υ"),
    ("Bold Numbers", "Έντονοι αριθμοί"),
    ("Slash", "Κάθετος"),
    ("Rounded Tab", "Στρογγυλεμένη καρτέλα"),
    ("Accent Block", "Μπλοκ έμφασης"),
    ("Large Number", "Μεγάλος αριθμός"),
    ("Book (Outside Corners)", "Βιβλίο (εξωτερικές γωνίες)"),
    ("Flourish: Explorer's Journal", "Στολίδι: Ημερολόγιο εξερευνητή"),
    ("Flourish: Clockwork", "Στολίδι: Ρολογάδικο"),
    ("Flourish: Seafarer", "Στολίδι: Θαλασσοπόρος"),
    ("Flourish: Keys & Doors", "Στολίδι: Κλειδιά και πόρτες"),
    ("Simple", "Απλοί"),
    ("Decorative", "Διακοσμητικοί"),
    ("of", "από"),
    ("Page numbering", "Αρίθμηση σελίδων"),
    ("Continue from previous section", "Συνέχεια από την προηγούμενη ενότητα"),
    ("Start at:", "Έναρξη από:"),
    ("Page\nStyle", "Στυλ\nσελίδας"),
    ("Page Styles", "Στυλ σελίδας"),
    ("Remove Page Style", "Κατάργηση στυλ σελίδας"),
    ("Night Owl", "Night Owl"),
    ("Night Owl (Print)", "Night Owl (για εκτύπωση)"),
    ("Parchment", "Περγαμηνή"),
    ("Notebook", "Τετράδιο"),
    ("Graph Paper", "Μιλιμετρέ χαρτί"),
    ("Blueprint", "Σχέδιο μηχανικού"),
    ("Manuscript", "Χειρόγραφο"),
    ("Modern Band", "Μοντέρνα ταινία"),
    ("Elegant Frame", "Κομψό πλαίσιο"),
    ("Watercolor", "Ακουαρέλα"),
    ("Kraft Paper", "Χαρτί κραφτ"),
    ("Chalkboard", "Μαυροπίνακας"),
    ("Dot Grid", "Πλέγμα κουκκίδων"),
    ("Art Deco", "Αρ ντεκό"),
    ("Botanical", "Βοτανικό"),
    ("Retro Terminal", "Ρετρό τερματικό"),
    ("Sakura", "Σακούρα"),
    ("Starry Night", "Έναστρη νύχτα"),
    ("Winter", "Χειμώνας"),
    ("Styling Brush", "Πινέλο στυλ"),
    ("Styling\nBrush", "Πινέλο\nστυλ"),
    ("Paint areas of a page, then give each one an effect", "Βάψτε περιοχές μιας σελίδας και δώστε σε καθεμία ένα εφέ"),
    ("Left-drag marks an area, right-drag erases. Give each layer an effect below.", "Σύρετε με το αριστερό κουμπί για να σημειώσετε μια περιοχή, με το δεξί για σβήσιμο. Δώστε σε κάθε επίπεδο ένα εφέ παρακάτω."),
    ("Brush size", "Μέγεθος πινέλου"),
    ("Paint into", "Βάψιμο σε"),
    ("A new layer", "Νέο επίπεδο"),
    ("Layer", "Επίπεδο"),
    ("Nothing painted on this page yet.", "Δεν έχει βαφτεί τίποτα σε αυτή τη σελίδα ακόμη."),
    ("No effect", "Χωρίς εφέ"),
    ("Delete layer", "Διαγραφή επιπέδου"),
    ("Back to the pointer", "Επιστροφή στον δείκτη"),
    ("Serpents", "Φίδια"),
    ("Page looks", "Όψεις σελίδας"),
    ("Rattlesnake", "Κροταλίας"),
    ("Reticulated Python", "Δικτυωτός πύθωνας"),
    ("Green Tree Python", "Πράσινος δενδρόβιος πύθωνας"),
    ("Coral Snake", "Κοραλλόφιδο"),
    ("Basilisk", "Βασιλίσκος"),
    ("Ouroboros", "Ουροβόρος"),
    ("Icicles", "Παγάκια"),
    ("Clockwork Frame", "Πλαίσιο με γρανάζια"),
    ("Vine Frame", "Πλαίσιο με κληματαριά"),
    ("Abstract Frame", "Αφηρημένο πλαίσιο"),
    ("Gear", "Γρανάζι"),
    ("Clock Face", "Καντράν ρολογιού"),
    ("Compass Rose", "Ανεμολόγιο"),
    ("Key", "Κλειδί"),
    ("Owl", "Κουκουβάγια"),
    ("Cat and Moon", "Γάτα και φεγγάρι"),
    ("Swirl", "Έλικας"),
    ("Ribbon Banner", "Κορδέλα"),
    ("Ouroboros Ring", "Δαχτυλίδι Ουροβόρου"),
    ("Basilisk Ring", "Δαχτυλίδι Βασιλίσκου"),
    ("Frames", "Πλαίσια"),
    ("Page number ornaments", "Στολίδια αριθμού σελίδας"),
    ("Template page number (this page)", "Αριθμός σελίδας με πρότυπο (αυτή η σελίδα)"),
    ("Number format", "Μορφή αριθμού"),
    ("Remove Page Numbers", "Κατάργηση αριθμών σελίδας"),
    // WordArt
    ("Edit WordArt", "Επεξεργασία WordArt"),
    ("Insert WordArt", "Εισαγωγή WordArt"),
    ("Size", "Μέγεθος"),
    ("Style", "Στυλ"),
    ("Preview", "Προεπισκόπηση"),
    ("Your text here", "Το κείμενό σας εδώ"),
    ("Ocean Blue", "Μπλε του ωκεανού"),
    ("Gold 3D", "Χρυσό 3D"),
    ("Chrome", "Χρώμιο"),
    ("Fire", "Φωτιά"),
    ("Reflection", "Αντανάκλαση"),
    ("Retro 3D", "Ρετρό 3D"),
    ("Candy", "Καραμέλα"),
    ("Emerald 3D", "Σμαραγδί 3D"),
    ("Ice", "Πάγος"),
    ("Rainbow", "Ουράνιο τόξο"),
    // Design
    ("Document Formatting", "Μορφοποίηση εγγράφου"),
    ("Themes", "Θέματα"),
    ("Colors", "Χρώματα"),
    ("Fonts", "Γραμματοσειρές"),
    ("Paragraph Spacing", "Απόσταση παραγράφων"),
    ("Set as Default", "Ορισμός ως προεπιλογής"),
    ("Page Background", "Φόντο σελίδας"),
    ("Watermark", "Υδατογράφημα"),
    ("Page\nColor", "Χρώμα\nσελίδας"),
    ("Page\nBorders", "Περιγράμματα\nσελίδας"),
    // Layout
    ("Page Setup", "Διαμόρφωση σελίδας"),
    ("Margins", "Περιθώρια"),
    ("Normal  (1\" all)", "Κανονικά  (1\" παντού)"),
    ("Narrow  (0.5\" all)", "Στενά  (0,5\" παντού)"),
    ("Moderate  (1\" / 0.75\")", "Μέτρια  (1\" / 0,75\")"),
    ("Wide  (1\" / 2\")", "Φαρδιά  (1\" / 2\")"),
    ("Orientation", "Προσανατολισμός"),
    ("Portrait", "Κατακόρυφος"),
    ("Landscape", "Οριζόντιος"),
    ("Columns", "Στήλες"),
    ("One", "Μία"),
    ("Two", "Δύο"),
    ("Three", "Τρεις"),
    ("Breaks", "Αλλαγές"),
    ("Page", "Σελίδα"),
    ("Column", "Στήλη"),
    ("Section Break: Next Page", "Αλλαγή ενότητας: Επόμενη σελίδα"),
    ("Section Break: Continuous", "Αλλαγή ενότητας: Συνεχής"),
    ("Line Numbers", "Αριθμοί γραμμών"),
    ("Hyphenation", "Συλλαβισμός"),
    ("Indent", "Εσοχή"),
    ("Left:", "Αριστερά:"),
    ("Right:", "Δεξιά:"),
    ("Spacing", "Απόσταση"),
    ("Before:", "Πριν:"),
    ("After:", "Μετά:"),
    ("Arrange", "Τακτοποίηση"),
    ("Position", "Θέση"),
    ("Wrap\nText", "Αναδίπλωση\nκειμένου"),
    ("Bring\nForward", "Μεταφορά προς\nτα εμπρός"),
    ("Send\nBackward", "Μεταφορά προς\nτα πίσω"),
    ("Selection\nPane", "Παράθυρο\nεπιλογής"),
    ("Align", "Στοίχιση"),
    ("Group", "Ομαδοποίηση"),
    ("Rotate", "Περιστροφή"),
    // References
    ("Table of Contents", "Πίνακας περιεχομένων"),
    ("Table of\nContents", "Πίνακας\nπεριεχομένων"),
    ("Table of Contents generation", "Δημιουργία πίνακα περιεχομένων"),
    ("Add Text", "Προσθήκη κειμένου"),
    ("Update Table", "Ενημέρωση πίνακα"),
    ("Footnotes", "Υποσημειώσεις"),
    ("Insert\nFootnote", "Εισαγωγή\nυποσημείωσης"),
    ("Insert Footnote", "Εισαγωγή υποσημείωσης"),
    ("Insert Endnote", "Εισαγωγή σημείωσης τέλους"),
    ("Next Footnote", "Επόμενη υποσημείωση"),
    ("Show Notes", "Εμφάνιση σημειώσεων"),
    ("Citations & Bibliography", "Παραθέσεις & βιβλιογραφία"),
    ("Insert\nCitation", "Εισαγωγή\nπαράθεσης"),
    ("Manage Sources", "Διαχείριση πηγών"),
    ("Style: APA", "Στυλ: APA"),
    ("Bibliography", "Βιβλιογραφία"),
    ("Captions", "Λεζάντες"),
    ("Insert\nCaption", "Εισαγωγή\nλεζάντας"),
    ("Insert Table of Figures", "Εισαγωγή πίνακα εικόνων"),
    ("Index", "Ευρετήριο"),
    ("Mark\nEntry", "Σήμανση\nλήμματος"),
    ("Insert Index", "Εισαγωγή ευρετηρίου"),
    ("Update Index", "Ενημέρωση ευρετηρίου"),
    ("Table of Authorities", "Πίνακας νομικών παραπομπών"),
    ("Mark\nCitation", "Σήμανση\nπαράθεσης"),
    // Mailings
    ("Create", "Δημιουργία"),
    ("Envelopes", "Φάκελοι"),
    ("Labels", "Ετικέτες"),
    ("Start Mail Merge", "Έναρξη συγχώνευσης αλληλογραφίας"),
    ("Start Mail\nMerge", "Έναρξη συγχώνευσης\nαλληλογραφίας"),
    ("Select\nRecipients", "Επιλογή\nπαραληπτών"),
    ("Edit\nRecipient List", "Επεξεργασία\nλίστας παραληπτών"),
    ("Write & Insert Fields", "Σύνταξη & εισαγωγή πεδίων"),
    ("Highlight\nMerge Fields", "Επισήμανση πεδίων\nσυγχώνευσης"),
    ("Address\nBlock", "Μπλοκ\nδιεύθυνσης"),
    ("Greeting\nLine", "Γραμμή\nχαιρετισμού"),
    ("Insert Merge\nField", "Εισαγωγή πεδίου\nσυγχώνευσης"),
    ("Rules", "Κανόνες"),
    ("Match Fields", "Αντιστοίχιση πεδίων"),
    ("Update Labels", "Ενημέρωση ετικετών"),
    ("Preview Results", "Προεπισκόπηση αποτελεσμάτων"),
    ("Preview\nResults", "Προεπισκόπηση\nαποτελεσμάτων"),
    ("Finish", "Ολοκλήρωση"),
    ("Finish &\nMerge", "Ολοκλήρωση &\nσυγχώνευση"),
    // Review
    ("Proofing", "Γλωσσικός έλεγχος"),
    ("Spelling &\nGrammar", "Ορθογραφία &\nγραμματική"),
    ("Thesaurus", "Θησαυρός"),
    ("Word Count", "Καταμέτρηση λέξεων"),
    ("Speech", "Ομιλία"),
    ("Read\nAloud", "Ανάγνωση\nφωναχτά"),
    ("Accessibility", "Προσβασιμότητα"),
    ("Check\nAccessibility", "Έλεγχος\nπροσβασιμότητας"),
    ("Language", "Γλώσσα"),
    ("New Comment", "Νέο σχόλιο"),
    ("Delete", "Διαγραφή"),
    ("Previous", "Προηγούμενο"),
    ("Next", "Επόμενο"),
    ("Show Comments", "Εμφάνιση σχολίων"),
    ("Tracking", "Παρακολούθηση"),
    ("Track\nChanges", "Παρακολούθηση\nαλλαγών"),
    ("Simple Markup", "Απλή σήμανση"),
    ("Show Markup", "Εμφάνιση σήμανσης"),
    ("Reviewing Pane", "Παράθυρο αναθεώρησης"),
    ("Changes", "Αλλαγές"),
    ("Accept", "Αποδοχή"),
    ("Reject", "Απόρριψη"),
    ("Compare", "Σύγκριση"),
    ("Protect", "Προστασία"),
    // View
    ("Views", "Προβολές"),
    ("Read\nMode", "Λειτουργία\nανάγνωσης"),
    ("Print\nLayout", "Διάταξη\nεκτύπωσης"),
    ("Web\nLayout", "Διάταξη\nweb"),
    ("view\u{4}Outline", "Διάρθρωση"),
    ("Draft", "Πρόχειρο"),
    ("Dark Mode", "Σκούρα λειτουργία"),
    ("Switch\nModes", "Εναλλαγή\nλειτουργιών"),
    ("Show the page in dark colours", "Εμφάνιση της σελίδας με σκούρα χρώματα"),
    ("App\nTheme", "Θέμα\nεφαρμογής"),
    ("Colours for the ribbon and menus (also under File ▸ Theme)", "Χρώματα για την κορδέλα και τα μενού (και στο Αρχείο ▸ Θέμα)"),
    ("Show", "Εμφάνιση"),
    ("Ruler", "Χάρακας"),
    ("Gridlines", "Γραμμές πλέγματος"),
    ("Navigation Pane", "Παράθυρο περιήγησης"),
    ("Zoom", "Ζουμ"),
    ("One Page", "Μία σελίδα"),
    ("Multiple Pages", "Πολλές σελίδες"),
    ("Page Width", "Πλάτος σελίδας"),
    ("Window", "Παράθυρο"),
    ("New Window", "Νέο παράθυρο"),
    ("Arrange All", "Τακτοποίηση όλων"),
    ("Split", "Διαίρεση"),
    ("Switch\nWindows", "Εναλλαγή\nπαραθύρων"),
    ("Macros", "Μακροεντολές"),
    ("Copy and paste", "Αντιγραφή και επικόλληση"),
    ("Ctrl+C and Ctrl+V keep the formatting, pictures and tables you copy. The arrow under Paste offers Merge Formatting and Keep Text Only (Ctrl+Shift+V).", "Τα Ctrl+C και Ctrl+V κρατούν τη μορφοποίηση, τις εικόνες και τους πίνακες που αντιγράφετε. Το βέλος κάτω από την Επικόλληση προσφέρει Συγχώνευση μορφοποίησης και Διατήρηση μόνο κειμένου (Ctrl+Shift+V)."),
    ("Give titles a Heading style: they appear in the Navigation pane, the Table of Contents and Go To (Ctrl+G).", "Δώστε στους τίτλους στυλ Επικεφαλίδας: εμφανίζονται στο παράθυρο Περιήγησης, στον Πίνακα περιεχομένων και στη Μετάβαση (Ctrl+G)."),
    ("Find, Go To and Select", "Εύρεση, Μετάβαση και Επιλογή"),
    ("Find (Ctrl+F) with Match case and Whole words, Replace, Go To a page, heading or bookmark, and Select All, Objects or a Paragraph.", "Εύρεση (Ctrl+F) με διάκριση πεζών-κεφαλαίων και ολόκληρες λέξεις, Αντικατάσταση, Μετάβαση σε σελίδα, επικεφαλίδα ή σελιδοδείκτη, και Επιλογή όλων, αντικειμένων ή παραγράφου."),
    ("Cover pages", "Εξώφυλλα"),
    ("Start a document with a ready-made cover page, or add a blank page or a page break.", "Ξεκινήστε ένα έγγραφο με έτοιμο εξώφυλλο ή προσθέστε κενή σελίδα ή αλλαγή σελίδας."),
    ("WordArt and text boxes", "WordArt και πλαίσια κειμένου"),
    ("Insert WordArt, pick a style and a Transform to bend it. Turn it with its rotation handle: its effects turn with it.", "Εισαγάγετε WordArt, διαλέξτε στυλ και Μετασχηματισμό για να το λυγίσετε. Περιστρέψτε το με τη λαβή περιστροφής: τα εφέ του περιστρέφονται μαζί του."),
    ("Give every page a look in one click: parchment, notebook, blueprint, watercolor, a winter landscape and more.", "Δώστε όψη σε κάθε σελίδα με ένα κλικ: περγαμηνή, τετράδιο, σχέδιο, ακουαρέλα, χειμωνιάτικο τοπίο και άλλα."),
    ("Paint areas of a page, then give each area an effect: serpents, icicles, frames or ornaments, always behind the text.", "Βάψτε περιοχές μιας σελίδας και δώστε σε καθεμία ένα εφέ: φίδια, παγοκρυστάλλους, πλαίσια ή διακοσμητικά, πάντα πίσω από το κείμενο."),
    ("Chapter themes", "Θέματα κεφαλαίων"),
    ("Turn headings into illustrated chapter openings with matching art and fonts.", "Μετατρέψτε τις επικεφαλίδες σε εικονογραφημένες αρχές κεφαλαίων με ταιριαστή εικόνα και γραμματοσειρές."),
    ("Build a table of contents from your headings and update it when they change.", "Δημιουργήστε πίνακα περιεχομένων από τις επικεφαλίδες σας και ενημερώστε τον όταν αλλάζουν."),
    ("Mail merge", "Συγχώνευση αλληλογραφίας"),
    ("Write one letter, link it to a list (CSV), and make a letter, envelope or label for every person on it.", "Γράψτε μία επιστολή, συνδέστε την με μια λίστα (CSV) και φτιάξτε επιστολή, φάκελο ή ετικέτα για κάθε άτομο της λίστας."),
    ("Turn on Track Changes to see every edit, then accept or reject them one by one. Comments sit next to the page.", "Ενεργοποιήστε την Παρακολούθηση αλλαγών για να βλέπετε κάθε επεξεργασία και αποδεχτείτε ή απορρίψτε τες μία μία. Τα σχόλια βρίσκονται δίπλα στη σελίδα."),
    ("Read Mode for reading, Outline to reorganise by headings, Web Layout and Draft for plain editing.", "Λειτουργία ανάγνωσης για διάβασμα, Διάρθρωση για αναδιοργάνωση ανά επικεφαλίδες, Διάταξη Web και Πρόχειρο για απλή επεξεργασία."),
    ("Help is always here", "Η βοήθεια είναι πάντα εδώ"),
    ("Press F1 for Help and the keyboard shortcuts. Show Training starts this tour again.", "Πατήστε F1 για Βοήθεια και τις συντομεύσεις πληκτρολογίου. Η Εκπαίδευση ξεκινά ξανά αυτή την περιήγηση."),
    ("Step {} of {}", "Βήμα {} από {}"),
    ("End Tour", "Τέλος περιήγησης"),
    ("New document", "Νέο έγγραφο"),
    ("Undo / Redo", "Αναίρεση / Ακύρωση αναίρεσης"),
    ("Copy / Cut / Paste with formatting", "Αντιγραφή / Αποκοπή / Επικόλληση με μορφοποίηση"),
    ("Paste text only", "Επικόλληση μόνο κειμένου"),
    ("Select all", "Επιλογή όλων"),
    ("Go To a page, heading or bookmark", "Μετάβαση σε σελίδα, επικεφαλίδα ή σελιδοδείκτη"),
    ("Bold / Italic / Underline", "Έντονα / Πλάγια / Υπογράμμιση"),
    ("Double underline", "Διπλή υπογράμμιση"),
    ("All caps / Small caps", "Όλα κεφαλαία / Μικρά κεφαλαία"),
    ("Subscript / Superscript", "Δείκτης / Εκθέτης"),
    ("Larger / smaller font", "Μεγαλύτερη / μικρότερη γραμματοσειρά"),
    ("Clear character formatting", "Απαλοιφή μορφοποίησης χαρακτήρων"),
    ("Align left / center / right / justify", "Στοίχιση αριστερά / στο κέντρο / δεξιά / πλήρης"),
    ("Single / 1.5 / double line spacing", "Μονό / 1,5 / διπλό διάστιχο"),
    ("Show or hide formatting marks", "Εμφάνιση ή απόκρυψη σημαδιών μορφοποίησης"),
    ("Show or hide the ribbon", "Εμφάνιση ή απόκρυψη της κορδέλας"),
    ("Fonts, paragraphs, styles, the clipboard, Find and Select.", "Γραμματοσειρές, παράγραφοι, στυλ, πρόχειρο, Εύρεση και Επιλογή."),
    ("Cover pages, tables, pictures, shapes, charts, WordArt, headers, footers, page numbers, symbols and equations.", "Εξώφυλλα, πίνακες, εικόνες, σχήματα, γραφήματα, WordArt, κεφαλίδες, υποσέλιδα, αριθμοί σελίδων, σύμβολα και εξισώσεις."),
    ("Themes, colours, Page Styles, watermarks, page borders, the Styling Brush and chapter themes.", "Θέματα, χρώματα, Στυλ σελίδας, υδατογραφήματα, περιγράμματα σελίδας, το Πινέλο στυλ και θέματα κεφαλαίων."),
    ("Margins, orientation, size, columns, breaks, indents, spacing and arranging objects.", "Περιθώρια, προσανατολισμός, μέγεθος, στήλες, αλλαγές, εσοχές, διαστήματα και τακτοποίηση αντικειμένων."),
    ("Table of contents, footnotes, citations and bibliography, captions and the index.", "Πίνακας περιεχομένων, υποσημειώσεις, παραπομπές και βιβλιογραφία, λεζάντες και ευρετήριο."),
    ("Envelopes, labels and mail merge from a CSV list.", "Φάκελοι, ετικέτες και συγχώνευση αλληλογραφίας από λίστα CSV."),
    ("Spelling, word count, comments, Track Changes, compare and protect.", "Ορθογραφία, καταμέτρηση λέξεων, σχόλια, Παρακολούθηση αλλαγών, σύγκριση και προστασία."),
    ("Read Mode, Print Layout, Outline, the ruler, zoom and windows.", "Λειτουργία ανάγνωσης, Διάταξη εκτύπωσης, Διάρθρωση, χάρακας, ζουμ και παράθυρα."),
    ("Start the guided tour", "Έναρξη της καθοδηγούμενης περιήγησης"),
    ("Contact Support", "Επικοινωνία με την υποστήριξη"),
    ("Opens a new GitHub issue in your browser, with the app version and system filled in", "Ανοίγει νέο ζήτημα στο GitHub στο πρόγραμμα περιήγησης, με συμπληρωμένη την έκδοση της εφαρμογής και το σύστημα"),
    ("About", "Πληροφορίες"),
    ("Getting started", "Πρώτα βήματα"),
    ("Open any Word document (.docx), or .doc, .odt, .rtf, .html and .txt files. Type on the page; the ribbon above holds every command, grouped by tab. Your work is saved as .docx, so Word and LibreOffice open it as it looks here.", "Ανοίξτε οποιοδήποτε έγγραφο Word (.docx) ή αρχεία .doc, .odt, .rtf, .html και .txt. Πληκτρολογήστε στη σελίδα· η κορδέλα επάνω έχει κάθε εντολή, ομαδοποιημένη ανά καρτέλα. Η εργασία σας αποθηκεύεται ως .docx, ώστε το Word και το LibreOffice να την ανοίγουν όπως φαίνεται εδώ."),
    ("AutoRecover keeps a copy while you work: after a crash, RustyDocumentWriter offers it the next time it starts.", "Η Αυτόματη αποκατάσταση κρατά αντίγραφο ενώ εργάζεστε: μετά από κατάρρευση, το RustyDocumentWriter το προσφέρει την επόμενη φορά που θα ξεκινήσει."),
    ("Keyboard shortcuts", "Συντομεύσεις πληκτρολογίου"),
    ("What's on each tab", "Τι υπάρχει σε κάθε καρτέλα"),
    ("Your privacy", "Το απόρρητό σας"),
    ("Your documents never leave this computer. RustyDocumentWriter has no telemetry and no update check, and never fetches pictures or files a document links to on the internet.", "Τα έγγραφά σας δεν φεύγουν ποτέ από αυτόν τον υπολογιστή. Το RustyDocumentWriter δεν έχει τηλεμετρία ούτε έλεγχο ενημερώσεων και δεν κατεβάζει ποτέ εικόνες ή αρχεία από το διαδίκτυο στα οποία παραπέμπει ένα έγγραφο."),
    ("Help and keyboard shortcuts (F1)", "Βοήθεια και συντομεύσεις πληκτρολογίου (F1)"),
    ("A guided tour of the ribbon", "Καθοδηγούμενη περιήγηση στην κορδέλα"),
    // Help
    ("Contact\nSupport", "Επικοινωνία με\nυποστήριξη"),
    ("Show\nTraining", "Εμφάνιση\nεκπαίδευσης"),
    // Status bar
    ("Customize Status Bar", "Προσαρμογή γραμμής κατάστασης"),
    ("Page Number", "Αριθμός σελίδας"),
    ("Accessibility Checker", "Έλεγχος προσβασιμότητας"),
    ("View Shortcuts", "Συντομεύσεις προβολής"),
    ("Zoom Slider", "Ρυθμιστικό ζουμ"),
    ("Page number", "Αριθμός σελίδας"),
    ("Word count", "Καταμέτρηση λέξεων"),
    ("View shortcuts", "Συντομεύσεις προβολής"),
    ("Zoom slider", "Ρυθμιστικό ζουμ"),
    ("Hide the status bar", "Απόκρυψη της γραμμής κατάστασης"),
    ("Page {} of {}", "Σελίδα {} από {}"),
    ("{} words", "{} λέξεις"),
    ("1 word", "1 λέξη"),
    ("English (United States)", "Αγγλικά (Ηνωμένες Πολιτείες)"),
    ("Accessibility: Good to go", "Προσβασιμότητα: Όλα εντάξει"),
    ("Focus", "Εστίαση"),
    // Navigation pane, header/footer labels
    ("Navigation", "Περιήγηση"),
    ("Search document", "Αναζήτηση στο έγγραφο"),
    ("Create an interactive outline of your document by applying Heading styles.", "Δημιουργήστε ένα αλληλεπιδραστικό διάγραμμα του εγγράφου σας εφαρμόζοντας στυλ επικεφαλίδων."),
    // File (backstage)
    ("Back", "Πίσω"),
    ("file\u{4}Home", "Αρχική"),
    ("New", "Δημιουργία"),
    ("Open", "Άνοιγμα"),
    ("Info", "Πληροφορίες"),
    ("Theme", "Θέμα"),
    ("Theme:", "Θέμα:"),
    ("Options", "Επιλογές"),
    ("Save", "Αποθήκευση"),
    ("Save As", "Αποθήκευση ως"),
    ("Print", "Εκτύπωση"),
    ("Export", "Εξαγωγή"),
    ("Close", "Κλείσιμο"),
    ("Good day", "Καλημέρα"),
    ("Blank document", "Κενό έγγραφο"),
    ("Browse…", "Αναζήτηση…"),
    ("Not saved yet", "Δεν έχει αποθηκευτεί ακόμα"),
    ("Words", "Λέξεις"),
    ("Parts in package", "Τμήματα στο πακέτο"),
    ("Compatibility mode", "Λειτουργία συμβατότητας"),
    ("Mode 15 (current)", "Λειτουργία 15 (τρέχουσα)"),
    ("Mode 14", "Λειτουργία 14"),
    ("Mode 12", "Λειτουργία 12"),
    ("Legacy ({})", "Παλαιού τύπου ({})"),
    ("Recent", "Πρόσφατα"),
    ("Clear all", "Απαλοιφή όλων"),
    ("Remove every document from the Recent list", "Κατάργηση όλων των εγγράφων από τη λίστα πρόσφατων"),
    ("Documents you open will show up here.", "Τα έγγραφα που ανοίγετε θα εμφανίζονται εδώ."),
    ("Remove from list", "Κατάργηση από τη λίστα"),
    ("Copy path", "Αντιγραφή διαδρομής"),
    ("Clear all recent documents", "Απαλοιφή όλων των πρόσφατων εγγράφων"),
    // File ▸ Theme
    ("Colours for the ribbon, menus and the area around the pages. Your documents are not changed.", "Χρώματα για την κορδέλα, τα μενού και την περιοχή γύρω από τις σελίδες. Τα έγγραφά σας δεν αλλάζουν."),
    (
        "Following your system's appearance: light mode uses {}, dark mode uses {}. Picking a theme replaces the one for its mode.",
        "Ακολουθείται η εμφάνιση του συστήματος: η φωτεινή λειτουργία χρησιμοποιεί το {}, η σκούρα το {}. Η επιλογή ενός θέματος αντικαθιστά εκείνο της λειτουργίας του.",
    ),
    ("dark", "σκούρο"),
    ("light", "φωτεινό"),
    ("Black", "Μαύρο"),
    ("White", "Λευκό"),
    // File ▸ Options
    ("Changes apply right away and are remembered.", "Οι αλλαγές εφαρμόζονται αμέσως και διατηρούνται."),
    ("Appearance", "Εμφάνιση"),
    ("Interface language", "Γλώσσα περιβάλλοντος εργασίας"),
    ("Same as the system ({})", "Ίδια με του συστήματος ({})"),
    ("Use one theme", "Χρήση ενός θέματος"),
    ("Match the system's light or dark mode", "Αντιστοίχιση με τη φωτεινή ή σκούρα λειτουργία του συστήματος"),
    ("Light mode", "Φωτεινή λειτουργία"),
    ("Dark mode", "Σκούρα λειτουργία"),
    ("Your system doesn't report light or dark mode, so the single theme above is used.", "Το σύστημά σας δεν αναφέρει φωτεινή ή σκούρα λειτουργία, επομένως χρησιμοποιείται το παραπάνω θέμα."),
    ("Accent colour", "Χρώμα έμφασης"),
    ("The theme's own accent", "Το χρώμα έμφασης του θέματος"),
    ("Any colour", "Οποιοδήποτε χρώμα"),
    ("Interface size", "Μέγεθος περιβάλλοντος εργασίας"),
    ("Ribbon and status bar", "Κορδέλα και γραμμή κατάστασης"),
    ("Collapse the ribbon to its tabs (Ctrl+F1, or double-click a tab)", "Σύμπτυξη της κορδέλας στις καρτέλες της (Ctrl+F1 ή διπλό κλικ σε καρτέλα)"),
    ("Show the status bar", "Εμφάνιση της γραμμής κατάστασης"),
    ("Tip: right-click the status bar to change these too.", "Συμβουλή: κάντε δεξί κλικ στη γραμμή κατάστασης για να τα αλλάξετε κι από εκεί."),
    ("Blinking cursor", "Δρομέας που αναβοσβήνει"),
    ("Cursor width", "Πλάτος δρομέα"),
    ("Zoom when starting", "Ζουμ κατά την εκκίνηση"),
    ("Show the ruler", "Εμφάνιση του χάρακα"),
    ("Show the navigation pane", "Εμφάνιση του παραθύρου περιήγησης"),
    ("Restore all defaults", "Επαναφορά όλων των προεπιλογών"),
    // Accent colour names
    ("Blue", "Μπλε"),
    ("Sky", "Γαλάζιο"),
    ("Teal", "Γαλαζοπράσινο"),
    ("Green", "Πράσινο"),
    ("Olive", "Λαδί"),
    ("Orange", "Πορτοκαλί"),
    ("Red", "Κόκκινο"),
    ("Pink", "Ροζ"),
    ("Purple", "Μωβ"),
    ("Violet", "Βιολετί"),
    ("Slate", "Σχιστόλιθος"),
    // Dialogs
    ("OK", "OK"),
    ("Cancel", "Άκυρο"),
    ("Don't Save", "Χωρίς αποθήκευση"),
    ("Do you want to save changes to “{}”?", "Θέλετε να αποθηκεύσετε τις αλλαγές στο «{}»;"),
    ("Characters (no spaces)", "Χαρακτήρες (χωρίς διαστήματα)"),
    ("Characters (with spaces)", "Χαρακτήρες (με διαστήματα)"),
    ("Paragraphs", "Παράγραφοι"),
    ("Find and Replace", "Εύρεση και αντικατάσταση"),
    ("Find what:", "Εύρεση του:"),
    ("<< Less", "<< Λιγότερα"),
    ("More >>", "Περισσότερα >>"),
    ("Match case", "Διάκριση πεζών-κεφαλαίων"),
    ("Find whole words only", "Εύρεση μόνο ολόκληρων λέξεων"),
    ("Find Previous", "Εύρεση προηγούμενου"),
    ("Find All", "Εύρεση όλων"),
    ("Count the matches and go to the first one", "Μέτρηση των αποτελεσμάτων και μετάβαση στο πρώτο"),
    ("Found {} match(es).", "Βρέθηκαν {} αποτελέσματα."),
    ("RustyDocumentWriter didn't find what you're looking for.", "Το RustyDocumentWriter δεν βρήκε αυτό που αναζητάτε."),
    ("Enter page number (1 to {}):", "Πληκτρολογήστε αριθμό σελίδας (1 έως {}):"),
    ("This document has no headings.", "Αυτό το έγγραφο δεν έχει επικεφαλίδες."),
    ("This document has no bookmarks.", "Αυτό το έγγραφο δεν έχει σελιδοδείκτες."),
    ("page", "σελίδα"),
    ("Find... (Ctrl+F)", "Εύρεση... (Ctrl+F)"),
    ("Advanced Find...", "Σύνθετη εύρεση..."),
    ("Go To... (Ctrl+G)", "Μετάβαση σε... (Ctrl+G)"),
    ("Select All (Ctrl+A)", "Επιλογή όλων (Ctrl+A)"),
    ("Select Objects", "Επιλογή αντικειμένων"),
    ("Select Paragraph", "Επιλογή παραγράφου"),
    ("This document has no floating objects (pictures, shapes, text boxes or WordArt in front of or behind text).", "Αυτό το έγγραφο δεν έχει αιωρούμενα αντικείμενα (εικόνες, σχήματα, πλαίσια κειμένου ή WordArt μπροστά ή πίσω από το κείμενο)."),
    ("Replace with:", "Αντικατάσταση με:"),
    ("Find Next", "Εύρεση επόμενου"),
    ("Replace All", "Αντικατάσταση όλων"),
    ("RustyDocumentWriter made {} replacement(s).", "Το RustyDocumentWriter έκανε {} αντικαταστάσεις."),
    ("About RustyDocumentWriter", "Πληροφορίες για το RustyDocumentWriter"),
    (
        "RustyDocumentWriter — an open-source word processor built around faithful DOCX layout.\n\nWritten in Rust. Layout follows the format's real-world rules (GDI line metrics, tab, spacing, widow/orphan and table conventions) and documents round-trip without losing unknown content.",
        "RustyDocumentWriter — ένας επεξεργαστής κειμένου ανοιχτού κώδικα, χτισμένος γύρω από την πιστή διάταξη των αρχείων DOCX.\n\nΓραμμένος σε Rust. Η διάταξη ακολουθεί τους πραγματικούς κανόνες της μορφής (μετρικές γραμμών GDI, στηλοθέτες, αποστάσεις, χήρες/ορφανές γραμμές και συμβάσεις πινάκων) και τα έγγραφα αποθηκεύονται ξανά χωρίς να χάνεται άγνωστο περιεχόμενο.",
    ),
    ("Not available yet", "Δεν είναι ακόμα διαθέσιμο"),
    (
        "“{}” isn't implemented in this version of RustyDocumentWriter yet. Any existing content of this kind in your documents is preserved when you save.",
        "Η δυνατότητα «{}» δεν υπάρχει ακόμα σε αυτήν την έκδοση του RustyDocumentWriter. Όποιο υπάρχον περιεχόμενο αυτού του είδους έχουν τα έγγραφά σας διατηρείται κατά την αποθήκευση.",
    ),
    ("Macros were removed", "Οι μακροεντολές καταργήθηκαν"),
    (
        "This type of file can't contain macros, so they were left out. To keep them, save as a Word Macro-Enabled Document (.docm).",
        "Αυτός ο τύπος αρχείου δεν μπορεί να περιέχει μακροεντολές, γι' αυτό παραλείφθηκαν. Για να τις διατηρήσετε, αποθηκεύστε ως Έγγραφο του Word με δυνατότητα μακροεντολών (.docm).",
    ),
    ("Couldn't save the document", "Δεν ήταν δυνατή η αποθήκευση του εγγράφου"),
    ("Couldn't open the document", "Δεν ήταν δυνατό το άνοιγμα του εγγράφου"),
    ("Welcome back!", "Καλώς ήρθατε ξανά!"),
    ("Pick up where you left off, on page {}.", "Συνεχίστε από εκεί που σταματήσατε, στη σελίδα {}."),
    ("Pick up where you left off.", "Συνεχίστε από εκεί που σταματήσατε."),
    ("Continue", "Συνέχεια"),
    // Design ▸ Chapters
    ("Chapters", "Κεφάλαια"),
    ("Chapter\nTheme", "Θέμα\nκεφαλαίων"),
    ("Insert\nChapter", "Εισαγωγή\nκεφαλαίου"),
    ("Explorer's Journal", "Ημερολόγιο εξερευνητή"),
    ("Clockwork", "Ρολογάδικο"),
    ("Seafarer", "Θαλασσοπόρος"),
    ("Keys & Doors", "Κλειδιά και πόρτες"),
    ("Chapter Themes", "Θέματα κεφαλαίων"),
    ("Running heads (chapter title and emblem)", "Τρέχουσες κεφαλίδες (τίτλος κεφαλαίου και έμβλημα)"),
    ("Decorated page numbers", "Διακοσμημένοι αριθμοί σελίδων"),
    ("Book typography (justified, first-line indents)", "Τυπογραφία βιβλίου (πλήρης στοίχιση, εσοχές πρώτης γραμμής)"),
    ("Tinted paper", "Χρωματιστό χαρτί"),
    ("Chapter", "Κεφάλαιο"),
    ("Insert Chapter", "Εισαγωγή κεφαλαίου"),
    ("Start on:", "Έναρξη σε:"),
    ("Next page", "Επόμενη σελίδα"),
    ("Odd page", "Μονή σελίδα"),
    ("Emblem above the title", "Έμβλημα πάνω από τον τίτλο"),
    ("Drop cap on the first paragraph", "Αρχιγράμματο στην πρώτη παράγραφο"),
    ("Chapter title", "Τίτλος κεφαλαίου"),
    ("Opener:", "Άνοιγμα:"),
    ("At the top of the first page", "Στην κορυφή της πρώτης σελίδας"),
    ("A full page: a found document", "Ολόκληρη σελίδα: ένα παλιό έγγραφο"),
    ("Paper texture on every page", "Υφή χαρτιού σε κάθε σελίδα"),
    ("The theme's", "Του θέματος"),
    ("Tape Picture", "Κόλληση εικόνας"),
    ("Select a picture first: click it once, then choose Tape Picture.", "Επιλέξτε πρώτα μια εικόνα: κάντε κλικ πάνω της μία φορά και μετά επιλέξτε Κόλληση εικόνας."),
    ("Only pictures can be taped onto the page.", "Μόνο εικόνες μπορούν να κολληθούν στη σελίδα."),
    ("This picture is already taped onto the page.", "Αυτή η εικόνα είναι ήδη κολλημένη στη σελίδα."),
    ("Couldn't export", "Δεν ήταν δυνατή η εξαγωγή"),
    ("Couldn't read the picture", "Δεν ήταν δυνατή η ανάγνωση της εικόνας"),
    ("Unsupported picture", "Μη υποστηριζόμενη εικόνα"),
    ("Something went wrong", "Κάτι πήγε στραβά"),
    ("The conversion stopped unexpectedly.", "Η μετατροπή σταμάτησε απροσδόκητα."),
    ("LibreOffice is needed", "Χρειάζεται το LibreOffice"),
    (
        "“{}” is a {}. RustyDocumentWriter converts these with LibreOffice, which isn't installed. Install it from libreoffice.org, or save the file as .docx in another program.",
        "Το «{}» είναι {}. Το RustyDocumentWriter μετατρέπει αυτά τα αρχεία με το LibreOffice, το οποίο δεν είναι εγκατεστημένο. Εγκαταστήστε το από το libreoffice.org ή αποθηκεύστε το αρχείο ως .docx σε άλλο πρόγραμμα.",
    ),
    ("Converting “{}”…", "Μετατροπή του «{}»…"),
    ("Exporting “{}”…", "Εξαγωγή του «{}»…"),
    ("Exporting “{}” with LibreOffice…", "Εξαγωγή του «{}» με το LibreOffice…"),
    ("Cannot write {}: {}", "Δεν είναι δυνατή η εγγραφή του {}: {}"),
    ("RustyDocumentWriter can't export .{} files.", "Το RustyDocumentWriter δεν μπορεί να εξαγάγει αρχεία .{}."),
    ("Converted a {}", "Μετατράπηκε: {}"),
    (
        "“{}” was converted to a Word document with LibreOffice. Saving creates a new .docx; the original file is not changed.",
        "Το «{}» μετατράπηκε σε έγγραφο του Word με το LibreOffice. Η αποθήκευση δημιουργεί νέο αρχείο .docx· το αρχικό αρχείο δεν αλλάζει.",
    ),
    // File formats (convert::Format::describe)
    ("Word document", "έγγραφο του Word"),
    ("Word 97-2003 document (.doc)", "έγγραφο του Word 97-2003 (.doc)"),
    ("password-protected document", "έγγραφο με κωδικό πρόσβασης"),
    ("OpenDocument text (.odt)", "κείμενο OpenDocument (.odt)"),
    ("Rich Text Format (.rtf)", "αρχείο εμπλουτισμένου κειμένου (.rtf)"),
    ("web page (.html)", "ιστοσελίδα (.html)"),
    ("plain text", "απλό κείμενο"),
    ("unrecognised file", "μη αναγνωρίσιμο αρχείο"),
    // File dialog filters
    ("All Documents", "Όλα τα έγγραφα"),
    ("Word Documents", "Έγγραφα του Word"),
    ("Other Documents (converted with LibreOffice)", "Άλλα έγγραφα (μετατροπή με το LibreOffice)"),
    ("Word Document", "Έγγραφο του Word"),
    ("Word Macro-Enabled Document", "Έγγραφο του Word με δυνατότητα μακροεντολών"),
    ("Word Template", "Πρότυπο του Word"),
    ("Word Macro-Enabled Template", "Πρότυπο του Word με δυνατότητα μακροεντολών"),
    ("Plain Text", "Απλό κείμενο"),
    // Page & Design
    ("spacing\u{4}Open", "Ανοιχτή"),
    ("Apply to:", "Εφαρμογή σε:"),
    ("Auto", "Αυτόματο"),
    ("Box", "Πλαίσιο"),
    ("Built-In", "Ενσωματωμένα"),
    ("Continuous", "Συνεχής"),
    ("Couldn't save the defaults: {}", "Δεν ήταν δυνατή η αποθήκευση των προεπιλογών: {}"),
    ("Custom Watermark…", "Προσαρμοσμένο υδατογράφημα…"),
    ("Dashed (small gap)", "Διακεκομμένη (μικρό κενό)"),
    ("Default", "Προεπιλογή"),
    ("Diagonal", "Διαγώνια"),
    ("Distance from text:", "Απόσταση από το κείμενο:"),
    ("Dot dash", "Τελεία παύλα"),
    ("Do you want to set the current style set and theme as default? This affects all new documents.", "Θέλετε να ορίσετε το τρέχον σύνολο στυλ και το θέμα ως προεπιλογή; Αυτό επηρεάζει όλα τα νέα έγγραφα."),
    ("Drop Cap Options…", "Επιλογές αρχιγράμματου…"),
    ("Dropped", "Εσοχή"),
    ("Edge of page", "Άκρη σελίδας"),
    ("Horizontal", "Οριζόντια"),
    ("In margin", "Στο περιθώριο"),
    ("Lines to drop:", "Γραμμές εσοχής:"),
    ("Measure from:", "Μέτρηση από:"),
    ("No", "Όχι"),
    ("Yes", "Ναι"),
    ("None", "Κανένα"),
    ("No picture selected", "Δεν επιλέχθηκε εικόνα"),
    ("No watermark", "Χωρίς υδατογράφημα"),
    ("Page Borders", "Περιγράμματα σελίδας"),
    ("Picture watermark", "Υδατογράφημα εικόνας"),
    ("Printed Watermark", "Εκτυπωμένο υδατογράφημα"),
    ("Remove Current Cover Page", "Κατάργηση τρέχουσας σελίδας εξωφύλλου"),
    ("Remove Watermark", "Κατάργηση υδατογραφήματος"),
    ("Restart Each Page", "Επανεκκίνηση σε κάθε σελίδα"),
    ("Restart Each Section", "Επανεκκίνηση σε κάθε ενότητα"),
    ("Select Picture…", "Επιλογή εικόνας…"),
    ("Semitransparent", "Ημιδιαφανές"),
    ("Style Set", "Σύνολο στυλ"),
    ("Suppress for Current Paragraph", "Απόκρυψη για την τρέχουσα παράγραφο"),
    ("Text watermark", "Υδατογράφημα κειμένου"),
    ("Thick-thin", "Παχιά-λεπτή"),
    ("Thin-thick", "Λεπτή-παχιά"),
    ("This section", "Αυτή την ενότητα"),
    ("This section - All except first page", "Αυτή την ενότητα - Όλες εκτός της πρώτης σελίδας"),
    ("This section - First page only", "Αυτή την ενότητα - Μόνο πρώτη σελίδα"),
    ("Triple", "Τριπλή"),
    ("Washout", "Ξεθώριασμα"),
    ("Whole document", "Ολόκληρο το έγγραφο"),
    ("Drop caps can only be added to paragraphs in the main text.", "Αρχιγράμματα μπορούν να προστεθούν μόνο σε παραγράφους του κύριου κειμένου."),
    ("Setting:", "Ρύθμιση:"),
    ("Style:", "Στυλ:"),
    ("Color:", "Χρώμα:"),
    ("Width:", "Πλάτος:"),
    ("Text:", "Κείμενο:"),
    ("Font:", "Γραμματοσειρά:"),
    ("Size:", "Μέγεθος:"),
    ("Scale:", "Κλίμακα:"),
    ("Layout:", "Διάταξη:"),
    ("Top:", "Επάνω:"),
    ("Bottom:", "Κάτω:"),
    ("Classic", "Κλασικό"),
    ("Bold Band", "Έντονη ταινία"),
    ("Sidebar", "Πλευρική γραμμή"),
    ("Minimal", "Μινιμαλιστικό"),
    ("Frame", "Πλαίσιο"),
    ("Shaded", "Σκιασμένο"),
    ("Office Theme", "Θέμα του Office"),
    ("Office 2013 - 2022 Theme", "Θέμα του Office 2013 - 2022"),
    ("Office 2007 - 2010 Theme", "Θέμα του Office 2007 - 2010"),
    ("Grayscale", "Κλίμακα του γκρι"),
    ("Ocean", "Ωκεανός"),
    ("Forest", "Δάσος"),
    ("Sunset", "Ηλιοβασίλεμα"),
    ("Berry", "Μούρο"),
    ("Earth", "Γη"),
    ("Citrus", "Εσπεριδοειδή"),
    ("Lavender", "Λεβάντα"),
    ("Marine", "Θάλασσα"),
    ("Paper", "Χαρτί"),
    ("No Paragraph Space", "Χωρίς απόσταση παραγράφων"),
    ("Compact", "Συμπαγής"),
    ("Tight", "Σφιχτή"),
    ("Relaxed", "Χαλαρή"),
    ("Subtle Solids", "Ήπια συμπαγή"),
    ("Top Shadow", "Επάνω σκιά"),
    ("Extreme Shadow", "Ακραία σκιά"),
    ("Glow Edge", "Άκρη λάμψης"),
    ("Soft Edge", "Απαλή άκρη"),
    ("Confidential", "Εμπιστευτικό"),
    ("Disclaimers", "Αποποιήσεις ευθύνης"),
    ("Urgent", "Επείγον"),
    ("CONFIDENTIAL", "ΕΜΠΙΣΤΕΥΤΙΚΟ"),
    ("DO NOT COPY", "ΝΑ ΜΗΝ ΑΝΤΙΓΡΑΦΕΙ"),
    ("DRAFT", "ΠΡΟΣΧΕΔΙΟ"),
    ("SAMPLE", "ΔΕΙΓΜΑ"),
    ("ASAP", "ΑΜΕΣΑ"),
    ("URGENT", "ΕΠΕΙΓΟΝ"),
    // References & Review
    ("Above selected item", "Επάνω από το επιλεγμένο στοιχείο"),
    ("Accept All Changes", "Αποδοχή όλων των αλλαγών"),
    ("Accept All Changes and Stop Tracking", "Αποδοχή όλων των αλλαγών και διακοπή παρακολούθησης"),
    ("Accept and Move to Next", "Αποδοχή και μετάβαση στην επόμενη"),
    ("Accept This Change", "Αποδοχή αυτής της αλλαγής"),
    ("Add", "Προσθήκη"),
    ("Add author", "Προσθήκη συντάκτη"),
    ("Add New Source…", "Προσθήκη νέας προέλευσης…"),
    ("Add to Dictionary", "Προσθήκη στο λεξικό"),
    ("All", "Όλες"),
    ("All Markup", "Όλες οι σημάνσεις"),
    ("Allow only this type of editing in the document:", "Να επιτρέπεται μόνο αυτός ο τύπος επεξεργασίας στο έγγραφο:"),
    ("Author", "Συντάκτης"),
    ("Automatic Table 1", "Αυτόματος πίνακας 1"),
    ("Automatic Table 2", "Αυτόματος πίνακας 2"),
    ("Below selected item", "Κάτω από το επιλεγμένο στοιχείο"),
    ("Book", "Βιβλίο"),
    ("Bookmark name:", "Όνομα σελιδοδείκτη:"),
    ("Bookmark names start with a letter and use only letters, numbers and _.", "Τα ονόματα σελιδοδεικτών ξεκινούν με γράμμα και περιέχουν μόνο γράμματα, αριθμούς και _."),
    ("Bookmarks", "Σελιδοδείκτες"),
    ("Bookmark text", "Κείμενο σελιδοδείκτη"),
    ("Caption", "Λεζάντα"),
    ("Caption label:", "Ετικέτα λεζάντας:"),
    ("captions\u{4}Update Table", "Ενημέρωση πίνακα"),
    ("toa\u{4}Update Table", "Ενημέρωση πίνακα"),
    ("Change All", "Αλλαγή όλων"),
    ("Check Again", "Επανέλεγχος"),
    ("Check grammar with spelling", "Έλεγχος γραμματικής μαζί με την ορθογραφία"),
    ("Check spelling as you type", "Έλεγχος ορθογραφίας κατά την πληκτρολόγηση"),
    ("City", "Πόλη"),
    ("Compare…", "Σύγκριση…"),
    ("Compare Documents", "Σύγκριση εγγράφων"),
    ("Contents", "Περιεχόμενα"),
    ("Copy", "Αντιγραφή"),
    ("Create Source", "Δημιουργία προέλευσης"),
    ("Current list", "Τρέχουσα λίστα"),
    ("Custom Table of Contents…", "Προσαρμοσμένος πίνακας περιεχομένων…"),
    ("Cut", "Αποκοπή"),
    ("Delete All Comments in Document", "Διαγραφή όλων των σχολίων του εγγράφου"),
    ("Deleted", "Διαγράφηκε"),
    ("Deleted paragraph", "Διαγράφηκε παράγραφος"),
    ("Delete repeated word", "Διαγραφή επαναλαμβανόμενης λέξης"),
    ("Describe this picture", "Περιγράψτε αυτή την εικόνα"),
    ("Do not check spelling or grammar", "Να μη γίνεται έλεγχος ορθογραφίας ή γραμματικής"),
    ("Do Not Show in Table of Contents", "Να μην εμφανίζεται στον πίνακα περιεχομένων"),
    ("Dutch", "Ολλανδικά"),
    ("Edit…", "Επεξεργασία…"),
    ("Editor", "Επιμελητής"),
    ("Edit Source", "Επεξεργασία προέλευσης"),
    ("Endnote", "Σημείωση τέλους"),
    ("Endnote number", "Αριθμός σημείωσης τέλους"),
    ("English (United Kingdom)", "Αγγλικά (Ηνωμένο Βασίλειο)"),
    ("Entire caption", "Ολόκληρη η λεζάντα"),
    ("Errors", "Σφάλματα"),
    ("Exclude label from caption", "Εξαίρεση ετικέτας από τη λεζάντα"),
    ("Figure", "Εικόνα"),
    ("Filling in forms", "Συμπλήρωση φορμών"),
    ("First", "Όνομα"),
    ("Last", "Επώνυμο"),
    ("Footnote", "Υποσημείωση"),
    ("Footnote number", "Αριθμός υποσημείωσης"),
    ("For Everyone", "Για όλους"),
    ("Formatted", "Μορφοποιήθηκε"),
    ("For which item:", "Για ποιο στοιχείο:"),
    ("French", "Γαλλικά"),
    ("German", "Γερμανικά"),
    ("Go To", "Μετάβαση"),
    ("Grammar", "Γραμματική"),
    ("Greek", "Ελληνικά"),
    ("Heading", "Επικεφαλίδα"),
    ("Headings", "Επικεφαλίδες"),
    ("Heading text", "Κείμενο επικεφαλίδας"),
    ("Ignore All", "Παράβλεψη όλων"),
    ("Ignore Once", "Παράβλεψη μία φορά"),
    ("Initials", "Αρχικά"),
    ("Insert as hyperlink", "Εισαγωγή ως υπερ-σύνδεση"),
    ("Insert Bibliography", "Εισαγωγή βιβλιογραφίας"),
    ("Insert Citation", "Εισαγωγή παραπομπής"),
    ("Inserted", "Εισήχθη"),
    ("Inserted paragraph", "Εισήχθη παράγραφος"),
    ("Insert Hyperlink", "Εισαγωγή υπερ-σύνδεσης"),
    ("Insertions and Deletions", "Εισαγωγές και διαγραφές"),
    ("Insert reference to:", "Εισαγωγή αναφοράς σε:"),
    ("Insert Table of Authorities", "Εισαγωγή πίνακα παραπομπών"),
    ("Institution", "Ίδρυμα"),
    ("Issue", "Τεύχος"),
    ("Italian", "Ιταλικά"),
    ("Label changes with", "Επισήμανση αλλαγών με"),
    ("Level {}", "Επίπεδο {}"),
    ("Link to:", "Σύνδεση με:"),
    ("Long citation:", "Μεγάλη παραπομπή:"),
    ("Look Up", "Αναζήτηση"),
    ("Main entry:", "Κύρια καταχώρηση:"),
    ("Mark", "Σήμανση"),
    ("Mark All", "Σήμανση όλων"),
    ("Mark Citation", "Σήμανση παραπομπής"),
    ("Mark Index Entry", "Σήμανση καταχώρησης ευρετηρίου"),
    ("Mark selected text as:", "Σήμανση επιλεγμένου κειμένου ως:"),
    ("New…", "Δημιουργία…"),
    ("New label", "Νέα ετικέτα"),
    ("New Label…", "Νέα ετικέτα…"),
    ("Next Change", "Επόμενη αλλαγή"),
    ("Previous Change", "Προηγούμενη αλλαγή"),
    ("Next Endnote", "Επόμενη σημείωση τέλους"),
    ("Previous Endnote", "Προηγούμενη σημείωση τέλους"),
    ("Previous Footnote", "Προηγούμενη υποσημείωση"),
    ("No accessibility issues found. People with disabilities should not have difficulty reading this document.", "Δεν βρέθηκαν προβλήματα προσβασιμότητας. Τα άτομα με αναπηρίες δεν θα πρέπει να δυσκολευτούν να διαβάσουν αυτό το έγγραφο."),
    ("No changes (Read only)", "Χωρίς αλλαγές (Μόνο για ανάγνωση)"),
    ("No Markup", "Χωρίς σήμανση"),
    ("No results found.", "Δεν βρέθηκαν αποτελέσματα."),
    ("No sources yet.", "Δεν υπάρχουν ακόμα προελεύσεις."),
    ("No speech engine was found. Install espeak-ng to have documents read aloud.", "Δεν βρέθηκε μηχανή ομιλίας. Εγκαταστήστε το espeak-ng για να διαβάζονται τα έγγραφα φωναχτά."),
    ("No spelling dictionaries were found. Install Hunspell dictionaries (or LibreOffice) to check spelling.", "Δεν βρέθηκαν λεξικά ορθογραφίας. Εγκαταστήστε λεξικά Hunspell (ή το LibreOffice) για έλεγχο ορθογραφίας."),
    ("Notes can only be inserted in the main text.", "Οι σημειώσεις μπορούν να εισαχθούν μόνο στο κύριο κείμενο."),
    ("No thesaurus is installed for {}.", "Δεν υπάρχει εγκατεστημένος θησαυρός για: {}."),
    ("Nothing of this kind in the document.", "Δεν υπάρχει κάτι τέτοιο στο έγγραφο."),
    ("Only caption text", "Μόνο το κείμενο της λεζάντας"),
    ("Only label and number", "Μόνο ετικέτα και αριθμός"),
    ("Original", "Αρχικό"),
    ("Original document", "Αρχικό έγγραφο"),
    ("Revised document", "Αναθεωρημένο έγγραφο"),
    ("Paragraph formatted", "Μορφοποιήθηκε παράγραφος"),
    ("Password (optional):", "Κωδικός πρόσβασης (προαιρετικά):"),
    ("Reenter password:", "Πληκτρολογήστε ξανά τον κωδικό:"),
    ("Personalize your copy of RustyDocumentWriter", "Εξατομίκευση του αντιγράφου σας του RustyDocumentWriter"),
    ("Place in this document", "Θέση σε αυτό το έγγραφο"),
    ("Web page or file", "Ιστοσελίδα ή αρχείο"),
    ("Polish", "Πολωνικά"),
    ("Portuguese", "Πορτογαλικά"),
    ("Post", "Δημοσίευση"),
    ("Preview (APA):", "Προεπισκόπηση (APA):"),
    ("Publisher", "Εκδότης"),
    ("Read Aloud", "Ανάγνωση φωναχτά"),
    ("Reference type:", "Τύπος αναφοράς:"),
    ("Reject All Changes", "Απόρριψη όλων των αλλαγών"),
    ("Reject All Changes and Stop Tracking", "Απόρριψη όλων των αλλαγών και διακοπή παρακολούθησης"),
    ("Reject and Move to Next", "Απόρριψη και μετάβαση στην επόμενη"),
    ("Reject Change", "Απόρριψη αλλαγής"),
    ("Remove Link", "Κατάργηση σύνδεσης"),
    ("Remove Table of Contents", "Κατάργηση πίνακα περιεχομένων"),
    ("Report", "Αναφορά"),
    ("Restrict Editing", "Περιορισμός επεξεργασίας"),
    ("Restrict Editing…", "Περιορισμός επεξεργασίας…"),
    ("Stop Protection…", "Διακοπή προστασίας…"),
    ("Revisions", "Αναθεωρήσεις"),
    ("Right align page numbers", "Δεξιά στοίχιση αριθμών σελίδων"),
    ("Russian", "Ρωσικά"),
    ("Set", "Ορισμός"),
    ("Set Proofing Language…", "Ορισμός γλώσσας γλωσσικού ελέγχου…"),
    ("Short citation:", "Σύντομη παραπομπή:"),
    ("Show levels:", "Εμφάνιση επιπέδων:"),
    ("Show page numbers", "Εμφάνιση αριθμών σελίδων"),
    ("Source Manager", "Διαχείριση προελεύσεων"),
    ("Spanish", "Ισπανικά"),
    ("Spelling", "Ορθογραφία"),
    ("Spelling and grammar check complete. You're good to go!", "Ο έλεγχος ορθογραφίας και γραμματικής ολοκληρώθηκε. Όλα είναι εντάξει!"),
    ("Spelling dictionaries: {}", "Λεξικά ορθογραφίας: {}"),
    ("Recheck Document", "Επανέλεγχος εγγράφου"),
    ("Check the whole document again: words ignored with Ignore All are marked again, and the custom dictionary is reloaded", "Νέος έλεγχος όλου του εγγράφου: οι λέξεις που παραβλέψατε με «Παράβλεψη όλων» επισημαίνονται ξανά και το προσαρμοσμένο λεξικό φορτώνεται ξανά"),
    ("English (United States) and Greek are built in, so they work on every computer. Hunspell dictionaries you put in the dictionaries folder (or install on the system) are used first.", "Τα Αγγλικά (Ηνωμένες Πολιτείες) και τα Ελληνικά είναι ενσωματωμένα, οπότε λειτουργούν σε κάθε υπολογιστή. Τα λεξικά Hunspell που βάζετε στον φάκελο dictionaries (ή εγκαθιστάτε στο σύστημα) χρησιμοποιούνται πρώτα."),
    ("Custom dictionary (words you add, one per line; copy it to take them to another computer): {}", "Προσαρμοσμένο λεξικό (οι λέξεις που προσθέτετε, μία ανά γραμμή· αντιγράψτε το για να τις πάρετε σε άλλον υπολογιστή): {}"),
    ("The word couldn't be added to the custom dictionary ({}): {}", "Η λέξη δεν ήταν δυνατό να προστεθεί στο προσαρμοσμένο λεξικό ({}): {}"),
    ("Spelling & Grammar", "Ορθογραφία και γραμματική"),
    ("Stop\nReading", "Διακοπή\nανάγνωσης"),
    ("Style: {}", "Στυλ: {}"),
    ("Tab leader:", "Οδηγός στηλοθέτη:"),
    ("Table of Figures", "Πίνακας εικόνων"),
    ("Tag name", "Όνομα ετικέτας"),
    ("Text to display:", "Κείμενο για εμφάνιση:"),
    ("The document contains no tracked changes.", "Το έγγραφο δεν περιέχει παρακολουθούμενες αλλαγές."),
    ("The password is incorrect.", "Ο κωδικός πρόσβασης είναι λανθασμένος."),
    ("The passwords don't match.", "Οι κωδικοί πρόσβασης δεν ταιριάζουν."),
    ("This document has no footnotes or endnotes.", "Αυτό το έγγραφο δεν έχει υποσημειώσεις ή σημειώσεις τέλους."),
    ("This document is protected. Stop the protection (Review ▸ Protect) to make this change.", "Αυτό το έγγραφο είναι προστατευμένο. Διακόψτε την προστασία (Αναθεώρηση ▸ Προστασία) για να κάνετε αυτή την αλλαγή."),
    ("Tips", "Συμβουλές"),
    ("Warnings", "Προειδοποιήσεις"),
    ("Track Changes", "Παρακολούθηση αλλαγών"),
    ("Tracked changes", "Παρακολουθούμενες αλλαγές"),
    ("Turkish", "Τουρκικά"),
    ("Type of Source", "Τύπος προέλευσης"),
    ("Unprotect Document", "Κατάργηση προστασίας εγγράφου"),
    ("User name", "Όνομα χρήστη"),
    ("Volume", "Τόμος"),
    ("Works Cited", "Παραπομπές έργων"),
    ("Year", "Έτος"),
    ("Yes, Start Enforcing Protection", "Ναι, έναρξη επιβολής προστασίας"),
    ("Journal Article", "Άρθρο περιοδικού"),
    ("Article in a Periodical", "Άρθρο σε περιοδική έκδοση"),
    ("Conference Proceedings", "Πρακτικά συνεδρίου"),
    ("Web site", "Τοποθεσία Web"),
    ("Document From Web site", "Έγγραφο από τοποθεσία Web"),
    ("Miscellaneous", "Διάφορα"),
    ("Journal Name", "Όνομα περιοδικού"),
    ("Periodical Title", "Τίτλος περιοδικής έκδοσης"),
    ("Name of Web Page", "Όνομα ιστοσελίδας"),
    ("Cases", "Υποθέσεις"),
    ("Statutes", "Καταστατικά"),
    ("Other Authorities", "Άλλες αρχές"),
    ("Treatises", "Πραγματείες"),
    ("Regulations", "Κανονισμοί"),
    ("Constitutional Provisions", "Συνταγματικές διατάξεις"),
    ("Repeated word", "Επαναλαμβανόμενη λέξη"),
    ("Extra spaces", "Περιττά κενά"),
    ("Capitalize the first word of a sentence", "Κεφαλαίο το πρώτο γράμμα της πρότασης"),
    ("Missing alternative text", "Λείπει εναλλακτικό κείμενο"),
    ("Object not inline", "Αντικείμενο εκτός γραμμής"),
    ("Skipped heading level", "Παραλειπόμενο επίπεδο επικεφαλίδας"),
    ("Repeated blank characters", "Επαναλαμβανόμενοι κενοί χαρακτήρες"),
    ("Hard-to-read text contrast", "Δυσανάγνωστη αντίθεση κειμένου"),
    ("No header row specified", "Δεν έχει οριστεί γραμμή κεφαλίδας"),
    ("Document title missing", "Λείπει ο τίτλος του εγγράφου"),
    ("noun", "ουσιαστικό"),
    ("verb", "ρήμα"),
    ("adj", "επίθετο"),
    ("adv", "επίρρημα"),
    ("(none)", "(κανένα)"),
    ("(no suggestions)", "(καμία πρόταση)"),
    ("(automatic)", "(αυτόματο)"),
    ("Above/below", "Επάνω/κάτω"),
    ("Password:", "Κωδικός πρόσβασης:"),
    ("Title:", "Τίτλος:"),
    ("Label:", "Ετικέτα:"),
    ("Position:", "Θέση:"),
    ("Caption:", "Λεζάντα:"),
    ("caption text", "κείμενο λεζάντας"),
    ("Columns:", "Στήλες:"),
    ("Category:", "Κατηγορία:"),
    ("Subentry:", "Δευτερεύουσα καταχώρηση:"),
    ("Address:", "Διεύθυνση:"),
    // Objects & Arrange
    ("Add Category", "Προσθήκη κατηγορίας"),
    ("Add Series", "Προσθήκη σειράς"),
    ("Align Bottom", "Στοίχιση κάτω"),
    ("Align Center", "Στοίχιση στο κέντρο"),
    ("Align Left", "Στοίχιση αριστερά"),
    ("Align Middle", "Στοίχιση στη μέση"),
    ("Align Right", "Στοίχιση δεξιά"),
    ("Align Top", "Στοίχιση επάνω"),
    ("Align to Margin", "Στοίχιση στο περιθώριο"),
    ("Align to Page", "Στοίχιση στη σελίδα"),
    ("All Word Documents", "Όλα τα έγγραφα Word"),
    ("Ascending", "Αύξουσα"),
    ("Descending", "Φθίνουσα"),
    ("Top Left", "Επάνω αριστερά"),
    ("Top Center", "Επάνω στο κέντρο"),
    ("Top Right", "Επάνω δεξιά"),
    ("Middle Left", "Στη μέση αριστερά"),
    ("Middle Center", "Στη μέση στο κέντρο"),
    ("Middle Right", "Στη μέση δεξιά"),
    ("Bottom Left", "Κάτω αριστερά"),
    ("Bottom Center", "Κάτω στο κέντρο"),
    ("Bottom Right", "Κάτω δεξιά"),
    ("Bring Forward", "Μεταφορά προς τα εμπρός"),
    ("Bring to Front", "Μεταφορά σε πρώτο πλάνο"),
    ("Bring in Front of Text", "Μεταφορά μπροστά από το κείμενο"),
    ("Send Backward", "Μεταφορά προς τα πίσω"),
    ("Send to Back", "Μεταφορά στο παρασκήνιο"),
    ("Send Behind Text", "Μεταφορά πίσω από το κείμενο"),
    ("Category {}", "Κατηγορία {}"),
    ("Series {}", "Σειρά {}"),
    ("Column {}", "Στήλη {}"),
    ("Icon {}", "Εικονίδιο {}"),
    ("Chart title:", "Τίτλος γραφήματος:"),
    ("Chart Title", "Τίτλος γραφήματος"),
    ("Create New Building Block", "Δημιουργία νέου δομικού στοιχείου"),
    ("Ctrl+click two or more floating objects on the page to group them.", "Κάντε Ctrl+κλικ σε δύο ή περισσότερα αιωρούμενα αντικείμενα στη σελίδα για να τα ομαδοποιήσετε."),
    ("Delete a Quick Part", "Διαγραφή γρήγορου τμήματος"),
    ("Display (on its own line)", "Προβολή (σε δική της γραμμή)"),
    ("Document Property", "Ιδιότητα εγγράφου"),
    ("Double-click a name to rename it. Ctrl+click objects on the page to select several (for Group).", "Κάντε διπλό κλικ σε ένα όνομα για μετονομασία. Κάντε Ctrl+κλικ σε αντικείμενα στη σελίδα για να επιλέξετε πολλά (για ομαδοποίηση)."),
    ("Edit Footer", "Επεξεργασία υποσέλιδου"),
    ("Edit Header", "Επεξεργασία κεφαλίδας"),
    ("Remove Footer", "Κατάργηση υποσέλιδου"),
    ("Remove Header", "Κατάργηση κεφαλίδας"),
    ("Edit Text", "Επεξεργασία κειμένου"),
    ("Field", "Πεδίο"),
    ("Field…", "Πεδίο…"),
    ("Flip Horizontal", "Οριζόντια αναστροφή"),
    ("Flip Vertical", "Κατακόρυφη αναστροφή"),
    ("Rotate Left 90°", "Περιστροφή αριστερά 90°"),
    ("Rotate Right 90°", "Περιστροφή δεξιά 90°"),
    ("Format Painter (double-click to keep it on)", "Πινέλο μορφοποίησης (διπλό κλικ για να μείνει ενεργό)"),
    ("Full Screen", "Πλήρης οθόνη"),
    ("Screen Clipping", "Αποκοπή οθόνης"),
    ("Hide", "Απόκρυψη"),
    ("In Line with Text", "Εντός κειμένου"),
    ("With Text Wrapping", "Με αναδίπλωση κειμένου"),
    ("Insert New Equation", "Εισαγωγή νέας εξίσωσης"),
    ("LaTeX syntax:", "Σύνταξη LaTeX:"),
    ("Legend", "Υπόμνημα"),
    ("My list has a header row", "Η λίστα μου έχει γραμμή κεφαλίδων"),
    ("No screenshot tool was found (Spectacle, GNOME Screenshot, grim, scrot or ImageMagick).", "Δεν βρέθηκε εργαλείο στιγμιότυπων οθόνης (Spectacle, GNOME Screenshot, grim, scrot ή ImageMagick)."),
    ("Number", "Αριθμός"),
    ("Remove Category", "Κατάργηση κατηγορίας"),
    ("Remove Series", "Κατάργηση σειράς"),
    ("Sales", "Πωλήσεις"),
    ("Second", "Δεύτερο"),
    ("Third", "Τρίτο"),
    ("Save Selection to Quick Part Gallery…", "Αποθήκευση επιλογής στη συλλογή γρήγορων τμημάτων…"),
    ("Select a picture, shape, chart or text box first (click it on the page).", "Επιλέξτε πρώτα μια εικόνα, ένα σχήμα, ένα γράφημα ή ένα πλαίσιο κειμένου (κάντε κλικ επάνω του στη σελίδα)."),
    ("Selection", "Επιλογή"),
    ("Select the paragraphs (or put the cursor in the table) to sort.", "Επιλέξτε τις παραγράφους (ή τοποθετήστε τον δρομέα στον πίνακα) για ταξινόμηση."),
    ("Signature Setup", "Ρύθμιση υπογραφής"),
    ("Simple Text Box", "Απλό πλαίσιο κειμένου"),
    ("SmartArt Graphic", "Γραφικό SmartArt"),
    ("Sort by:", "Ταξινόμηση κατά:"),
    ("Sort Text", "Ταξινόμηση κειμένου"),
    ("Stacked", "Σωρευμένο"),
    ("Suggested signer:", "Προτεινόμενος υπογράφων:"),
    ("Suggested signer's e-mail:", "E-mail προτεινόμενου υπογράφοντος:"),
    ("Suggested signer's title:", "Τίτλος προτεινόμενου υπογράφοντος:"),
    ("Text from File…", "Κείμενο από αρχείο…"),
    ("Text (one item per line; indent for a level below):", "Κείμενο (ένα στοιχείο ανά γραμμή· εσοχή για ένα επίπεδο χαμηλότερα):"),
    ("There are no shapes or pictures in this document.", "Δεν υπάρχουν σχήματα ή εικόνες σε αυτό το έγγραφο."),
    ("The selected object isn't a group.", "Το επιλεγμένο αντικείμενο δεν είναι ομάδα."),
    ("Type your text here", "Πληκτρολογήστε το κείμενό σας εδώ"),
    ("Ungroup", "Κατάργηση ομαδοποίησης"),
    ("Type:", "Τύπος:"),
    ("Name:", "Όνομα:"),
    ("Square", "Τετράγωνο"),
    ("Through", "Διαμπερές"),
    ("Top and Bottom", "Επάνω και κάτω"),
    ("Behind Text", "Πίσω από το κείμενο"),
    ("In Front of Text", "Μπροστά από το κείμενο"),
    ("Bar", "Ράβδος"),
    ("Line", "Γραμμή"),
    ("Area", "Περιοχή"),
    ("Pie", "Πίτα"),
    ("Doughnut", "Ντόνατ"),
    ("Basic Block List", "Βασική λίστα μπλοκ"),
    ("Vertical Box List", "Κατακόρυφη λίστα πλαισίων"),
    ("Basic Process", "Βασική διαδικασία"),
    ("Basic Cycle", "Βασικός κύκλος"),
    ("Hierarchy", "Ιεραρχία"),
    ("Basic Pyramid", "Βασική πυραμίδα"),
    ("Arrows", "Βέλη"),
    ("Communication", "Επικοινωνία"),
    ("Weather & Nature", "Καιρός και φύση"),
    ("People & Faces", "Άνθρωποι και πρόσωπα"),
    ("Office & Tools", "Γραφείο και εργαλεία"),
    ("Transport", "Μεταφορές"),
    ("Number of pages", "Αριθμός σελίδων"),
    ("Today's date", "Σημερινή ημερομηνία"),
    ("Current time", "Τρέχουσα ώρα"),
    ("File name", "Όνομα αρχείου"),
    ("Subject", "Θέμα"),
    ("Number of words", "Αριθμός λέξεων"),
    ("Number of characters", "Αριθμός χαρακτήρων"),
    ("Keywords", "Λέξεις-κλειδιά"),
    ("Category", "Κατηγορία"),
    ("Status", "Κατάσταση"),
    ("Blank", "Κενό"),
    ("Blank (Three Columns)", "Κενό (τρεις στήλες)"),
    ("Accent Bar", "Γραμμή έμφασης"),
    ("Title and Date", "Τίτλος και ημερομηνία"),
    ("Area of Circle", "Εμβαδόν κύκλου"),
    ("Binomial Theorem", "Διωνυμικό θεώρημα"),
    ("Expansion of a Sum", "Ανάπτυγμα αθροίσματος"),
    ("Fourier Series", "Σειρά Fourier"),
    ("Pythagorean Theorem", "Πυθαγόρειο θεώρημα"),
    ("Quadratic Formula", "Τύπος δευτεροβάθμιας"),
    ("Taylor Expansion", "Ανάπτυγμα Taylor"),
    ("Trig Identity", "Τριγωνομετρική ταυτότητα"),
    ("Picture", "Εικόνα"),
    ("Text Box", "Πλαίσιο κειμένου"),
    ("Shape", "Σχήμα"),
    // View, Print and Mailings (batch 4)
    ("Read Mode", "Λειτουργία ανάγνωσης"),
    ("Print Layout", "Διάταξη εκτύπωσης"),
    ("Web Layout", "Διάταξη web"),
    ("Read the document with the ribbon out of the way", "Διαβάστε το έγγραφο χωρίς την κορδέλα"),
    ("See the document as a web page: the text wraps to the window", "Το έγγραφο ως ιστοσελίδα: το κείμενο αναδιπλώνεται στο παράθυρο"),
    ("Just the text: no headers, footers or margins", "Μόνο το κείμενο: χωρίς κεφαλίδες, υποσέλιδα ή περιθώρια"),
    ("Open a second window on this document", "Άνοιγμα δεύτερου παραθύρου για αυτό το έγγραφο"),
    ("Stack the open windows so you can see them all", "Τοποθέτηση των ανοιχτών παραθύρων το ένα κάτω από το άλλο"),
    ("See two parts of the document at once", "Δύο σημεία του εγγράφου ταυτόχρονα"),
    ("Remove Split", "Κατάργηση διαίρεσης"),
    ("Outlining", "Διάρθρωση"),
    ("Outline Tools", "Εργαλεία διάρθρωσης"),
    ("Promote to Heading 1", "Προβιβασμός σε Επικεφαλίδα 1"),
    ("Promote", "Προβιβασμός"),
    ("Demote", "Υποβιβασμός"),
    ("Demote to Body Text", "Υποβιβασμός σε σώμα κειμένου"),
    ("Body Text", "Σώμα κειμένου"),
    ("▲ Move Up", "▲ Μετακίνηση επάνω"),
    ("▼ Move Down", "▼ Μετακίνηση κάτω"),
    ("＋ Expand", "＋ Ανάπτυξη"),
    ("－ Collapse", "－ Σύμπτυξη"),
    ("Show Level:", "Εμφάνιση επιπέδου:"),
    ("All Levels", "Όλα τα επίπεδα"),
    ("Show First Line Only", "Εμφάνιση μόνο της πρώτης γραμμής"),
    ("Close\nOutline View", "Κλείσιμο
προβολής διάρθρωσης"),
    ("Tools", "Εργαλεία"),
    ("Edit Document", "Επεξεργασία εγγράφου"),
    ("Column Width", "Πλάτος στήλης"),
    ("Narrow", "Στενό"),
    ("Wide", "Φαρδύ"),
    ("Page Color", "Χρώμα σελίδας"),
    ("Sepia", "Σέπια"),
    ("Inverse", "Αντεστραμμένο"),
    ("Column Layout", "Διάταξη στηλών"),
    ("Paper Layout", "Διάταξη χαρτιού"),
    ("✕ Exit Read Mode", "✕ Έξοδος από την ανάγνωση"),
    ("Screen {} of {}", "Οθόνη {} από {}"),
    ("Printer", "Εκτυπωτής"),
    ("Settings", "Ρυθμίσεις"),
    ("Print All Pages", "Εκτύπωση όλων των σελίδων"),
    ("Print Current Page", "Εκτύπωση τρέχουσας σελίδας"),
    ("Custom Print", "Προσαρμοσμένη εκτύπωση"),
    ("Print One Sided", "Εκτύπωση μίας όψης"),
    ("Print on Both Sides (flip on long edge)", "Εκτύπωση και στις δύο όψεις (αναστροφή στη μεγάλη πλευρά)"),
    ("Print on Both Sides (flip on short edge)", "Εκτύπωση και στις δύο όψεις (αναστροφή στη μικρή πλευρά)"),
    ("Collated", "Με σελιδοποίηση"),
    ("Uncollated", "Χωρίς σελιδοποίηση"),
    ("1 Page Per Sheet", "1 σελίδα ανά φύλλο"),
    ("{} Pages Per Sheet", "{} σελίδες ανά φύλλο"),
    ("Save as PDF", "Αποθήκευση ως PDF"),
    ("Refresh printers", "Ανανέωση εκτυπωτών"),
    ("No printers found. Add one in your system's printer settings, or save as PDF.", "Δεν βρέθηκαν εκτυπωτές. Προσθέστε έναν από τις ρυθμίσεις εκτυπωτών του συστήματος ή αποθηκεύστε ως PDF."),
    ("Page Setup (Layout tab)", "Διαμόρφωση σελίδας (καρτέλα Διάταξη)"),
    ("Printing “{}”…", "Εκτύπωση «{}»…"),
    ("Couldn't print", "Δεν ήταν δυνατή η εκτύπωση"),
    ("Copies:", "Αντίγραφα:"),
    ("Pages:", "Σελίδες:"),
    ("e.g. 1-3, 5", "π.χ. 1-3, 5"),
    ("{} (default)", "{} (προεπιλογή)"),
    ("{} of {}", "{} από {}"),
    ("Letters", "Επιστολές"),
    ("E-mail Messages", "Μηνύματα ηλεκτρονικού ταχυδρομείου"),
    ("Envelopes…", "Φάκελοι…"),
    ("Labels…", "Ετικέτες…"),
    ("Directory", "Κατάλογος"),
    ("Normal Word Document", "Κανονικό έγγραφο Word"),
    ("Type a New List…", "Πληκτρολόγηση νέας λίστας…"),
    ("Use an Existing List…", "Χρήση υπάρχουσας λίστας…"),
    ("Ask…", "Ερώτηση…"),
    ("Fill-in…", "Συμπλήρωση…"),
    ("If…Then…Else…", "Εάν…Τότε…Αλλιώς…"),
    ("Merge Record #", "Αρ. εγγραφής συγχώνευσης"),
    ("Merge Sequence #", "Αρ. ακολουθίας συγχώνευσης"),
    ("Next Record", "Επόμενη εγγραφή"),
    ("Next Record If…", "Επόμενη εγγραφή εάν…"),
    ("Set Bookmark…", "Ορισμός σελιδοδείκτη…"),
    ("Skip Record If…", "Παράλειψη εγγραφής εάν…"),
    ("First Record", "Πρώτη εγγραφή"),
    ("Previous Record", "Προηγούμενη εγγραφή"),
    ("Last Record", "Τελευταία εγγραφή"),
    ("Find Recipient", "Εύρεση παραλήπτη"),
    ("Check for Errors", "Έλεγχος για σφάλματα"),
    ("Edit Individual Documents…", "Επεξεργασία μεμονωμένων εγγράφων…"),
    ("Print Documents…", "Εκτύπωση εγγράφων…"),
    ("Save as Separate Files…", "Αποθήκευση ως ξεχωριστά αρχεία…"),
    ("Save E-mail Messages (.eml)…", "Αποθήκευση μηνυμάτων e-mail (.eml)…"),
    ("Select Recipients", "Επιλογή παραληπτών"),
    ("Choose who gets the documents first: Mailings ▸ Select Recipients.", "Επιλέξτε πρώτα τους παραλήπτες: Στοιχεία αλληλογραφίας ▸ Επιλογή παραληπτών."),
    ("Couldn't open a new window", "Δεν ήταν δυνατό το άνοιγμα νέου παραθύρου"),
    ("Couldn't read the list", "Δεν ήταν δυνατή η ανάγνωση της λίστας"),
    ("Couldn't save the list", "Δεν ήταν δυνατή η αποθήκευση της λίστας"),
    ("Recipient lists", "Λίστες παραληπτών"),
    ("Recipients", "Παραλήπτες"),
    ("There's no label sheet in this document. Start one with Start Mail Merge ▸ Labels.", "Δεν υπάρχει φύλλο ετικετών σε αυτό το έγγραφο. Ξεκινήστε ένα με Έναρξη συγχώνευσης αλληλογραφίας ▸ Ετικέτες."),
    ("No mail merge errors were found ({} recipients).", "Δεν βρέθηκαν σφάλματα συγχώνευσης ({} παραλήπτες)."),
    ("Finish & Merge", "Ολοκλήρωση & συγχώνευση"),
    ("No recipients are selected.", "Δεν έχουν επιλεγεί παραλήπτες."),
    ("Envelope", "Φάκελος"),
    ("Letter {}", "Επιστολή {}"),
    ("{} files were saved in {}.", "Αποθηκεύτηκαν {} αρχεία στο {}."),
    ("Delivery address:", "Διεύθυνση παραλήπτη:"),
    ("Return address:", "Διεύθυνση αποστολέα:"),
    ("Omit", "Παράλειψη"),
    ("Envelope size:", "Μέγεθος φακέλου:"),
    ("Delivery font size:", "Μέγεθος γραμματοσειράς παραλήπτη:"),
    ("Return font size:", "Μέγεθος γραμματοσειράς αποστολέα:"),
    ("Add to Document", "Προσθήκη στο έγγραφο"),
    ("{} × {} labels, {} × {} mm", "{} × {} ετικέτες, {} × {} mm"),
    ("Full page of the same label", "Πλήρης σελίδα με την ίδια ετικέτα"),
    ("Single label", "Μία ετικέτα"),
    ("Row:", "Γραμμή:"),
    ("Column:", "Στήλη:"),
    ("New Document", "Νέο έγγραφο"),
    ("New Address List", "Νέα λίστα διευθύνσεων"),
    ("Type recipient information in the table. Click a heading to rename it.", "Πληκτρολογήστε τα στοιχεία των παραληπτών στον πίνακα. Κάντε κλικ σε μια επικεφαλίδα για να τη μετονομάσετε."),
    ("Delete Column", "Διαγραφή στήλης"),
    ("Delete Entry", "Διαγραφή καταχώρησης"),
    ("New Entry", "Νέα καταχώρηση"),
    ("Add Column", "Προσθήκη στήλης"),
    ("Field {}", "Πεδίο {}"),
    ("Save and Use…", "Αποθήκευση και χρήση…"),
    ("Mail Merge Recipients", "Παραλήπτες συγχώνευσης αλληλογραφίας"),
    ("This is the list of recipients that will be used in your merge. Clear a box to leave someone out.", "Αυτή είναι η λίστα παραληπτών της συγχώνευσης. Καταργήστε την επιλογή ενός πλαισίου για να εξαιρέσετε κάποιον."),
    ("Data source: {}", "Προέλευση δεδομένων: {}"),
    ("Filter:", "Φίλτρο:"),
    ("show entries containing…", "εμφάνιση καταχωρήσεων που περιέχουν…"),
    ("Select All", "Επιλογή όλων"),
    ("Clear All", "Απαλοιφή όλων"),
    ("{} of {} recipients selected", "Επιλέχθηκαν {} από {} παραλήπτες"),
    ("Edit List…", "Επεξεργασία λίστας…"),
    ("Insert Address Block", "Εισαγωγή μπλοκ διεύθυνσης"),
    ("Insert recipient's name in this format:", "Εισαγωγή του ονόματος του παραλήπτη σε αυτή τη μορφή:"),
    ("Insert company name", "Εισαγωγή επωνυμίας εταιρείας"),
    ("Insert country or region in the address", "Εισαγωγή χώρας ή περιοχής στη διεύθυνση"),
    ("(select recipients to see a preview)", "(επιλέξτε παραλήπτες για προεπισκόπηση)"),
    ("Match Fields…", "Αντιστοίχιση πεδίων…"),
    ("Insert Greeting Line", "Εισαγωγή γραμμής χαιρετισμού"),
    ("Greeting line format:", "Μορφή γραμμής χαιρετισμού:"),
    ("Greeting line for invalid recipient names:", "Γραμμή χαιρετισμού για μη έγκυρα ονόματα παραληπτών:"),
    ("Dear", "Αγαπητέ/ή"),
    ("To", "Προς"),
    ("Dear Sir or Madam,", "Αξιότιμε κύριε/κυρία,"),
    ("To Whom It May Concern:", "Προς κάθε ενδιαφερόμενο:"),
    ("Insert Word Field: Ask", "Εισαγωγή πεδίου Word: Ερώτηση"),
    ("Insert Word Field: Fill-in", "Εισαγωγή πεδίου Word: Συμπλήρωση"),
    ("Insert Word Field: IF", "Εισαγωγή πεδίου Word: Εάν"),
    ("Insert Word Field: Next Record If", "Εισαγωγή πεδίου Word: Επόμενη εγγραφή εάν"),
    ("Insert Word Field: Set", "Εισαγωγή πεδίου Word: Ορισμός"),
    ("Insert Word Field: Skip Record If", "Εισαγωγή πεδίου Word: Παράλειψη εγγραφής εάν"),
    ("Bookmark:", "Σελιδοδείκτης:"),
    ("Prompt:", "Ερώτηση:"),
    ("Value:", "Τιμή:"),
    ("Default text:", "Προεπιλεγμένο κείμενο:"),
    ("Type a bookmark name.", "Πληκτρολογήστε όνομα σελιδοδείκτη."),
    ("Field name:", "Όνομα πεδίου:"),
    ("Comparison:", "Σύγκριση:"),
    ("Compare to:", "Σύγκριση με:"),
    ("Insert this text:", "Εισαγωγή αυτού του κειμένου:"),
    ("Otherwise insert this text:", "Διαφορετικά εισαγωγή αυτού του κειμένου:"),
    ("Select recipients first to choose a field.", "Επιλέξτε πρώτα παραλήπτες για να διαλέξετε πεδίο."),
    ("Equal to", "Ίσο με"),
    ("Not equal to", "Διάφορο του"),
    ("Less than", "Μικρότερο από"),
    ("Greater than", "Μεγαλύτερο από"),
    ("Less than or equal", "Μικρότερο ή ίσο"),
    ("Greater than or equal", "Μεγαλύτερο ή ίσο"),
    ("Address Block and Greeting Line use these fields. Pick the column of your list that holds each one.", "Το μπλοκ διεύθυνσης και η γραμμή χαιρετισμού χρησιμοποιούν αυτά τα πεδία. Επιλέξτε τη στήλη της λίστας σας που περιέχει το καθένα."),
    ("(not matched)", "(χωρίς αντιστοίχιση)"),
    ("Find Entry", "Εύρεση καταχώρησης"),
    ("Find:", "Εύρεση:"),
    ("All fields", "Όλα τα πεδία"),
    ("This field:", "Αυτό το πεδίο:"),
    ("No matching recipient was found.", "Δεν βρέθηκε παραλήπτης που να ταιριάζει."),
    ("Merge to New Document", "Συγχώνευση σε νέο έγγραφο"),
    ("Merge to Printer", "Συγχώνευση σε εκτυπωτή"),
    ("Merge to Separate Files", "Συγχώνευση σε ξεχωριστά αρχεία"),
    ("Merge to E-mail Files", "Συγχώνευση σε αρχεία e-mail"),
    ("Merge records", "Συγχώνευση εγγραφών"),
    ("All ({})", "Όλες ({})"),
    ("Current record", "Τρέχουσα εγγραφή"),
    ("From:", "Από:"),
    ("To:", "Έως:"),
    ("Name files after:", "Ονομασία αρχείων από:"),
    ("(numbered)", "(αρίθμηση)"),
    ("Word documents (.docx)", "Έγγραφα Word (.docx)"),
    ("Subject line:", "Θέμα:"),
    ("Each message is saved as an .eml file that your e-mail program can open and send.", "Κάθε μήνυμα αποθηκεύεται ως αρχείο .eml που μπορεί να ανοίξει και να στείλει το πρόγραμμα e-mail σας."),
    ("You're previewing merged results. Turn off Preview Results (Mailings tab) to edit the document.", "Βλέπετε προεπισκόπηση των αποτελεσμάτων συγχώνευσης. Απενεργοποιήστε την Προεπισκόπηση αποτελεσμάτων (καρτέλα Στοιχεία αλληλογραφίας) για να επεξεργαστείτε το έγγραφο."),
    ("Unique Identifier", "Μοναδικό αναγνωριστικό"),
    ("Courtesy Title", "Τίτλος προσφώνησης"),
    ("First Name", "Όνομα"),
    ("Middle Name", "Μεσαίο όνομα"),
    ("Last Name", "Επώνυμο"),
    ("Suffix", "Επίθημα"),
    ("Nickname", "Υποκοριστικό"),
    ("Job Title", "Θέση εργασίας"),
    ("Company", "Εταιρεία"),
    ("Address 1", "Διεύθυνση 1"),
    ("Address 2", "Διεύθυνση 2"),
    ("State", "Νομός"),
    ("Postal Code", "Ταχυδρομικός κώδικας"),
    ("Country or Region", "Χώρα ή περιοχή"),
    ("Business Phone", "Τηλέφωνο εργασίας"),
    ("Business Fax", "Φαξ εργασίας"),
    ("Home Phone", "Τηλέφωνο οικίας"),
    ("Home Fax", "Φαξ οικίας"),
    ("E-mail Address", "Διεύθυνση ηλεκτρονικού ταχυδρομείου"),
    ("Web Page", "Ιστοσελίδα"),
    ("Spouse/Partner First Name", "Όνομα συζύγου/συντρόφου"),
    ("Spouse/Partner Last Name", "Επώνυμο συζύγου/συντρόφου"),
    // AutoSave and AutoRecover
    ("AutoSave is off. Turn it on to save your changes to the file automatically, a few seconds after you stop typing.", "Η αυτόματη αποθήκευση είναι απενεργοποιημένη. Ενεργοποιήστε την για να αποθηκεύονται οι αλλαγές σας στο αρχείο αυτόματα, λίγα δευτερόλεπτα αφού σταματήσετε να πληκτρολογείτε."),
    ("AutoSave is on: changes are saved to “{}” automatically.", "Η αυτόματη αποθήκευση είναι ενεργή: οι αλλαγές αποθηκεύονται αυτόματα στο «{}»."),
    ("AutoSave is on: save the document once (Ctrl+S) and it is saved automatically from then on.", "Η αυτόματη αποθήκευση είναι ενεργή: αποθηκεύστε το έγγραφο μία φορά (Ctrl+S) και από εκεί και πέρα θα αποθηκεύεται αυτόματα."),
    ("AutoSave: save changes to the document's file automatically (also the switch in the title bar)", "Αυτόματη αποθήκευση: αυτόματη αποθήκευση των αλλαγών στο αρχείο του εγγράφου (και με τον διακόπτη στη γραμμή τίτλου)"),
    ("Save AutoRecover information every", "Αποθήκευση πληροφοριών αυτόματης ανάκτησης κάθε"),
    ("Never", "Ποτέ"),
    ("{} min", "{} λεπτά"),
    ("While a document has unsaved changes, a copy is kept in {} (on this computer only). If RustyDocumentWriter closes unexpectedly, the next start offers it back.", "Όσο ένα έγγραφο έχει μη αποθηκευμένες αλλαγές, ένα αντίγραφό του διατηρείται στο {} (μόνο σε αυτόν τον υπολογιστή). Αν το RustyDocumentWriter κλείσει απροσδόκητα, θα σας το προσφέρει ξανά στην επόμενη εκκίνηση."),
    ("The last AutoRecover copy couldn't be written: {}", "Δεν ήταν δυνατή η εγγραφή του τελευταίου αντιγράφου αυτόματης ανάκτησης: {}"),
    ("The recovered document is no longer there.", "Το ανακτημένο έγγραφο δεν υπάρχει πια."),
    ("(Recovered)", "(Ανακτημένο)"),
    ("Document Recovery", "Ανάκτηση εγγράφων"),
    ("RustyDocumentWriter closed before these documents were saved. Their latest changes were kept:", "Το RustyDocumentWriter έκλεισε πριν αποθηκευτούν αυτά τα έγγραφα. Οι τελευταίες αλλαγές τους διατηρήθηκαν:"),
    ("From: {}", "Από: {}"),
    ("Never saved", "Δεν αποθηκεύτηκε ποτέ"),
    ("Recovered copy saved {}", "Το ανακτημένο αντίγραφο αποθηκεύτηκε {}"),
    ("just now", "μόλις τώρα"),
    ("{} min ago", "πριν από {} λεπτά"),
    ("{} h ago", "πριν από {} ώρες"),
    ("{} day(s) ago", "πριν από {} ημέρα(ες)"),
    ("Delete this recovered document? Its changes will be lost.", "Να διαγραφεί αυτό το ανακτημένο έγγραφο; Οι αλλαγές του θα χαθούν."),
    ("Documents you don't open or delete now are offered again the next time RustyDocumentWriter starts.", "Όσα έγγραφα δεν ανοίξετε ή δεν διαγράψετε τώρα θα σας προταθούν ξανά στην επόμενη εκκίνηση του RustyDocumentWriter."),
    ("Decide later", "Απόφαση αργότερα"),
    // Inspect Document
    ("Inspect Document", "Έλεγχος εγγράφου"),
    ("Before sharing this file, check it for comments, tracked changes, author names, hidden text, picture locations and other information you may not want others to see.", "Πριν μοιραστείτε αυτό το αρχείο, ελέγξτε το για σχόλια, παρακολουθούμενες αλλαγές, ονόματα συντακτών, κρυφό κείμενο, τοποθεσίες φωτογραφιών και άλλες πληροφορίες που ίσως δεν θέλετε να δουν άλλοι."),
    ("Check for Issues…", "Έλεγχος για προβλήματα…"),
    ("Document Inspector", "Επιθεώρηση εγγράφου"),
    ("To check the document for the selected content, click Inspect.", "Για να ελέγξετε το έγγραφο για το επιλεγμένο περιεχόμενο, κάντε κλικ στο «Έλεγχος»."),
    ("Inspect", "Έλεγχος"),
    ("Review the inspection results.", "Εξετάστε τα αποτελέσματα του ελέγχου."),
    ("All items were removed.", "Όλα τα στοιχεία καταργήθηκαν."),
    ("No items were found.", "Δεν βρέθηκαν στοιχεία."),
    ("Remove All", "Κατάργηση όλων"),
    ("Removed items can't be brought back with Undo. If you change your mind, close the document without saving it.", "Τα στοιχεία που καταργούνται δεν επανέρχονται με την Αναίρεση. Αν αλλάξετε γνώμη, κλείστε το έγγραφο χωρίς να το αποθηκεύσετε."),
    ("Reinspect", "Επανέλεγχος"),
    // Privacy
    ("Privacy", "Απόρρητο"),
    ("Remember recently opened documents (the Recent list under File ▸ Home and Open)", "Απομνημόνευση των εγγράφων που ανοίξατε πρόσφατα (η λίστα «Πρόσφατα» στο Αρχείο ▸ Αρχική και Άνοιγμα)"),
    ("When this is off, RustyDocumentWriter keeps no list of the documents you open, and turning it off clears the list it already has.", "Όταν είναι απενεργοποιημένο, το RustyDocumentWriter δεν κρατά λίστα με τα έγγραφα που ανοίγετε, και η απενεργοποίησή του διαγράφει τη λίστα που ήδη υπάρχει."),
    ("Recently opened documents aren't remembered (File ▸ Options ▸ Privacy).", "Τα έγγραφα που ανοίξατε πρόσφατα δεν απομνημονεύονται (Αρχείο ▸ Επιλογές ▸ Απόρρητο)."),
    ("AutoSave is on: removed items are saved to the file when you close the Document Inspector, and Undo can't bring them back. To keep the original, use File ▸ Save As first.", "Η αυτόματη αποθήκευση είναι ενεργή: τα στοιχεία που καταργούνται αποθηκεύονται στο αρχείο μόλις κλείσετε την Επιθεώρηση εγγράφου και δεν επανέρχονται με την Αναίρεση. Για να κρατήσετε το πρωτότυπο, χρησιμοποιήστε πρώτα Αρχείο ▸ Αποθήκευση ως."),
    ("Couldn't remove the items", "Δεν ήταν δυνατή η κατάργηση των στοιχείων"),
    // Inspect Document report (rusty_document_writer::inspect)
    ("Comments and tracked changes", "Σχόλια και παρακολουθούμενες αλλαγές"),
    ("Document properties and personal information", "Ιδιότητες εγγράφου και προσωπικές πληροφορίες"),
    ("Custom XML data", "Προσαρμοσμένα δεδομένα XML"),
    ("Hidden text", "Κρυφό κείμενο"),
    ("Picture metadata", "Μεταδεδομένα εικόνων"),
    ("Inspects the document for comments, tracked changes and the names of the people who made them. Removing accepts all tracked changes.", "Ελέγχει το έγγραφο για σχόλια, παρακολουθούμενες αλλαγές και τα ονόματα των ατόμων που τα έκαναν. Η κατάργηση αποδέχεται όλες τις παρακολουθούμενες αλλαγές."),
    ("Inspects for hidden metadata or personal information saved with the document: author, company, revision ids, and paths to files on your computer.", "Ελέγχει για κρυφά μεταδεδομένα ή προσωπικές πληροφορίες που αποθηκεύτηκαν με το έγγραφο: συντάκτη, εταιρεία, αναγνωριστικά αναθεώρησης και διαδρομές προς αρχεία του υπολογιστή σας."),
    ("Inspects for custom XML data and document variables stored with this document.", "Ελέγχει για προσαρμοσμένα δεδομένα XML και μεταβλητές εγγράφου που είναι αποθηκευμένα με αυτό το έγγραφο."),
    ("Inspects the document for text that has been formatted as hidden.", "Ελέγχει το έγγραφο για κείμενο που έχει μορφοποιηθεί ως κρυφό."),
    ("Inspects pictures for camera details, GPS location and other metadata saved inside them.", "Ελέγχει τις εικόνες για στοιχεία φωτογραφικής μηχανής, τοποθεσία GPS και άλλα μεταδεδομένα που είναι αποθηκευμένα μέσα τους."),
    ("Inspects the document for macros (VBA code).", "Ελέγχει το έγγραφο για μακροεντολές (κώδικα VBA)."),
    ("{} comment(s) by {}", "{} σχόλιο(α) από: {}"),
    ("{} tracked change(s) by {}", "{} παρακολουθούμενη(ες) αλλαγή(ές) από: {}"),
    ("List of people who edited the document: {}", "Λίστα ατόμων που επεξεργάστηκαν το έγγραφο: {}"),
    ("Author: {}", "Συντάκτης: {}"),
    ("Last modified by: {}", "Τελευταία τροποποίηση από: {}"),
    ("Title: {}", "Τίτλος: {}"),
    ("Subject: {}", "Θέμα: {}"),
    ("Tags: {}", "Ετικέτες: {}"),
    ("Comments: {}", "Σχόλια: {}"),
    ("Category: {}", "Κατηγορία: {}"),
    ("Status: {}", "Κατάσταση: {}"),
    ("Last printed: {}", "Τελευταία εκτύπωση: {}"),
    ("Company: {}", "Εταιρεία: {}"),
    ("Manager: {}", "Διευθυντής: {}"),
    ("Hyperlink base: {}", "Βάση υπερ-σύνδεσης: {}"),
    ("Custom properties: {}", "Προσαρμοσμένες ιδιότητες: {}"),
    ("Revision ids that link this document to earlier versions (in {} part(s))", "Αναγνωριστικά αναθεώρησης που συνδέουν το έγγραφο με προηγούμενες εκδόσεις (σε {} τμήμα(τα))"),
    ("Template path: {}", "Διαδρομή προτύπου: {}"),
    ("Mail merge data source: {}", "Προέλευση δεδομένων συγχώνευσης αλληλογραφίας: {}"),
    ("{} custom XML part(s)", "{} προσαρμοσμένο(α) τμήμα(τα) XML"),
    ("Document variables: {}", "Μεταβλητές εγγράφου: {}"),
    ("{} piece(s) of hidden text: “{}{}”", "{} τμήμα(τα) κρυφού κειμένου: «{}{}»"),
    ("Picture {}: {}", "Εικόνα {}: {}"),
    ("camera ({})", "φωτογραφική μηχανή ({})"),
    ("GPS location", "τοποθεσία GPS"),
    ("EXIF data", "δεδομένα EXIF"),
    ("XMP data", "δεδομένα XMP"),
    ("IPTC data", "δεδομένα IPTC"),
    ("comment", "σχόλιο"),
    ("other metadata", "άλλα μεταδεδομένα"),
    ("text data", "δεδομένα κειμένου"),
    ("date", "ημερομηνία"),
    ("The document contains macros (VBA project)", "Το έγγραφο περιέχει μακροεντολές (έργο VBA)"),
    // WordArt Transform (layout::warp::PRESETS).
    ("Transform", "Μετασχηματισμός"),
    ("No Transform", "Χωρίς μετασχηματισμό"),
    ("Follow Path", "Ακολουθία διαδρομής"),
    ("Warp", "Στρέβλωση"),
    ("Arch", "Αψίδα"),
    ("Arch: Down", "Αψίδα: Κάτω"),
    ("Circle", "Κύκλος"),
    ("Stop", "Στοπ"),
    ("Triangle: Up", "Τρίγωνο: Επάνω"),
    ("Triangle: Down", "Τρίγωνο: Κάτω"),
    ("Chevron: Up", "Σιρίτι: Επάνω"),
    ("Chevron: Down", "Σιρίτι: Κάτω"),
    ("Arch: Up (Pour)", "Αψίδα: Επάνω (Γέμισμα)"),
    ("Arch: Down (Pour)", "Αψίδα: Κάτω (Γέμισμα)"),
    ("Circle (Pour)", "Κύκλος (Γέμισμα)"),
    ("Curve: Up", "Καμπύλη: Επάνω"),
    ("Curve: Down", "Καμπύλη: Κάτω"),
    ("Can: Up", "Κύλινδρος: Επάνω"),
    ("Can: Down", "Κύλινδρος: Κάτω"),
    ("Wave: Down", "Κύμα: Κάτω"),
    ("Wave: Up", "Κύμα: Επάνω"),
    ("Double Wave: Down", "Διπλό κύμα: Κάτω"),
    ("Double Wave: Up", "Διπλό κύμα: Επάνω"),
    ("Inflate", "Διόγκωση"),
    ("Deflate", "Συρρίκνωση"),
    ("Inflate: Bottom", "Διόγκωση: Κάτω"),
    ("Deflate: Bottom", "Συρρίκνωση: Κάτω"),
    ("Inflate: Top", "Διόγκωση: Επάνω"),
    ("Deflate: Top", "Συρρίκνωση: Επάνω"),
    ("Deflate: Inflate", "Συρρίκνωση: Διόγκωση"),
    ("Fade: Right", "Σβήσιμο: Δεξιά"),
    ("Fade: Left", "Σβήσιμο: Αριστερά"),
    ("Fade: Up", "Σβήσιμο: Επάνω"),
    ("Fade: Down", "Σβήσιμο: Κάτω"),
    ("Slant: Up", "Κλίση: Επάνω"),
    ("Slant: Down", "Κλίση: Κάτω"),
    ("Cascade: Up", "Κλιμάκωση: Επάνω"),
    ("Cascade: Down", "Κλιμάκωση: Κάτω"),
    // Library and system messages (tr_msg), default document names.
    ("Document1", "Έγγραφο1"),
    ("Compare Result", "Αποτέλεσμα σύγκρισης"),
    ("Cannot read {}: {}", "Δεν είναι δυνατή η ανάγνωση του {}: {}"),
    ("Cannot open {}: {}", "Δεν είναι δυνατό το άνοιγμα του {}: {}"),
    ("Cannot create {}: {}", "Δεν είναι δυνατή η δημιουργία του {}: {}"),
    ("PDF export failed: {}", "Η εξαγωγή PDF απέτυχε: {}"),
    ("Not a valid DOCX (zip) file: {}", "Δεν είναι έγκυρο αρχείο DOCX (zip): {}"),
    ("Not a readable Excel workbook: {}", "Δεν είναι αναγνώσιμο βιβλίο εργασίας του Excel: {}"),
    ("Cannot start LibreOffice ({}): {}", "Δεν είναι δυνατή η εκκίνηση του LibreOffice ({}): {}"),
    ("LibreOffice could not convert {} ({}; exit status {}).", "Το LibreOffice δεν μπόρεσε να μετατρέψει το {} ({}· κωδικός εξόδου {})."),
    ("“{}” isn't a page number", "Το «{}» δεν είναι αριθμός σελίδας"),
    ("There's no page {} (the document has {})", "Δεν υπάρχει σελίδα {} (το έγγραφο έχει {})"),
    ("The recipient list has no field “{}”.", "Η λίστα παραληπτών δεν έχει πεδίο «{}»."),
    ("The print command failed ({})", "Η εντολή εκτύπωσης απέτυχε ({})"),
    ("Missing or invalid main document part '{}'", "Το κύριο τμήμα του εγγράφου «{}» λείπει ή δεν είναι έγκυρο"),
    ("{} is a {}, not a Word document.", "Το {} είναι {}, όχι έγγραφο του Word."),
    ("{} (os error {})", "{} (σφάλμα συστήματος {})"),
    ("styles part missing or invalid", "Το τμήμα των στυλ λείπει ή δεν είναι έγκυρο"),
    ("This document is password-protected. Remove the password in Word (File ▸ Info ▸ Protect Document) and open it again.", "Αυτό το έγγραφο προστατεύεται με κωδικό πρόσβασης. Καταργήστε τον κωδικό στο Word (Αρχείο ▸ Πληροφορίες ▸ Προστασία εγγράφου) και ανοίξτε το ξανά."),
    ("LibreOffice took more than two minutes and was stopped.", "Το LibreOffice χρειάστηκε περισσότερο από δύο λεπτά και σταμάτησε."),
    ("The list is empty: the first row should name the fields (First Name, Last Name…).", "Η λίστα είναι κενή: η πρώτη γραμμή πρέπει να ονομάζει τα πεδία (Όνομα, Επώνυμο…)."),
    ("That document has no table to take the recipients from.", "Αυτό το έγγραφο δεν έχει πίνακα από τον οποίο να ληφθούν οι παραλήπτες."),
    ("Type the pages to print, such as 1-3, 5", "Πληκτρολογήστε τις σελίδες προς εκτύπωση, π.χ. 1-3, 5"),
    ("No such file or directory", "Δεν υπάρχει τέτοιο αρχείο ή φάκελος"),
    ("Permission denied", "Δεν επιτρέπεται η πρόσβαση"),
    ("Is a directory", "Είναι φάκελος"),
    ("Not a directory", "Δεν είναι φάκελος"),
    ("File exists", "Το αρχείο υπάρχει ήδη"),
    ("No space left on device", "Δεν υπάρχει ελεύθερος χώρος στη συσκευή"),
    ("Read-only file system", "Σύστημα αρχείων μόνο για ανάγνωση"),
    ("Disk quota exceeded", "Υπέρβαση ορίου χώρου στον δίσκο"),
    ("Device or resource busy", "Η συσκευή ή ο πόρος είναι απασχολημένος"),
    ("Input/output error", "Σφάλμα εισόδου/εξόδου"),
    ("File name too long", "Το όνομα του αρχείου είναι πολύ μεγάλο"),
    ("entity not found", "δεν βρέθηκε"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// Run `f` with Greek active, then switch back (tests share the global).
    /// Run `f` with the UI language set to `lang`. The language is global, so tests that read it
    /// (in either language) must hold the lock, or a test running in parallel can switch it under them.
    fn in_lang<R>(lang: Lang, f: impl FnOnce() -> R) -> R {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set(lang);
        let r = f();
        set(Lang::En);
        r
    }

    fn in_greek<R>(f: impl FnOnce() -> R) -> R {
        in_lang(Lang::El, f)
    }

    #[test]
    fn lookup_and_templates() {
        in_lang(Lang::En, || {
            assert_eq!(tr("Paste"), "Paste");
            assert_eq!(tr("file\u{4}Home"), "Home");
            assert_eq!(tf("Page {} of {}", &[&2, &7]), "Page 2 of 7");
        });
        assert_eq!(fill("{1} before {0}, {}", &[&"a", &"b"]), "b before a, a");
        assert_eq!(fill("braces {x} stay", &[&1]), "braces {x} stay");
        in_greek(|| {
            assert_eq!(tr("Paste"), "Επικόλληση");
            assert_eq!(tr("file\u{4}Home"), "Αρχική");
            assert_eq!(tr("Home"), "Κεντρική");
            assert_eq!(tr("not translated"), "not translated");
            assert_eq!(tf("Page {} of {}", &[&2, &7]), "Σελίδα 2 από 7");
        });
    }

    #[test]
    fn table_is_consistent() {
        let mut seen = HashSet::new();
        for (en, el) in EL {
            assert!(seen.insert(*en), "duplicate key {en:?}");
            assert!(!el.is_empty(), "empty translation for {en:?}");
            let holes = |s: &str| s.matches("{}").count() + (0..9).map(|i| s.matches(&format!("{{{i}}}")).count()).sum::<usize>();
            assert_eq!(holes(en), holes(el), "placeholders differ for {en:?}");
            // Ribbon labels are drawn line by line; keep them to two lines.
            if en.len() < 40 {
                assert!(el.lines().count() <= 2, "too many lines in {el:?}");
            }
        }
    }

    /// The library's display names (shapes, themes, styles…) have Greek names.
    #[test]
    fn library_names_are_translated() {
        let names = rusty_document_writer::shapes::SHAPES.iter().map(|s| s.name)
            .chain(rusty_document_writer::texttheme::THEMES.iter().map(|t| t.name))
            .chain(rusty_document_writer::wordart::STYLES.iter().map(|s| s.name))
            .chain(rusty_document_writer::pagenum::STYLES.iter().map(|s| s.name))
            .chain(rusty_document_writer::pagenum::Group::ALL.iter().map(|g| g.label()))
            .chain(rusty_document_writer::pagestyle::STYLES.iter().map(|s| s.name))
            .chain(rusty_document_writer::serpents::KINDS.iter().map(|k| k.1))
            .chain(rusty_document_writer::ornaments::KINDS.iter().map(|k| k.1))
            .chain(rusty_document_writer::ornaments::GROUPS)
            .chain(super::super::settings::ACCENTS.iter().map(|(n, _)| *n))
            .chain(rusty_document_writer::objects::WRAPS.iter().map(|w| w.1))
            .chain(rusty_document_writer::charts::KINDS.iter().map(|k| k.1))
            .chain(rusty_document_writer::inserts::SMARTART_LAYOUTS.iter().map(|k| k.1))
            .chain(rusty_document_writer::inserts::ICONS.iter().map(|k| k.0))
            .chain(rusty_document_writer::inserts::FIELDS.iter().map(|k| k.1))
            .chain(rusty_document_writer::inserts::PROPERTIES.iter().map(|k| k.0))
            .chain(rusty_document_writer::inserts::HF_DESIGNS.iter().map(|k| k.1))
            .chain(rusty_document_writer::math::GALLERY.iter().map(|k| k.0))
            .chain(rusty_document_writer::layout::warp::PRESETS.iter().map(|k| k.1))
            .chain(MESSAGE_TEMPLATES.iter().copied())
            .chain(["Picture", "Chart", "Group", "Text Box", "Shape", "Document1", "Compare Result"]);
        for n in names {
            assert!(greek().contains_key(n), "no Greek for {n:?}");
        }
    }

    /// Messages from the library and the system come out in Greek, values kept; anything
    /// unknown stays as it is.
    #[test]
    fn library_messages_are_translated() {
        let io = std::io::Error::from_raw_os_error(2).to_string();
        let msg = format!("Cannot read /tmp/a.docx: {io}");
        in_lang(Lang::En, || assert_eq!(tr_msg(&msg), msg, "English stays"));
        in_greek(|| {
            assert_eq!(tr_msg(&msg), "Δεν είναι δυνατή η ανάγνωση του /tmp/a.docx: Δεν υπάρχει τέτοιο αρχείο ή φάκελος (σφάλμα συστήματος 2)");
            assert_eq!(tr_msg("There's no page 9 (the document has 3)"), "Δεν υπάρχει σελίδα 9 (το έγγραφο έχει 3)");
            assert_eq!(tr_msg("styles part missing or invalid\nThe recipient list has no field “Town”."), "Το τμήμα των στυλ λείπει ή δεν είναι έγκυρο\nΗ λίστα παραληπτών δεν έχει πεδίο «Town».");
            assert_eq!(tr_msg("zip: something odd"), "zip: something odd");
        });
    }

    /// Every interface string in `src/app` is either translated or deliberately left
    /// alone (ids, file extensions, product names…). New UI text has to go somewhere.
    #[test]
    fn app_strings_are_covered() {
        let keep: HashSet<&str> = KEEP.iter().copied().collect();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/app");
        let mut missing = Vec::new();
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "rs") || path.file_name().is_some_and(|n| n == "i18n.rs" || n == "icons.rs") {
                continue;
            }
            let src = std::fs::read_to_string(&path).unwrap();
            let src = src.split("#[cfg(test)]").next().unwrap();
            for lit in string_literals(src) {
                if looks_like_ui_text(&lit) && !greek().contains_key(lit.as_str()) && !keep.contains(lit.as_str()) {
                    missing.push(format!("{}: {lit:?}", path.file_name().unwrap().to_string_lossy()));
                }
            }
        }
        assert!(missing.is_empty(), "untranslated interface strings (add them to EL or KEEP):\n{}", missing.join("\n"));
    }

    /// Strings that look like UI text but stay as they are.
    const KEEP: &[&str] = &[
        "RustyDocumentWriter", "Word", "VS Code", "Zed", "SmartArt", "WordArt", "PDF", "Arial", "Aa", "Abc", "Aʙᴄ", "ABC", "R",
        "Normal", "NoSpacing", "Heading1", "Heading2", "Hyperlink", "Title", "Subtitle", "Quote", "100%", "OK",
        "__quit", "# RustyDocumentWriter AutoRecover\nfile = {name}\noriginal = {original}\ntitle = {}\nsaved = {}\n", "{}{} - RustyDocumentWriter", "# RustyDocumentWriter settings (File > Options)\n", "WordArt rPr",
        // Paper sizes keep their (US) names in Greek Word too.
        "Letter  8.5\" x 11\"", "Legal  8.5\" x 14\"", "Executive  7.25\" x 10.5\"",
        // Identifiers: Word's source types and fields, process arguments, bookmark prefix.
        "ArticleInAPeriodical", "DocumentFromInternetSite", "InternetSite", "InternetSiteTitle", "JournalArticle", "JournalName", "PeriodicalTitle",
        "-Command", "-NoProfile", "Delta", "Omega",
        "«AddressBlock»", "«GreetingLine»", "«Merge Record #»", "«Merge Sequence #»", "«Next Record»", "«Next Record If…»", "«Skip Record If…»",
        // Help ▸ keyboard shortcuts (key names stay as printed on keyboards), the GitHub issue template.
        "Ctrl+N", "Ctrl+O", "Ctrl+S", "F12, Ctrl+Shift+S", "Ctrl+Z / Ctrl+Y", "Ctrl+C / Ctrl+X / Ctrl+V", "Ctrl+Shift+V", "Ctrl+A", "Ctrl+F, Ctrl+H", "Ctrl+G", "Ctrl+B / Ctrl+I / Ctrl+U", "Ctrl+Shift+D", "Ctrl+Shift+A / Ctrl+Shift+K", "Ctrl+= / Ctrl+Shift++", "Ctrl+] / Ctrl+[", "Ctrl+Space", "Ctrl+L / Ctrl+E / Ctrl+R / Ctrl+J", "Ctrl+1 / Ctrl+5 / Ctrl+2", "Ctrl+Shift+8", "Ctrl+F1", "F1",
        "**RustyDocumentWriter version:** {}\n**Operating system:** {} ({})\n\n**What happened:**\n\n\n**What I expected:**\n\n\n**Steps to reproduce:**\n1. \n",
        "Joshua", "Josh", "Joshua Randall", "Mr. Randall", "Mr. Joshua Randall", " - RustyDocumentWriter", "{}:{} - RustyDocumentWriter", "Heading{}", "Esc",
        "Subject", "MIME-Version", "Content-Type", "Content-Transfer-Encoding", "X-Unsent",
        "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; $b=[System.Windows.Forms.SystemInformation]::VirtualScreen; $i=New-Object System.Drawing.Bitmap $b.Width,$b.Height; $g=[System.Drawing.Graphics]::FromImage($i); $g.CopyFromScreen($b.Left,$b.Top,0,0,$i.Size); $i.Save('{o}')", "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.Speak([Console]::In.ReadToEnd())", "_Toc",
    ];

    fn looks_like_ui_text(s: &str) -> bool {
        // An English word with a capital, or several lower-case words: "Page {} of {}", "lowercase".
        let has_word = s.as_bytes().windows(2).any(|w| w[0].is_ascii_uppercase() && w[1].is_ascii_lowercase());
        let word = !s.contains(' ');
        let camel = word && s.starts_with(|c: char| c.is_ascii_lowercase());
        let is_id = camel || word && s.contains([':', '/', '.', '\\']) || s.contains('<');
        let palette = super::super::theme::PALETTES.iter().any(|p| p.name == s);
        has_word && !is_id && !palette
    }

    /// The (unescaped) string literals of some Rust source, skipping comments.
    fn string_literals(src: &str) -> Vec<String> {
        let mut out = Vec::new();
        let b: Vec<char> = src.chars().collect();
        let mut i = 0;
        while i < b.len() {
            match b[i] {
                '/' if b.get(i + 1) == Some(&'/') => {
                    while i < b.len() && b[i] != '\n' {
                        i += 1;
                    }
                }
                '\'' => {
                    // Char literal ('"', '\'', '\u{..}') or a lifetime.
                    if b.get(i + 1) == Some(&'\\') {
                        i += 2;
                        while i < b.len() && b[i] != '\'' {
                            i += 1;
                        }
                        i += 1;
                    } else if b.get(i + 2) == Some(&'\'') {
                        i += 3;
                    } else {
                        i += 1;
                    }
                }
                'r' if b.get(i + 1) == Some(&'#') && (i == 0 || !b[i - 1].is_alphanumeric()) => {
                    // r#"..."# (no UI text in raw strings): skip it.
                    let end: String = "\"#".into();
                    let rest: String = b[i..].iter().collect();
                    i += rest.find(&end).map(|n| rest[..n].chars().count() + 2).unwrap_or(rest.chars().count());
                }
                '"' => {
                    let mut s = String::new();
                    i += 1;
                    while i < b.len() && b[i] != '"' {
                        if b[i] == '\\' {
                            i += 1;
                            match b.get(i) {
                                Some('n') => s.push('\n'),
                                Some('t') => s.push('\t'),
                                Some('u') => {
                                    let close = (i..b.len()).find(|&j| b[j] == '}').unwrap();
                                    let hex: String = b[i + 2..close].iter().collect();
                                    s.extend(char::from_u32(u32::from_str_radix(&hex, 16).unwrap()));
                                    i = close;
                                }
                                Some(c) => s.push(*c),
                                None => {}
                            }
                        } else {
                            s.push(b[i]);
                        }
                        i += 1;
                    }
                    out.push(s);
                    i += 1;
                }
                _ => i += 1,
            }
        }
        out
    }
}
