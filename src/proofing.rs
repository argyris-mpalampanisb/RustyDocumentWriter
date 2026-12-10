//! Proofing: a Hunspell-compatible spell checker (affix rules, conditions, suggestions),
//! a MyThes thesaurus reader, simple grammar checks and the accessibility checker.
//!
//! Dictionaries are found where Hunspell, LibreOffice or the system keep them, plus the
//! user's own folder (`RustyDocumentWriter/dictionaries` next to the settings); English (US)
//! and Greek are also built in, so both are checked on any machine.

use crate::document::Document;
use crate::edit::{self, Pos};
use crate::layout::Story;
use crate::model::{Block, RunItem};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

// ---------------------------------------------------------------------------
// Finding dictionaries

/// Folders that may hold `.aff`/`.dic` and `th_*.idx`/`.dat` files.
pub fn dictionary_dirs() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    if let Some(home) = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("HOME")) {
        v.push(PathBuf::from(&home).join("RustyDocumentWriter").join("dictionaries"));
        v.push(PathBuf::from(&home).join(".local/share/hunspell"));
        v.push(PathBuf::from(&home).join("Library/Spelling"));
    }
    for d in ["/usr/share/hunspell", "/usr/share/myspell", "/usr/share/myspell/dicts", "/usr/share/mythes", "/usr/local/share/hunspell", "/Library/Spelling", "/opt/homebrew/share/hunspell"] {
        v.push(PathBuf::from(d));
    }
    // LibreOffice's bundled dictionary extensions.
    let mut office = vec![
        PathBuf::from("/usr/lib/libreoffice/share/extensions"),
        PathBuf::from("/usr/lib64/libreoffice/share/extensions"),
        PathBuf::from("/Applications/LibreOffice.app/Contents/Resources/extensions"),
    ];
    for pf in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(p) = std::env::var_os(pf) {
            office.push(PathBuf::from(p).join("LibreOffice").join("share").join("extensions"));
        }
    }
    if let Ok(rd) = std::fs::read_dir("/opt") {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().starts_with("libreoffice") {
                office.push(e.path().join("share/extensions"));
            }
        }
    }
    for o in office {
        if let Ok(rd) = std::fs::read_dir(&o) {
            for e in rd.flatten() {
                if e.file_name().to_string_lossy().starts_with("dict-") {
                    v.push(e.path());
                    v.push(e.path().join("dictionaries"));
                }
            }
        }
    }
    v.into_iter().filter(|d| d.is_dir()).collect()
}

/// `en-US` → `en_US`.
fn locale(lang: &str) -> String {
    let mut parts = lang.split(['-', '_']);
    let l = parts.next().unwrap_or("en").to_ascii_lowercase();
    match parts.next() {
        Some(r) => format!("{l}_{}", r.to_ascii_uppercase()),
        None => l,
    }
}

/// Paths of the best `.aff`/`.dic` pair for a language tag.
fn find_hunspell(lang: &str) -> Option<(PathBuf, PathBuf)> {
    let want = locale(lang);
    let primary = want.split('_').next().unwrap_or("en").to_string();
    let mut fallback = None;
    for d in dictionary_dirs() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        let mut names: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.ends_with(".dic")).collect();
        names.sort();
        for n in names {
            let stem = n.trim_end_matches(".dic");
            let aff = d.join(format!("{stem}.aff"));
            if !aff.exists() {
                continue;
            }
            let norm = stem.replace('-', "_");
            if norm.eq_ignore_ascii_case(&want) {
                return Some((aff, d.join(n)));
            }
            if fallback.is_none() && (norm.eq_ignore_ascii_case(&primary) || norm.to_ascii_lowercase().starts_with(&format!("{}_", primary))) {
                fallback = Some((aff, d.join(n.clone())));
            }
        }
    }
    fallback
}

/// Languages with an installed spelling dictionary (as `en_US` names).
pub fn available_languages() -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for d in dictionary_dirs() {
        if let Ok(rd) = std::fs::read_dir(&d) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if let Some(stem) = n.strip_suffix(".dic")
                    && d.join(format!("{stem}.aff")).exists() && !stem.starts_with("hyph") && !stem.starts_with("th_") {
                        v.push(stem.replace('-', "_"));
                    }
            }
        }
    }
    v.extend(BUNDLED.iter().map(|(name, _)| name.to_string()));
    v.sort();
    v.dedup();
    v
}

/// Dictionaries built into the app, used when the system has none for the language
/// (zipped .aff + .dic):
/// - English (en_US, SCOWL 2026-02-25, wordlist.aspell.net; SCOWL + Kuenning BSD licences,
///   see assets/dictionaries/README_en_US.txt); also used for en-GB, en-AU… when the system
///   has no dictionary of their own.
/// - Greek (el_GR 0.9, elspell.gr; MPL-1.1 / GPL-2.0-or-later / LGPL-2.1-or-later, see
///   assets/dictionaries/README_el_GR.txt).
const BUNDLED: &[(&str, &[u8])] = &[
    ("en_US", include_bytes!("../assets/dictionaries/en_US.zip")),
    ("el_GR", include_bytes!("../assets/dictionaries/el_GR.zip")),
];

/// The built-in dictionary for a language ("el", "el-GR", "el_CY"… all use el_GR).
fn bundled_dictionary(lang: &str) -> Option<Dictionary> {
    use std::io::Read;
    let primary = locale(lang).split('_').next().unwrap_or_default().to_string();
    let (name, zip) = BUNDLED.iter().find(|(n, _)| n.split('_').next() == Some(primary.as_str()))?;
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(*zip)).ok()?;
    let mut read = |file: String| -> Option<Vec<u8>> {
        let mut out = Vec::new();
        z.by_name(&file).ok()?.read_to_end(&mut out).ok()?;
        Some(out)
    };
    let aff = read(format!("{name}.aff"))?;
    let dic = read(format!("{name}.dic"))?;
    Dictionary::from_bytes(&aff, &dic)
}

fn is_greek(c: char) -> bool {
    matches!(c as u32, 0x0370..=0x03FF | 0x1F00..=0x1FFF)
}

// ---------------------------------------------------------------------------
// Hunspell dictionaries

fn decode(bytes: &[u8], enc: &str) -> String {
    let enc = enc.to_ascii_uppercase().replace(['-', '_'], "");
    match enc.as_str() {
        "ISO88591" | "ISO885915" | "CP1252" | "MICROSOFTCP1252" | "LATIN1" => bytes.iter().map(|&b| b as char).collect(),
        "ISO88597" => bytes
            .iter()
            .map(|&b| match b {
                0..=0x9F => b as char,
                0xA1 => '‘',
                0xA2 => '’',
                0xAF => '―',
                0xB4 => '΄',
                0xB5 => '΅',
                0xB6 => 'Ά',
                0xB8..=0xBA => char::from_u32(0x0388 + (b - 0xB8) as u32).unwrap_or('?'),
                0xBC => 'Ό',
                0xBE..=0xFE => char::from_u32(0x038E + (b - 0xBE) as u32).unwrap_or('?'),
                _ => b as char,
            })
            .collect(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum FlagMode {
    Char,
    Long,
    Num,
}

fn parse_flags(s: &str, mode: FlagMode) -> Vec<u32> {
    match mode {
        FlagMode::Char => s.chars().map(|c| c as u32).collect(),
        FlagMode::Long => {
            let c: Vec<char> = s.chars().collect();
            c.chunks(2).map(|p| ((p[0] as u32) << 16) | p.get(1).map(|x| *x as u32).unwrap_or(0)).collect()
        }
        FlagMode::Num => s.split(',').filter_map(|n| n.trim().parse().ok()).collect(),
    }
}

#[derive(Clone)]
enum Cond {
    Any,
    Ch(char),
    Set(bool, Vec<char>),
}

fn parse_cond(s: &str) -> Vec<Cond> {
    if s == "." {
        return Vec::new();
    }
    let mut out = Vec::new();
    let c: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            '.' => out.push(Cond::Any),
            '[' => {
                let neg = c.get(i + 1) == Some(&'^');
                let mut j = i + 1 + usize::from(neg);
                let mut set = Vec::new();
                while j < c.len() && c[j] != ']' {
                    set.push(c[j]);
                    j += 1;
                }
                out.push(Cond::Set(neg, set));
                i = j;
            }
            ch => out.push(Cond::Ch(ch)),
        }
        i += 1;
    }
    out
}

fn cond_matches(cond: &[Cond], s: &[char], at_end: bool) -> bool {
    if cond.len() > s.len() {
        return false;
    }
    let base = if at_end { s.len() - cond.len() } else { 0 };
    cond.iter().enumerate().all(|(k, c)| {
        let ch = s[base + k];
        match c {
            Cond::Any => true,
            Cond::Ch(x) => *x == ch,
            Cond::Set(neg, set) => set.contains(&ch) != *neg,
        }
    })
}

struct Affix {
    flag: u32,
    cross: bool,
    strip: Vec<char>,
    add: Vec<char>,
    cond: Vec<Cond>,
}

/// A loaded Hunspell dictionary.
pub struct Dictionary {
    words: HashMap<String, Vec<u32>>,
    prefixes: Vec<Affix>,
    suffixes: Vec<Affix>,
    try_chars: Vec<char>,
    reps: Vec<(String, String)>,
    iconv: Vec<(String, String)>,
    need_affix: Option<u32>,
    forbidden: Option<u32>,
    only_compound: Option<u32>,
    no_suggest: Option<u32>,
    keep_case: Option<u32>,
}

impl Dictionary {
    pub fn load(aff: &std::path::Path, dic: &std::path::Path) -> Option<Dictionary> {
        Self::from_bytes(&std::fs::read(aff).ok()?, &std::fs::read(dic).ok()?)
    }

    /// A dictionary from the bytes of its .aff and .dic files.
    pub fn from_bytes(aff_bytes: &[u8], dic_bytes: &[u8]) -> Option<Dictionary> {
        let enc = String::from_utf8_lossy(aff_bytes).lines().find_map(|l| l.strip_prefix("SET ").map(|e| e.trim().to_string())).unwrap_or_else(|| "UTF-8".into());
        let aff_text = decode(aff_bytes, &enc);
        let mut mode = FlagMode::Char;
        let mut d = Dictionary {
            words: HashMap::new(),
            prefixes: Vec::new(),
            suffixes: Vec::new(),
            try_chars: Vec::new(),
            reps: Vec::new(),
            iconv: Vec::new(),
            need_affix: None,
            forbidden: None,
            only_compound: None,
            no_suggest: None,
            keep_case: None,
        };
        let mut cross: HashMap<(bool, u32), bool> = HashMap::new();
        for line in aff_text.lines() {
            let f: Vec<&str> = line.split_whitespace().collect();
            if f.is_empty() || f[0].starts_with('#') {
                continue;
            }
            let flag1 = |s: &str, mode: FlagMode| parse_flags(s, mode).first().copied();
            match f[0] {
                "FLAG" => {
                    mode = match f.get(1).copied() {
                        Some("long") => FlagMode::Long,
                        Some("num") => FlagMode::Num,
                        _ => FlagMode::Char,
                    }
                }
                "TRY" => d.try_chars = f.get(1).map(|s| s.chars().collect()).unwrap_or_default(),
                "NEEDAFFIX" | "PSEUDOROOT" => d.need_affix = f.get(1).and_then(|s| flag1(s, mode)),
                "FORBIDDENWORD" => d.forbidden = f.get(1).and_then(|s| flag1(s, mode)),
                "ONLYINCOMPOUND" => d.only_compound = f.get(1).and_then(|s| flag1(s, mode)),
                "NOSUGGEST" => d.no_suggest = f.get(1).and_then(|s| flag1(s, mode)),
                "KEEPCASE" => d.keep_case = f.get(1).and_then(|s| flag1(s, mode)),
                "REP" if f.len() >= 3 => d.reps.push((f[1].replace('_', " "), f[2].replace('_', " "))),
                "ICONV" if f.len() >= 3 => d.iconv.push((f[1].to_string(), f[2].to_string())),
                "PFX" | "SFX" if f.len() >= 4 => {
                    let pre = f[0] == "PFX";
                    let Some(flag) = flag1(f[1], mode) else { continue };
                    if f.len() == 4 && matches!(f[2], "Y" | "N") {
                        cross.insert((pre, flag), f[2] == "Y");
                        continue;
                    }
                    if f.len() < 5 {
                        continue;
                    }
                    let strip: Vec<char> = if f[2] == "0" { Vec::new() } else { f[2].chars().collect() };
                    let add_s = f[3].split('/').next().unwrap_or("");
                    let add: Vec<char> = if add_s == "0" { Vec::new() } else { add_s.chars().collect() };
                    let a = Affix { flag, cross: *cross.get(&(pre, flag)).unwrap_or(&false), strip, add, cond: parse_cond(f[4]) };
                    if pre {
                        d.prefixes.push(a);
                    } else {
                        d.suffixes.push(a);
                    }
                }
                _ => {}
            }
        }
        let dic_text = decode(dic_bytes, &enc);
        for (i, line) in dic_text.lines().enumerate() {
            if i == 0 && line.trim().chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            let entry = line.split('\t').next().unwrap_or("").trim_end();
            let entry = entry.split(" st:").next().unwrap_or(entry).split(" po:").next().unwrap_or(entry);
            if entry.is_empty() {
                continue;
            }
            // word/FLAGS, where "\/" is a literal slash.
            let mut word = String::new();
            let mut flags = String::new();
            let mut in_flags = false;
            let mut esc = false;
            for c in entry.chars() {
                if in_flags {
                    flags.push(c);
                } else if esc {
                    word.push(c);
                    esc = false;
                } else if c == '\\' {
                    esc = true;
                } else if c == '/' {
                    in_flags = true;
                } else {
                    word.push(c);
                }
            }
            let flags = parse_flags(flags.split_whitespace().next().unwrap_or(""), mode);
            d.words.entry(word).or_default().extend(flags);
        }
        Some(d)
    }

    fn has(&self, w: &str, flag: Option<u32>) -> bool {
        let Some(f) = self.words.get(w) else { return false };
        if self.forbidden.is_some_and(|x| f.contains(&x)) {
            return false;
        }
        match flag {
            Some(fl) => f.contains(&fl),
            None => !self.need_affix.is_some_and(|x| f.contains(&x)) && !self.only_compound.is_some_and(|x| f.contains(&x)),
        }
    }

    /// Is `w` (in the case given) a word?
    fn lookup(&self, w: &str) -> bool {
        if self.has(w, None) {
            return true;
        }
        let c: Vec<char> = w.chars().collect();
        // Suffixes (and suffix + cross-product prefix).
        for s in &self.suffixes {
            if s.add.len() > c.len() || c[c.len() - s.add.len()..] != s.add[..] {
                continue;
            }
            let mut stem: Vec<char> = c[..c.len() - s.add.len()].to_vec();
            stem.extend(&s.strip);
            if stem.is_empty() || !cond_matches(&s.cond, &stem, true) {
                continue;
            }
            let st: String = stem.iter().collect();
            if self.has(&st, Some(s.flag)) {
                return true;
            }
            if s.cross {
                for p in self.prefixes.iter().filter(|p| p.cross) {
                    if p.add.len() >= stem.len() || stem[..p.add.len()] != p.add[..] {
                        continue;
                    }
                    let mut root = p.strip.clone();
                    root.extend(&stem[p.add.len()..]);
                    if !cond_matches(&p.cond, &root, false) {
                        continue;
                    }
                    let r: String = root.iter().collect();
                    if self.words.get(&r).is_some_and(|f| f.contains(&s.flag) && f.contains(&p.flag)) {
                        return true;
                    }
                }
            }
        }
        for p in &self.prefixes {
            if p.add.len() >= c.len() || c[..p.add.len()] != p.add[..] {
                continue;
            }
            let mut stem = p.strip.clone();
            stem.extend(&c[p.add.len()..]);
            if !cond_matches(&p.cond, &stem, false) {
                continue;
            }
            let st: String = stem.iter().collect();
            if self.has(&st, Some(p.flag)) {
                return true;
            }
        }
        false
    }

    /// Spell-check one word (letters, digits and inner apostrophes/hyphens).
    pub fn check(&self, word: &str) -> bool {
        let mut w = word.to_string();
        for (from, to) in &self.iconv {
            w = w.replace(from.as_str(), to);
        }
        if w.chars().all(|c| !c.is_alphabetic()) || self.lookup(&w) {
            return true;
        }
        // Hyphenated compounds: every part a word.
        if w.contains('-') && w.split('-').all(|p| !p.is_empty() && self.check(p)) {
            return true;
        }
        let lower = w.to_lowercase();
        let mut chars = w.chars();
        let first_upper = chars.next().is_some_and(|c| c.is_uppercase());
        let rest_lower = chars.all(|c| !c.is_uppercase());
        let all_upper = w.chars().filter(|c| c.is_alphabetic()).all(|c| c.is_uppercase());
        if (first_upper && rest_lower) || all_upper {
            if self.lookup(&lower) && !self.words.get(&lower).is_some_and(|f| self.keep_case.is_some_and(|k| f.contains(&k))) {
                return true;
            }
            if all_upper {
                let cap: String = lower.chars().enumerate().map(|(i, c)| if i == 0 { c.to_uppercase().next().unwrap_or(c) } else { c }).collect();
                if self.lookup(&cap) {
                    return true;
                }
            }
        }
        false
    }

    /// Up to `max` corrections for a misspelled word.
    pub fn suggest(&self, word: &str, max: usize) -> Vec<String> {
        // Gather more than needed, then prefer suggestions that keep the first letter
        // (people rarely mistype it), keeping the edit order otherwise.
        let mut v = self.suggest_raw(word, max * 3);
        let first = word.chars().next().map(|c| c.to_lowercase().collect::<String>());
        v.sort_by_key(|s| s.chars().next().map(|c| c.to_lowercase().collect::<String>()) != first);
        v.truncate(max);
        v
    }

    fn suggest_raw(&self, word: &str, max: usize) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut seen = HashSet::new();
        let cap = word.chars().next().is_some_and(|c| c.is_uppercase());
        let mut push = |s: String, out: &mut Vec<String>| {
            if out.len() < max && seen.insert(s.clone()) && s != word {
                out.push(s);
            }
        };
        let lower = word.to_lowercase();
        let base = if cap && word.chars().skip(1).all(|c| !c.is_uppercase()) { lower.clone() } else { word.to_string() };
        let fix_case = |s: &str| -> String {
            if cap {
                let mut c = s.chars();
                match c.next() {
                    Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                    None => String::new(),
                }
            } else {
                s.to_string()
            }
        };
        let good = |s: &str| !s.is_empty() && self.check(s) && !self.words.get(s).is_some_and(|f| self.no_suggest.is_some_and(|n| f.contains(&n)));
        for (from, to) in &self.reps {
            if base.contains(from.as_str()) {
                let c = base.replacen(from.as_str(), to, 1);
                if good(&c) {
                    push(fix_case(&c), &mut out);
                }
            }
        }
        let c: Vec<char> = base.chars().collect();
        let mut tries = self.try_chars.clone();
        if tries.is_empty() {
            tries = "etaoinshrdlucmfwypvbgkjqxz".chars().collect();
        }
        let mut cands: Vec<String> = Vec::new();
        // Hunspell's order: swapped neighbours, an extra letter, a missing letter (a doubled
        // one first), then one wrong letter; a missing space last.
        for i in 0..c.len().saturating_sub(1) {
            let mut v = c.clone();
            v.swap(i, i + 1);
            cands.push(v.iter().collect());
        }
        for i in 0..c.len() {
            let mut v = c.clone();
            v.remove(i);
            cands.push(v.iter().collect());
        }
        for i in 0..c.len() {
            let mut v = c.clone();
            v.insert(i, c[i]);
            cands.push(v.iter().collect());
        }
        for i in 0..=c.len() {
            for &t in &tries {
                if !t.is_uppercase() {
                    let mut v = c.clone();
                    v.insert(i, t);
                    cands.push(v.iter().collect());
                }
            }
        }
        for i in 0..c.len() {
            for &t in &tries {
                if t != c[i] && !t.is_uppercase() {
                    let mut v = c.clone();
                    v[i] = t;
                    cands.push(v.iter().collect());
                }
            }
        }
        for cand in cands {
            if out.len() >= max {
                break;
            }
            if good(&cand) {
                push(fix_case(&cand), &mut out);
            }
        }
        for i in 1..c.len() {
            if out.len() >= max {
                break;
            }
            let (a, b): (String, String) = (c[..i].iter().collect(), c[i..].iter().collect());
            if a.chars().count() > 1 && b.chars().count() > 1 && good(&a) && good(&b) {
                push(fix_case(&format!("{a} {b}")), &mut out);
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------
// The spell checker: dictionaries per language, custom words, ignored words

/// Words of a paragraph: (start, end, word) in caret offsets.
pub fn words(text: &str) -> Vec<(usize, usize, String)> {
    let c: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        if !c[i].is_alphanumeric() {
            i += 1;
            continue;
        }
        let s = i;
        while i < c.len() && (c[i].is_alphanumeric() || (matches!(c[i], '\'' | '’' | '-') && c.get(i + 1).is_some_and(|n| n.is_alphanumeric()))) {
            i += 1;
        }
        out.push((s, i, c[s..i].iter().collect()));
    }
    out
}

// ---------------------------------------------------------------------------
// The user's custom dictionary: a plain word list, one word per line

/// The words of a custom dictionary file: UTF-8 (ours, Hunspell personal dictionaries,
/// LibreOffice exports) or UTF-16 with a byte order mark (Word's CUSTOM.DIC), so a list
/// copied from another machine or program works as it is. Hunspell flags (`word/flags`)
/// and `#` comments are dropped.
pub fn parse_word_list(bytes: &[u8]) -> HashSet<String> {
    let text = if let Some(b) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        String::from_utf16_lossy(&b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>())
    } else if let Some(b) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        String::from_utf16_lossy(&b.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c)).collect::<Vec<_>>())
    } else {
        String::from_utf8_lossy(bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes)).into_owned()
    };
    text.lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.split('/').next().unwrap_or(l).trim().to_string())
        .filter(|w| !w.is_empty())
        .collect()
}

/// Reads a custom dictionary (empty if it doesn't exist yet).
pub fn read_word_list(path: &std::path::Path) -> HashSet<String> {
    std::fs::read(path).map(|b| parse_word_list(&b)).unwrap_or_default()
}

/// Adds words to a custom dictionary file and returns everything it now holds. The file is
/// read again first, so words added meanwhile by another window are kept, and it's replaced
/// in one step (written next to it, then renamed), so a crash never leaves half a list.
/// Written as sorted UTF-8 lines with no flags: any Hunspell-based program can use it.
pub fn add_to_word_list(path: &std::path::Path, words: &[String]) -> std::io::Result<HashSet<String>> {
    let mut all = read_word_list(path);
    all.extend(words.iter().map(|w| w.trim().to_string()).filter(|w| !w.is_empty() && !w.contains(['\n', '\r', '/'])));
    let mut sorted: Vec<&String> = all.iter().collect();
    sorted.sort();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("dic.{}.tmp", std::process::id()));
    std::fs::write(&tmp, sorted.into_iter().map(|w| format!("{w}\n")).collect::<String>())?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })?;
    Ok(all)
}

#[derive(Default)]
pub struct Speller {
    dicts: HashMap<String, Option<std::sync::Arc<Dictionary>>>,
    pub custom: HashSet<String>,
    pub ignored: HashSet<String>,
}

impl Speller {
    /// The dictionary for a language tag (loaded once; `None` if none is installed).
    pub fn dictionary(&mut self, lang: &str) -> Option<std::sync::Arc<Dictionary>> {
        let key = locale(lang);
        self.dicts
            .entry(key)
            .or_insert_with(|| find_hunspell(lang).and_then(|(a, d)| Dictionary::load(&a, &d)).or_else(|| bundled_dictionary(lang)).map(std::sync::Arc::new))
            .clone()
    }

    /// The language to check `word` in: its tagged language, unless the word is written in
    /// another alphabet (Greek typed into text tagged English, or English words in Greek
    /// text), as Word and LibreOffice do.
    pub fn lang_for(&mut self, word: &str, lang: &str) -> String {
        let letters: Vec<char> = word.chars().filter(|c| c.is_alphabetic()).collect();
        if letters.is_empty() {
            return lang.to_string();
        }
        let greek = letters.iter().filter(|c| is_greek(**c)).count();
        let tagged_greek = locale(lang).starts_with("el");
        if greek * 2 > letters.len() && !tagged_greek {
            return if self.has_language("el-GR") { "el-GR".into() } else { lang.to_string() };
        }
        if greek == 0 && tagged_greek && letters.iter().all(|c| (*c as u32) < 0x0250) {
            // A Latin-alphabet word in Greek text: English if we can check it, else leave it alone.
            return if self.has_language("en-US") { "en-US".into() } else { "und".into() };
        }
        lang.to_string()
    }

    /// Recheck Document: words ignored with Ignore All are checked again, and languages that
    /// had no dictionary are looked up again (one may have been installed meanwhile).
    /// Dictionaries already loaded are kept (loading the large ones takes a moment).
    pub fn recheck(&mut self) {
        self.ignored.clear();
        self.dicts.retain(|_, d| d.is_some());
    }

    pub fn has_language(&mut self, lang: &str) -> bool {
        self.dictionary(lang).is_some()
    }

    /// Is the word fine? (Unknown languages are never flagged.)
    pub fn ok(&mut self, word: &str, lang: &str) -> bool {
        if word.chars().count() < 2 || word.chars().any(|c| c.is_ascii_digit()) || self.custom.contains(word) || self.ignored.contains(word) || self.custom.contains(&word.to_lowercase()) {
            return true;
        }
        match self.dictionary(lang) {
            Some(d) => d.check(word),
            None => true,
        }
    }

    pub fn suggest(&mut self, word: &str, lang: &str) -> Vec<String> {
        self.dictionary(lang).map(|d| d.suggest(word, 8)).unwrap_or_default()
    }
}

/// The proofing language and "don't check" flag at each word of a paragraph.
fn word_lang(doc: &Document, story: &Story, path: &[usize], off: usize, default_lang: &str) -> (String, bool) {
    let Some(p) = edit::blocks_ref(doc, story).and_then(|b| edit::para_in(b, path)) else { return (default_lang.to_string(), false) };
    let pp = doc.resolver().para(p.ppr.as_ref(), None);
    let rpr = p.rpr_at(off + 1);
    let rp = doc.resolver().run(&pp.style_id, rpr.as_ref(), None);
    let no_proof = rpr.as_ref().is_some_and(|r| r.child("w:noProof").is_some_and(|e| e.attr("w:val").is_none_or(|v| v != "0" && v != "false")));
    (rp.lang.unwrap_or_else(|| default_lang.to_string()), no_proof)
}

/// A misspelling or grammar issue: story position range and the word.
#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub story: Story,
    pub path: Vec<usize>,
    pub start: usize,
    pub end: usize,
    pub word: String,
    pub lang: String,
    /// None for spelling; the explanation for grammar.
    pub grammar: Option<String>,
    pub suggestions: Vec<String>,
}

/// Spelling and grammar issues of one paragraph.
pub fn check_paragraph(sp: &mut Speller, doc: &Document, story: &Story, path: &[usize], with_grammar: bool) -> Vec<Issue> {
    let Some(p) = edit::blocks_ref(doc, story).and_then(|b| edit::para_in(b, path)) else { return Vec::new() };
    let text = p.plain_text();
    let default_lang = doc.resolver().run("Normal", None, None).lang.unwrap_or_else(|| "en-US".into());
    let mut out = Vec::new();
    let ws = words(&text);
    let tc: Vec<char> = text.chars().collect();
    for (k, (s, e, w)) in ws.iter().enumerate() {
        let (lang, no_proof) = word_lang(doc, story, path, *s, &default_lang);
        let lang = sp.lang_for(w, &lang);
        // A word split by a note reference or picture isn't checked in pieces.
        let split = (*s > 0 && tc[s - 1] == '\u{FFFC}') || tc.get(*e) == Some(&'\u{FFFC}');
        if no_proof || split {
            continue;
        }
        if !sp.ok(w, &lang) {
            out.push(Issue { story: story.clone(), path: path.to_vec(), start: *s, end: *e, word: w.clone(), lang: lang.clone(), grammar: None, suggestions: Vec::new() });
        } else if with_grammar {
            // Repeated word ("the the").
            if let Some((_, pe, pw)) = k.checked_sub(1).map(|j| &ws[j]) {
                let between: String = text.chars().skip(*pe).take(s - pe).collect();
                if pw.to_lowercase() == w.to_lowercase() && between.trim().is_empty() && w.chars().any(|c| c.is_alphabetic()) {
                    out.push(Issue { story: story.clone(), path: path.to_vec(), start: *pe, end: *e, word: format!("{between}{w}"), lang: lang.clone(), grammar: Some("Repeated word".into()), suggestions: vec![String::new()] });
                }
            }
        }
    }
    if with_grammar {
        let c: Vec<char> = text.chars().collect();
        // Two or more spaces between words.
        let mut i = 0;
        while i + 1 < c.len() {
            if c[i] == ' ' && c[i + 1] == ' ' {
                let s = i;
                while i < c.len() && c[i] == ' ' {
                    i += 1;
                }
                if s > 0 && i < c.len() {
                    out.push(Issue { story: story.clone(), path: path.to_vec(), start: s, end: i, word: " ".repeat(i - s), lang: default_lang.clone(), grammar: Some("Extra spaces".into()), suggestions: vec![" ".into()] });
                }
            }
            i += 1;
        }
        // A sentence starting with a small letter (after ". ").
        for (s, _e, w) in &ws {
            let before: String = c[..*s].iter().rev().take_while(|ch| ch.is_whitespace()).collect();
            let prev = c[..*s].iter().rev().find(|ch| !ch.is_whitespace());
            if !before.is_empty() && matches!(prev, Some('.' | '!' | '?')) && w.chars().next().is_some_and(|f| f.is_lowercase()) {
                let fixed: String = w.chars().enumerate().map(|(i, ch)| if i == 0 { ch.to_uppercase().next().unwrap_or(ch) } else { ch }).collect();
                out.push(Issue { story: story.clone(), path: path.to_vec(), start: *s, end: s + w.chars().count(), word: w.clone(), lang: default_lang.clone(), grammar: Some("Capitalize the first word of a sentence".into()), suggestions: vec![fixed] });
            }
        }
        out.sort_by_key(|i| i.start);
    }
    out
}

/// The next spelling/grammar issue at or after `from` in the body (wrapping around once).
pub fn next_issue(sp: &mut Speller, doc: &Document, from: &Pos, grammar: bool) -> Option<Issue> {
    let paths = edit::para_paths(&doc.body);
    let start = paths.iter().position(|p| *p == from.path).unwrap_or(0);
    for k in 0..=paths.len() {
        let path = &paths[(start + k) % paths.len().max(1)];
        let issues = check_paragraph(sp, doc, &Story::Body, path, grammar);
        let found = issues.into_iter().find(|i| k > 0 || i.start >= from.off || (k == paths.len()));
        if let Some(mut i) = found {
            if k == paths.len() && *path == from.path && i.start >= from.off {
                continue;
            }
            if i.grammar.is_none() {
                i.suggestions = sp.suggest(&i.word, &i.lang);
            }
            return Some(i);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Thesaurus (MyThes)

pub struct Thesaurus {
    index: HashMap<String, u64>,
    dat: PathBuf,
    enc: String,
}

impl Thesaurus {
    pub fn for_language(lang: &str) -> Option<Thesaurus> {
        let want = locale(lang);
        let primary = want.split('_').next().unwrap_or("en").to_string();
        let mut best: Option<(PathBuf, PathBuf)> = None;
        for d in dictionary_dirs() {
            let Ok(rd) = std::fs::read_dir(&d) else { continue };
            let mut names: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with("th_") && n.ends_with(".idx")).collect();
            names.sort();
            for n in names {
                let stem = n.trim_end_matches(".idx");
                let dat = d.join(format!("{stem}.dat"));
                if !dat.exists() {
                    continue;
                }
                let code = stem.trim_start_matches("th_").trim_end_matches("_v2").replace('-', "_");
                if code.eq_ignore_ascii_case(&want) {
                    best = Some((d.join(&n), dat));
                    break;
                }
                if best.is_none() && code.to_ascii_lowercase().starts_with(&primary) {
                    best = Some((d.join(&n), dat));
                }
            }
        }
        let (idx, dat) = best?;
        let bytes = std::fs::read(&idx).ok()?;
        let enc = String::from_utf8_lossy(&bytes).lines().next().unwrap_or("UTF-8").trim().to_string();
        let text = decode(&bytes, &enc);
        let mut index = HashMap::new();
        for line in text.lines().skip(2) {
            if let Some((w, o)) = line.rsplit_once('|')
                && let Ok(o) = o.trim().parse() {
                    index.insert(w.to_lowercase(), o);
                }
        }
        Some(Thesaurus { index, dat, enc })
    }

    /// Meanings of a word: (part of speech, synonyms).
    pub fn lookup(&self, word: &str) -> Vec<(String, Vec<String>)> {
        use std::io::{BufRead, Read, Seek, SeekFrom};
        let Some(&off) = self.index.get(&word.to_lowercase()) else { return Vec::new() };
        let Ok(mut f) = std::fs::File::open(&self.dat) else { return Vec::new() };
        if f.seek(SeekFrom::Start(off)).is_err() {
            return Vec::new();
        }
        let mut r = std::io::BufReader::new(f);
        let mut raw = Vec::new();
        let mut line = Vec::new();
        if r.read_until(b'\n', &mut line).is_err() {
            return Vec::new();
        }
        let head = decode(&line, &self.enc);
        let n: usize = head.trim().rsplit('|').next().and_then(|x| x.parse().ok()).unwrap_or(0);
        let mut out = Vec::new();
        for _ in 0..n.min(64) {
            raw.clear();
            if r.read_until(b'\n', &mut raw).is_err() || raw.is_empty() {
                break;
            }
            let l = decode(&raw, &self.enc);
            let mut parts = l.trim_end().split('|');
            let pos = parts.next().unwrap_or("").trim_matches(['(', ')']).to_string();
            let syns: Vec<String> = parts.map(|s| s.replace(" (generic term)", "").replace(" (related term)", "").replace(" (similar term)", "").replace(" (antonym)", "")).filter(|s| !s.is_empty()).collect();
            out.push((pos, syns));
        }
        let _ = r.read(&mut [0u8; 0]);
        out
    }
}

// ---------------------------------------------------------------------------
// Accessibility

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
    Tip,
}

#[derive(Clone, Debug)]
pub struct A11yIssue {
    pub severity: Severity,
    pub title: String,
    pub detail: String,
    pub pos: Option<Pos>,
    /// For missing alt text: the drawing (paragraph path, offset) to fix.
    pub drawing: Option<(Vec<usize>, usize)>,
}

fn contrast(a: crate::props::Color, b: crate::props::Color) -> f32 {
    let lum = |c: crate::props::Color| {
        let ch = |v: u8| {
            let s = v as f32 / 255.0;
            if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * ch(c.0) + 0.7152 * ch(c.1) + 0.0722 * ch(c.2)
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// Check the document the way Word's Accessibility Checker does.
pub fn check_accessibility(doc: &Document) -> Vec<A11yIssue> {
    let mut out = Vec::new();
    let res = doc.resolver();
    let mut last_heading = 0usize;
    let mut empty_run = 0;
    let page_bg = doc.shell.child("w:background").and_then(|b| doc.theme_ctx().color_of(b, "w:color", "w:themeColor", "w:themeTint", "w:themeShade")).flatten().unwrap_or(crate::props::Color::WHITE);
    let mut low_contrast_seen = false;
    for path in edit::para_paths(&doc.body) {
        let Some(p) = edit::para_in(&doc.body, &path) else { continue };
        let pp = res.para(p.ppr.as_ref(), None);
        let text = p.plain_text();
        // Pictures and shapes without alternative text.
        let mut acc = 0usize;
        p.visit_runs(&mut |_, r, del| {
            if del {
                return;
            }
            for it in &r.items {
                let el = match it {
                    RunItem::Drawing(e) => Some(e),
                    RunItem::Other(e) if e.name == "mc:AlternateContent" => Some(e),
                    _ => None,
                };
                if let Some(e) = el
                    && let Some(pr) = e.find_local("docPr") {
                        let decorative = e.find_local("decorative").is_some_and(|d| d.attr("val").is_none_or(|v| v == "1"));
                        if pr.attr("descr").is_none_or(|d| d.trim().is_empty()) && !decorative {
                            out.push(A11yIssue {
                                severity: Severity::Error,
                                title: "Missing alternative text".into(),
                                detail: pr.attr("name").unwrap_or("Picture").to_string(),
                                pos: Some(Pos::body(path.clone(), acc)),
                                drawing: Some((path.clone(), acc)),
                            });
                        }
                        if e.find_local("anchor").is_some() {
                            out.push(A11yIssue { severity: Severity::Tip, title: "Object not inline".into(), detail: pr.attr("name").unwrap_or("Object").to_string(), pos: Some(Pos::body(path.clone(), acc)), drawing: None });
                        }
                    }
                acc += crate::model::item_len(it);
            }
        });
        // Heading levels that skip a level.
        if let Some(lvl) = pp.outline_lvl.filter(|l| *l < 9).map(|l| l as usize + 1)
            && !text.trim().is_empty() {
                if lvl > last_heading + 1 {
                    out.push(A11yIssue { severity: Severity::Warning, title: "Skipped heading level".into(), detail: text.trim().chars().take(60).collect(), pos: Some(Pos::body(path.clone(), 0)), drawing: None });
                }
                last_heading = lvl;
            }
        // Blank paragraphs used for spacing.
        if text.trim().is_empty() && path.len() == 1 {
            empty_run += 1;
            if empty_run == 3 {
                out.push(A11yIssue { severity: Severity::Tip, title: "Repeated blank characters".into(), detail: "Use paragraph spacing instead of empty paragraphs".into(), pos: Some(Pos::body(path.clone(), 0)), drawing: None });
            }
        } else {
            empty_run = 0;
        }
        // Hard-to-read text colour (first one only).
        if !low_contrast_seen && !text.trim().is_empty() {
            let rp = res.run(&pp.style_id, p.rpr_at(1).as_ref(), None);
            let bg = rp.highlight.or(rp.shading).or(pp.shading).unwrap_or(page_bg);
            if let Some(fg) = rp.color
                && contrast(fg, bg) < 3.0 {
                    low_contrast_seen = true;
                    out.push(A11yIssue { severity: Severity::Warning, title: "Hard-to-read text contrast".into(), detail: text.trim().chars().take(60).collect(), pos: Some(Pos::body(path.clone(), 0)), drawing: None });
                }
        }
    }
    // Tables without a header row.
    for (i, b) in doc.body.iter().enumerate() {
        if let Block::Table(t) = b {
            let header = t.rows().next().and_then(|r| r.trpr.as_ref()).is_some_and(|tr| tr.child("w:tblHeader").is_some());
            if !header {
                out.push(A11yIssue { severity: Severity::Warning, title: "No header row specified".into(), detail: format!("Table {}", doc.body[..=i].iter().filter(|b| matches!(b, Block::Table(_))).count()), pos: Some(Pos::body(vec![i, 0, 0, 0], 0)), drawing: None });
            }
        }
    }
    // Document title.
    let title = doc.package.get_xml("docProps/core.xml").and_then(|x| x.root.find_local("title").map(|t| t.text())).unwrap_or_default();
    if title.trim().is_empty() {
        out.push(A11yIssue { severity: Severity::Tip, title: "Document title missing".into(), detail: "File ▸ Info ▸ Title".into(), pos: None, drawing: None });
    }
    out.sort_by_key(|i| i.severity);
    out
}

impl Document {
    /// Set a picture's or shape's alternative text (`wp:docPr/@descr`).
    pub fn set_alt_text(&mut self, path: &[usize], off: usize, text: &str) -> bool {
        let Some(item) = edit::drawing_item_mut(self, &Story::Body, path, off) else { return false };
        let el = match item {
            RunItem::Drawing(e) | RunItem::Other(e) => e,
            _ => return false,
        };
        fn set(e: &mut crate::xml::Element, text: &str) -> bool {
            let mut done = false;
            if e.local() == "docPr" {
                e.set_attr("descr", text);
                done = true;
            }
            for c in e.elements_mut() {
                done |= set(c, text);
            }
            done
        }
        set(el, text)
    }

    /// Set the proofing language (`w:lang`) and the "don't check" flag of a selection.
    pub fn set_language(&mut self, a: &Pos, b: &Pos, lang: &str, no_proof: bool) {
        let lang = lang.to_string();
        edit::format_runs(self, a, b, &move |rpr| {
            let l = rpr.ensure_child("w:lang", crate::props::RPR_ORDER);
            l.set_attr("w:val", lang.as_str());
            if no_proof {
                rpr.set_child(crate::xml::Element::new("w:noProof"), crate::props::RPR_ORDER);
            } else {
                rpr.remove_child("w:noProof");
            }
        });
    }
}

/// Plain text to read aloud from `a` to `b` (or to the end of the document).
pub fn text_to_read(doc: &Document, from: &Pos, to: Option<&Pos>) -> String {
    let end = to.cloned().unwrap_or_else(|| edit::end_of_doc(doc));
    edit::selected_text(doc, from, &end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_dict() -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("rdw-dict-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let aff = dir.join("xx_XX.aff");
        let dic = dir.join("xx_XX.dic");
        std::fs::write(&aff, "SET UTF-8\nTRY esiarntolcdugmphbyfvkwz\nREP 1\nREP f ph\nPFX U Y 1\nPFX U 0 un .\nSFX S Y 3\nSFX S y ies [^aeiou]y\nSFX S 0 s [aeiou]y\nSFX S 0 s [^y]\nSFX D Y 2\nSFX D 0 ed [^e]\nSFX D 0 d e\n").unwrap();
        std::fs::write(&dic, "6\nhappy/U\ncity/S\nday/S\nwalk/DS\nbake/D\nphone/S\n").unwrap();
        (aff, dic)
    }

    #[test]
    fn hunspell_affixes_and_suggestions() {
        let (aff, dic) = tmp_dict();
        let d = Dictionary::load(&aff, &dic).unwrap();
        for w in ["happy", "unhappy", "cities", "days", "walked", "walks", "baked", "City", "CITIES"] {
            assert!(d.check(w), "{w} should be correct");
        }
        for w in ["citys", "dayes", "bakeed", "unwalk", "hapy"] {
            assert!(!d.check(w), "{w} should be wrong");
        }
        assert_eq!(d.suggest("hapy", 3).first().map(String::as_str), Some("happy"));
        assert_eq!(d.suggest("wakled", 3).first().map(String::as_str), Some("walked"));
        assert!(d.suggest("fones", 5).contains(&"phones".to_string()));
        assert!(d.suggest("Citys", 5).iter().all(|s| s.starts_with(char::is_uppercase)), "suggestions keep the capital");
    }

    #[test]
    fn words_and_grammar() {
        assert_eq!(words("Don't stop-now, 42 times").iter().map(|w| w.2.as_str()).collect::<Vec<_>>(), vec!["Don't", "stop-now", "42", "times"]);
        let mut d = Document::new_blank();
        let at = edit::start_of_doc(&d);
        edit::insert_text(&mut d, &at, "It is the the end.  next one", None);
        let mut sp = Speller::default();
        let issues = check_paragraph(&mut sp, &d, &Story::Body, &[0], true);
        let kinds: Vec<&str> = issues.iter().filter_map(|i| i.grammar.as_deref()).collect();
        assert!(kinds.contains(&"Repeated word"));
        assert!(kinds.contains(&"Extra spaces"));
        assert!(kinds.contains(&"Capitalize the first word of a sentence"));
    }

    #[test]
    fn accessibility_findings() {
        let mut d = Document::new_blank();
        let at = edit::start_of_doc(&d);
        edit::insert_text(&mut d, &at, "Title text", None);
        edit::format_paras(&mut d, &at, &at, &|ppr| edit::set_style(ppr, "Heading2"));
        d.insert_table_at_end_for_test();
        let issues = check_accessibility(&d);
        let titles: Vec<&str> = issues.iter().map(|i| i.title.as_str()).collect();
        assert!(titles.contains(&"Skipped heading level"), "{titles:?}");
        assert!(titles.contains(&"No header row specified"), "{titles:?}");
        assert!(titles.contains(&"Document title missing"), "{titles:?}");
    }

    #[test]
    fn system_english_if_installed() {
        let mut sp = Speller::default();
        if !sp.has_language("en-US") {
            return;
        }
        assert!(sp.ok("receive", "en-US"));
        assert!(!sp.ok("recieve", "en-US"));
        assert!(sp.suggest("recieve", "en-US").contains(&"receive".to_string()));
        assert_eq!(sp.suggest("speling", "en-US").first().map(String::as_str), Some("spelling"));
        assert_eq!(sp.suggest("tset", "en-US").first().map(String::as_str), Some("test"));
        if let Some(t) = Thesaurus::for_language("en-US") {
            assert!(t.lookup("happy").iter().any(|(_, s)| s.iter().any(|w| w == "glad")));
        }
    }

    #[test]
    fn bundled_greek_dictionary_works_without_the_system_one() {
        let t = std::time::Instant::now();
        let d = bundled_dictionary("el-GR").expect("bundled el_GR");
        assert!(d.check("καλημέρα") && d.check("Ελλάδα") && d.check("γράφουμε"));
        assert!(!d.check("καλημρα"));
        assert!(d.suggest("καλημρα", 8).contains(&"καλημέρα".to_string()));
        assert!(bundled_dictionary("el_CY").is_some() && bundled_dictionary("de-DE").is_none());
        assert!(available_languages().contains(&"el_GR".to_string()));
        eprintln!("bundled el_GR loaded and checked in {:?}", t.elapsed());
    }

    #[test]
    fn bundled_english_dictionary_works_without_the_system_one() {
        let d = bundled_dictionary("en-US").expect("bundled en_US");
        let bad: Vec<&str> = ["receive", "spelling", "Greece", "can't", "can’t", "Receive", "RECEIVE"].into_iter().filter(|w| !d.check(w)).collect();
        assert!(bad.is_empty(), "{bad:?}");
        assert!(!d.check("recieve") && !d.check("speling"));
        assert!(d.suggest("recieve", 8).contains(&"receive".to_string()));
        assert!(bundled_dictionary("en-GB").is_some() && bundled_dictionary("en").is_some());
        assert!(available_languages().contains(&"en_US".to_string()));
        let mut sp = Speller::default();
        assert!(sp.has_language("en-US"), "the English dictionary must always be available (bundled)");
    }

    #[test]
    fn custom_word_lists_are_portable() {
        // Ours / Hunspell personal dictionaries (UTF-8, flags, comments).
        let w = parse_word_list("\u{FEFF}# mine\nRustyDocumentWriter\nκαλημέρααα\nfoo/XY\n\n".as_bytes());
        assert_eq!(w, ["RustyDocumentWriter", "καλημέρααα", "foo"].iter().map(|s| s.to_string()).collect());
        // Word's CUSTOM.DIC (UTF-16 LE with BOM, CRLF).
        let mut b = vec![0xFF, 0xFE];
        b.extend("Ελλάδαα\r\negui\r\n".encode_utf16().flat_map(|u| u.to_le_bytes()));
        assert_eq!(parse_word_list(&b), ["Ελλάδαα", "egui"].iter().map(|s| s.to_string()).collect());
        // Adding keeps words another window added meanwhile, and the result reads back.
        let dir = std::env::temp_dir().join(format!("rdw-custom-{}", std::process::id()));
        let path = dir.join("custom.dic");
        add_to_word_list(&path, &["egui".into()]).unwrap();
        std::fs::write(&path, "egui\nkrilla\n").unwrap(); // the other window
        let all = add_to_word_list(&path, &["Ελλάδαα".into(), "bad\nword".into()]).unwrap();
        assert_eq!(all, read_word_list(&path));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "egui\nkrilla\nΕλλάδαα\n");
        let _ = std::fs::remove_dir_all(&dir);
        // A recheck forgets Ignore All but keeps the custom words.
        let mut sp = Speller::default();
        sp.custom.insert("krilla".into());
        sp.ignored.insert("recieve".into());
        assert!(sp.ok("recieve", "en-US"));
        sp.recheck();
        assert!(!sp.ok("recieve", "en-US") && sp.ok("krilla", "en-US"));
    }

    #[test]
    fn greek_is_checked_in_greek() {
        let mut sp = Speller::default();
        assert!(sp.has_language("el-GR"), "the Greek dictionary must always be available (bundled)");
        assert!(sp.ok("καλημέρα", "el-GR"));
        assert!(sp.ok("Καλημέρα", "el-GR"));
        assert!(!sp.ok("καλημρα", "el-GR"));
        assert!(sp.suggest("καλημρα", "el-GR").contains(&"καλημέρα".to_string()));
        // Greek typed into a document whose text is tagged English is still checked as Greek.
        let mut d = Document::new_blank();
        let at = edit::start_of_doc(&d);
        edit::insert_text(&mut d, &at, "Καλημέρα κόσμε, αυτό είναι ελληνικό κείμενο with some English words and a typo: καλημρα recieve.", None);
        let issues = check_paragraph(&mut sp, &d, &Story::Body, &[0], false);
        let words: Vec<(&str, &str)> = issues.iter().map(|i| (i.word.as_str(), i.lang.as_str())).collect();
        if sp.has_language("en-US") {
            assert_eq!(words, vec![("καλημρα", "el-GR"), ("recieve", "en-US")]);
        } else {
            assert_eq!(words, vec![("καλημρα", "el-GR")]);
        }
    }
}

#[cfg(test)]
impl Document {
    fn insert_table_at_end_for_test(&mut self) {
        let t = edit::new_table(2, 2, 9000);
        self.body.push(Block::Table(t));
        self.body.push(Block::Paragraph(crate::model::Paragraph::new()));
    }
}
