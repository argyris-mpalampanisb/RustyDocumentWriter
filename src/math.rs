//! Equations (Office Math, `m:oMath`): a math layout engine that draws OMML as page
//! items, plus conversion between OMML and a LaTeX-style linear form used by the
//! equation editor (`x=\frac{-b\pm\sqrt{b^{2}-4ac}}{2a}`).

use crate::fonts::FontDb;
use crate::layout::{Item, TextFx};
use crate::props::Color;
use crate::xml::{Element, Node};

/// Built-in equations (Insert ▸ Equation gallery): (name, LaTeX).
pub const GALLERY: &[(&str, &str)] = &[
    ("Area of Circle", r"A=\pi r^{2}"),
    ("Binomial Theorem", r"(x+a)^{n}=\sum_{k=0}^{n}\left(\begin{matrix}n\\k\end{matrix}\right)x^{k}a^{n-k}"),
    ("Expansion of a Sum", r"(1+x)^{n}=1+\frac{nx}{1!}+\frac{n(n-1)x^{2}}{2!}+\ldots"),
    ("Fourier Series", r"f(x)=a_{0}+\sum_{n=1}^{\infty}\left(a_{n}\cos\frac{n\pi x}{L}+b_{n}\sin\frac{n\pi x}{L}\right)"),
    ("Pythagorean Theorem", r"a^{2}+b^{2}=c^{2}"),
    ("Quadratic Formula", r"x=\frac{-b\pm\sqrt{b^{2}-4ac}}{2a}"),
    ("Taylor Expansion", r"e^{x}=1+\frac{x}{1!}+\frac{x^{2}}{2!}+\frac{x^{3}}{3!}+\ldots,\quad -\infty<x<\infty"),
    ("Trig Identity", r"\sin^{2}\alpha+\cos^{2}\alpha=1"),
];

const SYMBOLS: &[(&str, &str)] = &[
    ("alpha", "α"), ("beta", "β"), ("gamma", "γ"), ("delta", "δ"), ("epsilon", "ε"), ("varepsilon", "ε"), ("zeta", "ζ"), ("eta", "η"), ("theta", "θ"),
    ("iota", "ι"), ("kappa", "κ"), ("lambda", "λ"), ("mu", "μ"), ("nu", "ν"), ("xi", "ξ"), ("pi", "π"), ("rho", "ρ"), ("sigma", "σ"), ("tau", "τ"),
    ("upsilon", "υ"), ("phi", "φ"), ("varphi", "φ"), ("chi", "χ"), ("psi", "ψ"), ("omega", "ω"), ("Gamma", "Γ"), ("Delta", "Δ"), ("Theta", "Θ"),
    ("Lambda", "Λ"), ("Xi", "Ξ"), ("Pi", "Π"), ("Sigma", "Σ"), ("Phi", "Φ"), ("Psi", "Ψ"), ("Omega", "Ω"), ("infty", "∞"), ("pm", "±"),
    ("mp", "∓"), ("times", "×"), ("cdot", "⋅"), ("div", "÷"), ("le", "≤"), ("leq", "≤"), ("ge", "≥"), ("geq", "≥"), ("ne", "≠"), ("neq", "≠"),
    ("approx", "≈"), ("equiv", "≡"), ("sim", "∼"), ("propto", "∝"), ("to", "→"), ("rightarrow", "→"), ("leftarrow", "←"), ("Rightarrow", "⇒"),
    ("Leftarrow", "⇐"), ("leftrightarrow", "↔"), ("Leftrightarrow", "⇔"), ("partial", "∂"), ("nabla", "∇"), ("in", "∈"), ("notin", "∉"),
    ("subset", "⊂"), ("supset", "⊃"), ("subseteq", "⊆"), ("cup", "∪"), ("cap", "∩"), ("forall", "∀"), ("exists", "∃"), ("emptyset", "∅"),
    ("ldots", "…"), ("cdots", "⋯"), ("degree", "°"), ("circ", "∘"), ("angle", "∠"), ("perp", "⊥"), ("parallel", "∥"), ("neg", "¬"),
    ("wedge", "∧"), ("vee", "∨"), ("hbar", "ℏ"), ("ell", "ℓ"), ("quad", "\u{2003}"), (",", "\u{2009}"), ("{", "{"), ("}", "}"), ("%", "%"),
];

const FUNCS: &[&str] = &["sin", "cos", "tan", "cot", "sec", "csc", "arcsin", "arccos", "arctan", "sinh", "cosh", "tanh", "log", "ln", "exp", "max", "min", "det", "gcd"];
const NARY: &[(&str, char, bool)] = &[("sum", '∑', true), ("prod", '∏', true), ("coprod", '∐', true), ("int", '∫', false), ("iint", '∬', false), ("iiint", '∭', false), ("oint", '∮', false), ("bigcup", '⋃', true), ("bigcap", '⋂', true)];
const ACCENTS: &[(&str, char)] = &[("hat", '\u{0302}'), ("bar", '\u{0305}'), ("vec", '\u{20D7}'), ("dot", '\u{0307}'), ("ddot", '\u{0308}'), ("tilde", '\u{0303}')];

// ---------------------------------------------------------------------------
// LaTeX-style input → OMML

#[derive(Clone, Debug)]
enum Node2 {
    Text(String, bool),
    Frac(Vec<Node2>, Vec<Node2>),
    Scripts(Vec<Node2>, Option<Vec<Node2>>, Option<Vec<Node2>>),
    Sqrt(Option<Vec<Node2>>, Vec<Node2>),
    Nary(char, bool, Option<Vec<Node2>>, Option<Vec<Node2>>, Vec<Node2>),
    Delim(String, String, Vec<Node2>),
    Func(String, Vec<Node2>),
    Acc(char, Vec<Node2>),
    Bar(Vec<Node2>),
    LimLow(Vec<Node2>, Vec<Node2>),
    Matrix(Vec<Vec<Vec<Node2>>>),
}

struct P<'a> {
    c: Vec<char>,
    i: usize,
    _s: &'a str,
}

impl P<'_> {
    fn peek(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }
    fn skip_ws(&mut self) {
        while self.peek().is_some_and(|c| c == ' ') {
            self.i += 1;
        }
    }
    fn name(&mut self) -> String {
        let mut n = String::new();
        if self.peek().is_some_and(|c| !c.is_alphabetic()) {
            n.push(self.peek().unwrap());
            self.i += 1;
            return n;
        }
        while let Some(c) = self.peek().filter(|c| c.is_alphabetic()) {
            n.push(c);
            self.i += 1;
        }
        n
    }
    /// One argument: a {group} or a single atom.
    fn arg(&mut self) -> Vec<Node2> {
        self.skip_ws();
        if matches!(self.peek(), None | Some('}') | Some(']')) {
            return Vec::new();
        }
        if self.peek() == Some('{') {
            self.i += 1;
            let v = self.seq(&['}']);
            self.i += 1;
            v
        } else {
            self.atom().map(|a| vec![a]).unwrap_or_default()
        }
    }
    fn scripts(&mut self) -> (Option<Vec<Node2>>, Option<Vec<Node2>>) {
        let (mut sub, mut sup) = (None, None);
        loop {
            self.skip_ws();
            match self.peek() {
                Some('_') if sub.is_none() => {
                    self.i += 1;
                    sub = Some(self.arg());
                }
                Some('^') if sup.is_none() => {
                    self.i += 1;
                    sup = Some(self.arg());
                }
                _ => break,
            }
        }
        (sub, sup)
    }
    fn atom(&mut self) -> Option<Node2> {
        self.skip_ws();
        let c = self.peek()?;
        if c == '{' {
            self.i += 1;
            let v = self.seq(&['}']);
            self.i += 1;
            return Some(Node2::Delim(String::new(), String::new(), v));
        }
        if c != '\\' {
            self.i += 1;
            return Some(Node2::Text(c.to_string(), false));
        }
        self.i += 1;
        let n = self.name();
        Some(match n.as_str() {
            "frac" | "dfrac" | "tfrac" => {
                let a = self.arg();
                let b = self.arg();
                Node2::Frac(a, b)
            }
            "sqrt" => {
                self.skip_ws();
                let deg = if self.peek() == Some('[') {
                    self.i += 1;
                    let d = self.seq(&[']']);
                    self.i += 1;
                    Some(d)
                } else {
                    None
                };
                Node2::Sqrt(deg, self.arg())
            }
            "left" => {
                self.skip_ws();
                let beg = self.delim_char();
                let body = self.seq_until_right();
                let end = self.delim_char();
                Node2::Delim(beg, end, body)
            }
            "overline" => Node2::Bar(self.arg()),
            "lim" => {
                let (sub, _) = self.scripts();
                Node2::LimLow(vec![Node2::Text("lim".into(), true)], sub.unwrap_or_default())
            }
            "begin" => {
                let _env = self.arg();
                let rows = self.matrix();
                Node2::Matrix(rows)
            }
            "text" | "mathrm" => {
                let a = self.arg();
                let t: String = a.iter().map(|n| if let Node2::Text(t, _) = n { t.clone() } else { String::new() }).collect();
                Node2::Text(t, true)
            }
            _ => {
                if let Some(&(_, chr, und)) = NARY.iter().find(|x| x.0 == n) {
                    let (sub, sup) = self.scripts();
                    let body = self.arg();
                    return Some(Node2::Nary(chr, und, sub, sup, body));
                }
                if FUNCS.contains(&n.as_str()) {
                    // \sin^{2}\alpha: the power goes on the name.
                    let (sub, sup) = self.scripts();
                    let mut name = vec![Node2::Text(n.clone(), true)];
                    if sub.is_some() || sup.is_some() {
                        name = vec![Node2::Scripts(name, sub, sup)];
                    }
                    let body = self.arg();
                    return Some(Node2::Func(n_or(name), body));
                }
                if let Some(&(_, chr)) = ACCENTS.iter().find(|x| x.0 == n) {
                    return Some(Node2::Acc(chr, self.arg()));
                }
                match SYMBOLS.iter().find(|x| x.0 == n) {
                    Some((_, s)) => Node2::Text(s.to_string(), false),
                    None => Node2::Text(n, true),
                }
            }
        })
    }
    fn delim_char(&mut self) -> String {
        self.skip_ws();
        match self.peek() {
            Some('\\') => {
                self.i += 1;
                let n = self.name();
                match n.as_str() {
                    "{" | "lbrace" => "{".into(),
                    "}" | "rbrace" => "}".into(),
                    "langle" => "⟨".into(),
                    "rangle" => "⟩".into(),
                    "lfloor" => "⌊".into(),
                    "rfloor" => "⌋".into(),
                    "lceil" => "⌈".into(),
                    "rceil" => "⌉".into(),
                    "|" => "‖".into(),
                    _ => String::new(),
                }
            }
            Some('.') => {
                self.i += 1;
                String::new()
            }
            Some(c) => {
                self.i += 1;
                c.to_string()
            }
            None => String::new(),
        }
    }
    fn seq_until_right(&mut self) -> Vec<Node2> {
        let mut v = Vec::new();
        loop {
            self.skip_ws();
            if self.peek().is_none() {
                break;
            }
            if self.c[self.i..].starts_with(&['\\', 'r', 'i', 'g', 'h', 't']) {
                self.i += 6;
                break;
            }
            if let Some(a) = self.atom() {
                v.push(self.with_scripts(a));
            }
        }
        v
    }
    fn matrix(&mut self) -> Vec<Vec<Vec<Node2>>> {
        let mut rows = vec![vec![Vec::new()]];
        loop {
            self.skip_ws();
            if self.peek().is_none() {
                break;
            }
            if self.c[self.i..].starts_with(&['\\', 'e', 'n', 'd']) {
                self.i += 4;
                let _ = self.arg();
                break;
            }
            if self.peek() == Some('&') {
                self.i += 1;
                rows.last_mut().unwrap().push(Vec::new());
                continue;
            }
            if self.c[self.i..].starts_with(&['\\', '\\']) {
                self.i += 2;
                rows.push(vec![Vec::new()]);
                continue;
            }
            if let Some(a) = self.atom() {
                let a = self.with_scripts(a);
                rows.last_mut().unwrap().last_mut().unwrap().push(a);
            }
        }
        rows.retain(|r| r.iter().any(|c| !c.is_empty()));
        rows
    }
    fn with_scripts(&mut self, a: Node2) -> Node2 {
        let (sub, sup) = self.scripts();
        if sub.is_none() && sup.is_none() {
            a
        } else {
            Node2::Scripts(vec![a], sub, sup)
        }
    }
    fn seq(&mut self, stop: &[char]) -> Vec<Node2> {
        let mut v = Vec::new();
        loop {
            self.skip_ws();
            match self.peek() {
                None => break,
                Some(c) if stop.contains(&c) => break,
                _ => {}
            }
            if let Some(a) = self.atom() {
                v.push(self.with_scripts(a));
            }
        }
        v
    }
}

fn n_or(name: Vec<Node2>) -> String {
    // Function name nodes are rebuilt from the name string; scripts on the name are kept
    // by encoding them into a marker the OMML writer understands.
    match name.as_slice() {
        [Node2::Text(t, _)] => t.clone(),
        _ => format!("\u{1}{}", name_to_omml(&name)),
    }
}

fn name_to_omml(n: &[Node2]) -> String {
    nodes_omml(n)
}

fn run(t: &str, plain: bool) -> String {
    let esc = |t: &str| {
        let mut o = String::new();
        crate::xml::escape_text(t, &mut o);
        o
    };
    let sty = if plain { r#"<m:rPr><m:sty m:val="p"/></m:rPr>"# } else { "" };
    format!(r#"<m:r>{sty}<w:rPr><w:rFonts w:ascii="Cambria Math" w:hAnsi="Cambria Math"/></w:rPr><m:t xml:space="preserve">{}</m:t></m:r>"#, esc(t))
}

fn nodes_omml(v: &[Node2]) -> String {
    let mut s = String::new();
    // Merge adjacent text into one run.
    let mut buf = String::new();
    let mut buf_plain = false;
    let flush = |s: &mut String, buf: &mut String, plain: bool| {
        if !buf.is_empty() {
            s.push_str(&run(buf, plain));
            buf.clear();
        }
    };
    for n in v {
        if let Node2::Text(t, p) = n {
            if *p != buf_plain {
                flush(&mut s, &mut buf, buf_plain);
            }
            buf_plain = *p;
            buf.push_str(&t.replace('-', "−"));
            continue;
        }
        flush(&mut s, &mut buf, buf_plain);
        s.push_str(&node_omml(n));
    }
    flush(&mut s, &mut buf, buf_plain);
    s
}

fn e(tag: &str, v: &[Node2]) -> String {
    format!("<m:{tag}>{}</m:{tag}>", nodes_omml(v))
}

fn node_omml(n: &Node2) -> String {
    match n {
        Node2::Text(t, p) => run(t, *p),
        Node2::Frac(a, b) => format!("<m:f>{}{}</m:f>", e("num", a), e("den", b)),
        Node2::Scripts(b, sub, sup) => match (sub, sup) {
            (Some(s), Some(p)) => format!("<m:sSubSup>{}{}{}</m:sSubSup>", e("e", b), e("sub", s), e("sup", p)),
            (Some(s), None) => format!("<m:sSub>{}{}</m:sSub>", e("e", b), e("sub", s)),
            (None, Some(p)) => format!("<m:sSup>{}{}</m:sSup>", e("e", b), e("sup", p)),
            _ => nodes_omml(b),
        },
        Node2::Sqrt(deg, x) => match deg {
            Some(d) => format!("<m:rad>{}{}</m:rad>", e("deg", d), e("e", x)),
            None => format!(r#"<m:rad><m:radPr><m:degHide m:val="1"/></m:radPr><m:deg/>{}</m:rad>"#, e("e", x)),
        },
        Node2::Nary(chr, und, sub, sup, body) => {
            let mut pr = String::new();
            if *chr != '∫' {
                pr.push_str(&format!(r#"<m:chr m:val="{chr}"/>"#));
            }
            pr.push_str(&format!(r#"<m:limLoc m:val="{}"/>"#, if *und { "undOvr" } else { "subSup" }));
            if sub.is_none() {
                pr.push_str(r#"<m:subHide m:val="1"/>"#);
            }
            if sup.is_none() {
                pr.push_str(r#"<m:supHide m:val="1"/>"#);
            }
            format!("<m:nary><m:naryPr>{pr}</m:naryPr>{}{}{}</m:nary>", e("sub", sub.as_deref().unwrap_or(&[])), e("sup", sup.as_deref().unwrap_or(&[])), e("e", body))
        }
        Node2::Delim(b, en, x) if b.is_empty() && en.is_empty() => nodes_omml(x),
        Node2::Delim(b, en, x) => {
            let esc = |c: &str| c.replace('<', "&lt;").replace('>', "&gt;");
            let mut pr = String::new();
            if b != "(" {
                pr.push_str(&format!(r#"<m:begChr m:val="{}"/>"#, esc(b)));
            }
            if en != ")" {
                pr.push_str(&format!(r#"<m:endChr m:val="{}"/>"#, esc(en)));
            }
            let pr = if pr.is_empty() { String::new() } else { format!("<m:dPr>{pr}</m:dPr>") };
            format!("<m:d>{pr}{}</m:d>", e("e", x))
        }
        Node2::Func(name, x) => {
            let fname = match name.strip_prefix('\u{1}') {
                Some(o) => o.to_string(),
                None => run(name, true),
            };
            format!("<m:func><m:fName>{fname}</m:fName>{}</m:func>", e("e", x))
        }
        Node2::Acc(chr, x) => format!(r#"<m:acc><m:accPr><m:chr m:val="{chr}"/></m:accPr>{}</m:acc>"#, e("e", x)),
        Node2::Bar(x) => format!(r#"<m:bar><m:barPr><m:pos m:val="top"/></m:barPr>{}</m:bar>"#, e("e", x)),
        Node2::LimLow(b, l) => format!("<m:limLow>{}{}</m:limLow>", e("e", b), e("lim", l)),
        Node2::Matrix(rows) => {
            let r: String = rows.iter().map(|row| format!("<m:mr>{}</m:mr>", row.iter().map(|c| e("e", c)).collect::<String>())).collect();
            format!("<m:m>{r}</m:m>")
        }
    }
}

/// LaTeX-style text → an `m:oMath` element (or `m:oMathPara` holding one, for display).
pub fn latex_to_omml(src: &str, display: bool) -> Element {
    let mut p = P { c: src.chars().collect(), i: 0, _s: src };
    let nodes = p.seq(&[]);
    let inner = format!("<m:oMath>{}</m:oMath>", nodes_omml(&nodes));
    let x = if display { format!("<m:oMathPara>{inner}</m:oMathPara>") } else { inner };
    let wrapped = format!(r#"<x xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{x}</x>"#);
    let mut e = crate::xml::parse_str(&wrapped).map(|d| d.root.elements().next().cloned().unwrap()).unwrap_or_else(|_| Element::new("m:oMath"));
    e.attrs.retain(|(k, _)| !k.starts_with("xmlns"));
    e
}

// ---------------------------------------------------------------------------
// OMML → LaTeX-style text (for editing)

fn val(e: Option<&Element>) -> Option<String> {
    e.and_then(|x| x.attr("m:val")).map(str::to_string)
}

fn kids(e: Option<&Element>) -> String {
    e.map(|x| x.elements().map(to_latex).collect::<String>()).unwrap_or_default()
}

fn group(s: String) -> String {
    let t = s.trim();
    // A single command (\alpha, \sin) needs no braces.
    let one_cmd = t.starts_with('\\') && t.len() > 1 && t[1..].chars().all(|c| c.is_ascii_alphabetic());
    if t.chars().count() == 1 || one_cmd { t.to_string() } else { format!("{{{t}}}") }
}

fn to_latex(e: &Element) -> String {
    let c = |n: &str| e.child_local(n);
    match e.local() {
        "r" => {
            let t: String = e.elements().filter(|x| x.local() == "t").map(|x| x.text()).collect();
            let mut out = String::new();
            for ch in t.chars() {
                match SYMBOLS.iter().find(|s| s.1.starts_with(ch) && s.1.chars().count() == 1 && s.0.chars().all(|c| c.is_alphabetic())) {
                    Some((name, _)) => out.push_str(&format!("\\{name} ")),
                    None => out.push(if ch == '−' { '-' } else { ch }),
                }
            }
            let plain = e.child_local("rPr").and_then(|p| p.child_local("sty")).and_then(|s| s.attr("m:val")) == Some("p");
            if plain && t.chars().count() > 1 && FUNCS.contains(&t.as_str()) {
                format!("\\{t} ")
            } else if plain && t.chars().count() > 1 {
                format!("\\text{{{t}}}")
            } else {
                out
            }
        }
        "f" => format!("\\frac{{{}}}{{{}}}", kids(c("num")), kids(c("den"))),
        "sSup" => format!("{}^{}", group(kids(c("e"))), group(kids(c("sup")))),
        "sSub" => format!("{}_{}", group(kids(c("e"))), group(kids(c("sub")))),
        "sSubSup" => format!("{}_{}^{}", group(kids(c("e"))), group(kids(c("sub"))), group(kids(c("sup")))),
        "rad" => {
            let hide = c("radPr").and_then(|p| p.child_local("degHide")).is_some_and(|d| d.attr("m:val").is_none_or(|v| v == "1" || v == "on"));
            let deg = kids(c("deg"));
            if hide || deg.is_empty() { format!("\\sqrt{{{}}}", kids(c("e"))) } else { format!("\\sqrt[{deg}]{{{}}}", kids(c("e"))) }
        }
        "nary" => {
            let pr = c("naryPr");
            let chr = val(pr.and_then(|p| p.child_local("chr"))).and_then(|s| s.chars().next()).unwrap_or('∫');
            let name = NARY.iter().find(|n| n.1 == chr).map(|n| n.0).unwrap_or("int");
            let hidden = |n: &str| pr.and_then(|p| p.child_local(n)).is_some_and(|d| d.attr("m:val").is_none_or(|v| v == "1" || v == "on"));
            let mut s = format!("\\{name}");
            if !hidden("subHide") {
                s.push_str(&format!("_{}", group(kids(c("sub")))));
            }
            if !hidden("supHide") {
                s.push_str(&format!("^{}", group(kids(c("sup")))));
            }
            format!("{s}{{{}}}", kids(c("e")))
        }
        "d" => {
            let pr = c("dPr");
            let b = val(pr.and_then(|p| p.child_local("begChr"))).unwrap_or_else(|| "(".into());
            let en = val(pr.and_then(|p| p.child_local("endChr"))).unwrap_or_else(|| ")".into());
            let inner: Vec<String> = e.elements().filter(|x| x.local() == "e").map(|x| x.elements().map(to_latex).collect()).collect();
            let fix = |d: &str| match d {
                "{" => "\\{".to_string(),
                "}" => "\\}".to_string(),
                "" => ".".to_string(),
                o => o.to_string(),
            };
            format!("\\left{}{}\\right{}", fix(&b), inner.join(","), fix(&en))
        }
        "func" => {
            let name = kids(c("fName"));
            format!("{} {}", name.trim(), group(kids(c("e"))))
        }
        "acc" => {
            let chr = val(c("accPr").and_then(|p| p.child_local("chr"))).and_then(|s| s.chars().next()).unwrap_or('\u{0302}');
            let name = ACCENTS.iter().find(|a| a.1 == chr).map(|a| a.0).unwrap_or("hat");
            format!("\\{name}{{{}}}", kids(c("e")))
        }
        "bar" => format!("\\overline{{{}}}", kids(c("e"))),
        "limLow" => format!("{}_{}", kids(c("e")).replace("\\text{lim}", "\\lim"), group(kids(c("lim")))),
        "m" => {
            let rows: Vec<String> = e.elements().filter(|x| x.local() == "mr").map(|r| r.elements().filter(|x| x.local() == "e").map(|x| x.elements().map(to_latex).collect::<String>()).collect::<Vec<_>>().join("&")).collect();
            format!("\\begin{{matrix}}{}\\end{{matrix}}", rows.join("\\\\"))
        }
        "oMath" | "oMathPara" | "e" | "num" | "den" | "sub" | "sup" | "box" | "borderBox" => e.elements().map(to_latex).collect(),
        _ => String::new(),
    }
}

/// The LaTeX-style text of an equation (`m:oMath` or `m:oMathPara`).
pub fn omml_to_latex(e: &Element) -> String {
    to_latex(e).trim().to_string()
}

// ---------------------------------------------------------------------------
// Layout

/// A laid-out piece of math: items relative to (left, baseline).
#[derive(Default)]
struct MBox {
    w: f32,
    asc: f32,
    desc: f32,
    items: Vec<Item>,
}

impl MBox {
    fn add(&mut self, mut b: MBox, dx: f32, dy: f32) {
        for it in b.items.iter_mut() {
            it.translate(dx, dy);
        }
        self.items.append(&mut b.items);
        self.asc = self.asc.max(b.asc - dy);
        self.desc = self.desc.max(b.desc + dy);
    }
    /// Append `b` to the right (same baseline).
    fn push(&mut self, b: MBox) {
        let x = self.w;
        self.w += b.w;
        self.add(b, x, 0.0);
    }
}

struct Math<'a> {
    fonts: &'a FontDb,
    color: Color,
}

/// Mathematical italic for Latin letters (U+1D434…), as Cambria Math shows variables.
fn math_italic(c: char) -> char {
    match c {
        'h' => 'ℎ',
        'a'..='z' => char::from_u32(0x1D44E + (c as u32 - 'a' as u32)).unwrap_or(c),
        'A'..='Z' => char::from_u32(0x1D434 + (c as u32 - 'A' as u32)).unwrap_or(c),
        _ => c,
    }
}

impl Math<'_> {
    fn font(&self) -> crate::fonts::FontMatch {
        self.fonts.resolve("Cambria Math", false, false)
    }

    fn text(&self, s: &str, size: f32, plain: bool) -> MBox {
        let fm = self.font();
        let mut b = MBox { asc: size * 0.72, desc: size * 0.24, ..Default::default() };
        let mut glyphs = Vec::new();
        let mut chars = Vec::new();
        let mut x = 0.0;
        let multi_letter = s.chars().filter(|c| c.is_alphabetic()).count() > 1 && s.chars().all(|c| c.is_alphabetic());
        for ch in s.chars() {
            let space = match ch {
                '+' | '−' | '±' | '∓' | '×' | '÷' | '⋅' | '∘' | '∪' | '∩' => 0.22,
                '=' | '<' | '>' | '≤' | '≥' | '≠' | '≈' | '≡' | '∼' | '→' | '←' | '⇒' | '⇔' | '∈' | '∉' | '⊂' | '⊆' | '∝' => 0.28,
                _ => 0.0,
            };
            let shown = if plain || multi_letter { ch } else { math_italic(ch) };
            let (mut g, mut adv) = fm.font.glyph(shown);
            let mut font = fm.font.clone();
            if g.0 == 0 && shown != ch {
                (g, adv) = fm.font.glyph(ch);
            }
            if g.0 == 0
                && let Some(f) = self.fonts.fallback_for(ch, false, false)
            {
                font = f.font.clone();
                (g, adv) = font.glyph(ch);
            }
            x += space * size;
            if !std::sync::Arc::ptr_eq(&font, &fm.font) {
                // A glyph from a fallback font gets its own item.
                b.items.push(Item::Glyphs { font: font.clone(), size, color: self.color, y: 0.0, glyphs: vec![(g, x)], chars: vec![shown], synth_bold: false, synth_italic: false, scale_x: 1.0, fx: TextFx::default() });
            } else if ch != ' ' {
                glyphs.push((g, x));
                chars.push(shown);
            }
            x += adv * size / font.upm + space * size;
            if ch == ',' {
                x += 0.17 * size;
            }
        }
        if !glyphs.is_empty() {
            b.items.push(Item::Glyphs { font: fm.font.clone(), size, color: self.color, y: 0.0, glyphs, chars, synth_bold: false, synth_italic: false, scale_x: 1.0, fx: TextFx::default() });
        }
        b.w = x;
        b
    }

    fn seq(&self, e: Option<&Element>, size: f32) -> MBox {
        let mut b = MBox { asc: size * 0.72, desc: size * 0.24, ..Default::default() };
        if let Some(e) = e {
            for c in e.elements() {
                b.push(self.node(c, size));
            }
        }
        b
    }

    /// A glyph stretched vertically to `h` (delimiters, radicals), centred on `mid` (y offset from baseline).
    fn stretched(&self, ch: char, size: f32, h: f32, mid: f32) -> MBox {
        let fm = self.font();
        let (g, adv) = fm.font.glyph(ch);
        let natural = size * 1.0;
        let sy = (h / natural).max(1.0);
        let w = adv * size / fm.font.upm;
        // Centre the glyph (whose middle sits ~0.25em above its baseline) on `mid`.
        let base_y = mid + 0.25 * size * sy;
        let m = [1.0, 0.0, 0.0, sy, 0.0, base_y];
        MBox { w, asc: h / 2.0 - mid, desc: h / 2.0 + mid, items: vec![Item::TextArt { font: fm.font.clone(), size, color: self.color, alpha: 1.0, glyphs: vec![(g, 0.0)], chars: vec![ch], m }] }
    }

    fn node(&self, e: &Element, size: f32) -> MBox {
        let c = |n: &str| e.child_local(n);
        let axis = -0.25 * size;
        let small = size * 0.7;
        match e.local() {
            "r" => {
                let t: String = e.elements().filter(|x| x.local() == "t").map(|x| x.text()).collect();
                let plain = e.child_local("rPr").and_then(|p| p.child_local("sty")).and_then(|s| s.attr("m:val")).is_some_and(|v| v == "p")
                    || e.child_local("rPr").and_then(|p| p.child_local("nor")).is_some();
                self.text(&t, size, plain)
            }
            "f" => {
                let s2 = if size > 9.0 { size * 0.92 } else { size };
                let num = self.seq(c("num"), s2);
                let den = self.seq(c("den"), s2);
                let w = num.w.max(den.w) + size * 0.2;
                let t = (size * 0.05).max(0.5);
                let mut b = MBox { w, ..Default::default() };
                let gap = size * 0.12;
                let ny = axis - t / 2.0 - gap - num.desc;
                let dy = axis + t / 2.0 + gap + den.asc;
                let (nw, dw) = (num.w, den.w);
                b.add(num, (w - nw) / 2.0, ny);
                b.add(den, (w - dw) / 2.0, dy);
                b.items.push(Item::Rect { x: size * 0.05, y: axis - t / 2.0, w: w - size * 0.1, h: t, color: self.color });
                b.w += size * 0.08;
                b
            }
            "sSup" | "sSub" | "sSubSup" => {
                let mut b = self.seq(c("e"), size);
                let x = b.w;
                let sup = c("sup").map(|s| self.seq(Some(s), small));
                let sub = c("sub").map(|s| self.seq(Some(s), small));
                let mut extra = 0.0f32;
                if let Some(s) = sup {
                    let w = s.w;
                    let dy = -(b.asc * 0.55).max(size * 0.38);
                    b.add(s, x + size * 0.03, dy);
                    extra = extra.max(w);
                }
                if let Some(s) = sub {
                    let w = s.w;
                    b.add(s, x + size * 0.02, size * 0.22 + b.desc * 0.1);
                    extra = extra.max(w);
                }
                b.w = x + extra + size * 0.06;
                b
            }
            "rad" => {
                let body = self.seq(c("e"), size);
                let hide = c("radPr").and_then(|p| p.child_local("degHide")).is_some_and(|d| d.attr("m:val").is_none_or(|v| v == "1" || v == "on"));
                let deg = c("deg").filter(|d| !hide && d.elements().next().is_some()).map(|d| self.seq(Some(d), size * 0.5));
                let pad = size * 0.12;
                let top = -(body.asc + pad);
                let bottom = body.desc;
                let lead = deg.as_ref().map(|d| d.w * 0.6).unwrap_or(0.0);
                let x0 = lead;
                let tick = size * 0.5;
                let mut b = MBox { w: 0.0, asc: -top + size * 0.05, desc: bottom, items: Vec::new() };
                // The radical sign: a small tick, down to the bottom, up to the top, then the bar.
                let pts = vec![(x0, axis + size * 0.05), (x0 + tick * 0.25, axis - size * 0.02), (x0 + tick * 0.55, bottom), (x0 + tick, top), (x0 + tick + body.w + size * 0.1, top)];
                b.items.push(Item::Path { pts, closed: false, fill: None, stroke: Some((self.color, (size * 0.05).max(0.5))) });
                let bw = body.w;
                b.add(body, x0 + tick + size * 0.05, 0.0);
                if let Some(d) = deg {
                    b.add(d, 0.0, axis - size * 0.15);
                }
                b.w = x0 + tick + bw + size * 0.15;
                b
            }
            "nary" => {
                let pr = c("naryPr");
                let chr = pr.and_then(|p| p.child_local("chr")).and_then(|x| x.attr("m:val")).and_then(|s| s.chars().next()).unwrap_or('∫');
                let und = pr.and_then(|p| p.child_local("limLoc")).and_then(|x| x.attr("m:val")).map(|v| v == "undOvr").unwrap_or(chr != '∫' && chr != '∮');
                let hidden = |n: &str| pr.and_then(|p| p.child_local(n)).is_some_and(|d| d.attr("m:val").is_none_or(|v| v == "1" || v == "on"));
                let op_size = size * 1.4;
                let op = self.text(&chr.to_string(), op_size, true);
                let sub = (!hidden("subHide")).then(|| self.seq(c("sub"), small)).filter(|s| s.w > 0.0);
                let sup = (!hidden("supHide")).then(|| self.seq(c("sup"), small)).filter(|s| s.w > 0.0);
                let mut b = MBox::default();
                // Centre the operator on the math axis.
                let op_dy = axis + (op.asc - op.desc) / 2.0 - op_size * 0.05;
                if und {
                    let w = op.w.max(sub.as_ref().map(|s| s.w).unwrap_or(0.0)).max(sup.as_ref().map(|s| s.w).unwrap_or(0.0));
                    let (oa, od, ow) = (op.asc, op.desc, op.w);
                    b.add(op, (w - ow) / 2.0, op_dy);
                    if let Some(s) = sup {
                        let (sw, sd) = (s.w, s.desc);
                        b.add(s, (w - sw) / 2.0, op_dy - oa - sd - size * 0.05);
                    }
                    if let Some(s) = sub {
                        let (sw, sa) = (s.w, s.asc);
                        b.add(s, (w - sw) / 2.0, op_dy + od + sa + size * 0.02);
                    }
                    b.w = w + size * 0.12;
                } else {
                    let (oa, od, ow) = (op.asc, op.desc, op.w);
                    b.add(op, 0.0, op_dy);
                    let mut extra = 0.0f32;
                    if let Some(s) = sup {
                        extra = extra.max(s.w);
                        b.add(s, ow, op_dy - oa * 0.7);
                    }
                    if let Some(s) = sub {
                        extra = extra.max(s.w);
                        b.add(s, ow * 0.7, op_dy + od * 0.8);
                    }
                    b.w = ow + extra + size * 0.12;
                }
                let body = self.seq(c("e"), size);
                b.push(body);
                b
            }
            "d" => {
                let pr = c("dPr");
                let beg = pr.and_then(|p| p.child_local("begChr")).and_then(|x| x.attr("m:val")).map(str::to_string).unwrap_or_else(|| "(".into());
                let end = pr.and_then(|p| p.child_local("endChr")).and_then(|x| x.attr("m:val")).map(str::to_string).unwrap_or_else(|| ")".into());
                let sep = pr.and_then(|p| p.child_local("sepChr")).and_then(|x| x.attr("m:val")).map(str::to_string).unwrap_or_else(|| "|".into());
                let mut inner = MBox { asc: size * 0.72, desc: size * 0.24, ..Default::default() };
                for (k, part) in e.elements().filter(|x| x.local() == "e").enumerate() {
                    if k > 0 {
                        inner.push(self.text(&sep, size, true));
                    }
                    inner.push(self.seq(Some(part), size));
                }
                let h = (inner.asc + inner.desc).max(size) + size * 0.1;
                let mid = (inner.desc - inner.asc) / 2.0;
                let mut b = MBox::default();
                if let Some(ch) = beg.chars().next() {
                    b.push(self.stretched(ch, size, h, mid));
                }
                b.push(inner);
                if let Some(ch) = end.chars().next() {
                    b.push(self.stretched(ch, size, h, mid));
                }
                b
            }
            "func" => {
                let mut b = self.seq(c("fName"), size);
                b.w += size * 0.17;
                b.push(self.seq(c("e"), size));
                b
            }
            "acc" | "bar" => {
                let body = self.seq(c("e"), size);
                let mut b = MBox { w: body.w, ..Default::default() };
                let top = -body.asc - size * 0.08;
                if e.local() == "bar" || c("accPr").and_then(|p| p.child_local("chr")).and_then(|x| x.attr("m:val")) == Some("\u{0305}") {
                    b.items.push(Item::Rect { x: 0.0, y: top - size * 0.05, w: body.w, h: (size * 0.05).max(0.5), color: self.color });
                } else {
                    let chr = c("accPr").and_then(|p| p.child_local("chr")).and_then(|x| x.attr("m:val")).and_then(|s| s.chars().next()).unwrap_or('\u{0302}');
                    let shown = match chr {
                        '\u{0302}' => '^',
                        '\u{0303}' => '~',
                        '\u{0307}' => '˙',
                        '\u{0308}' => '¨',
                        '\u{20D7}' => '→',
                        o => o,
                    };
                    let a = self.text(&shown.to_string(), size * 0.8, true);
                    let aw = a.w;
                    b.add(a, (body.w - aw) / 2.0, top + size * 0.45);
                }
                b.asc = body.asc + size * 0.25;
                b.add(body, 0.0, 0.0);
                b
            }
            "limLow" | "limUpp" => {
                let base = self.seq(c("e"), size);
                let lim = self.seq(c("lim"), small);
                let w = base.w.max(lim.w);
                let mut b = MBox { w: w + size * 0.12, ..Default::default() };
                let (ba, bd, bw, la, ld, lw) = (base.asc, base.desc, base.w, lim.asc, lim.desc, lim.w);
                b.add(base, (w - bw) / 2.0, 0.0);
                let dy = if e.local() == "limLow" { bd + la } else { -ba - ld };
                b.add(lim, (w - lw) / 2.0, dy);
                b
            }
            "m" => {
                let rows: Vec<Vec<MBox>> = e.elements().filter(|x| x.local() == "mr").map(|r| r.elements().filter(|x| x.local() == "e").map(|x| self.seq(Some(x), size)).collect()).collect();
                let ncol = rows.iter().map(|r| r.len()).max().unwrap_or(0);
                let mut colw = vec![0.0f32; ncol];
                for r in &rows {
                    for (k, c) in r.iter().enumerate() {
                        colw[k] = colw[k].max(c.w);
                    }
                }
                let gap = size * 0.6;
                let heights: Vec<(f32, f32)> = rows.iter().map(|r| (r.iter().map(|c| c.asc).fold(size * 0.72, f32::max), r.iter().map(|c| c.desc).fold(size * 0.24, f32::max))).collect();
                let total: f32 = heights.iter().map(|h| h.0 + h.1).sum::<f32>() + size * 0.2 * (rows.len().max(1) - 1) as f32;
                let mut y = axis - total / 2.0;
                let mut b = MBox::default();
                for (r, (a, d)) in rows.into_iter().zip(heights) {
                    y += a;
                    let mut x = 0.0;
                    for (k, c) in r.into_iter().enumerate() {
                        let cw = c.w;
                        b.add(c, x + (colw[k] - cw) / 2.0, y);
                        x += colw[k] + gap;
                    }
                    y += d + size * 0.2;
                }
                b.w = colw.iter().sum::<f32>() + gap * (ncol.max(1) - 1) as f32;
                b
            }
            "eqArr" => {
                let rows: Vec<MBox> = e.elements().filter(|x| x.local() == "e").map(|x| self.seq(Some(x), size)).collect();
                let mut b = MBox::default();
                let mut y = 0.0;
                for (k, r) in rows.into_iter().enumerate() {
                    if k > 0 {
                        y += r.asc + size * 0.3;
                    }
                    let (w, d) = (r.w, r.desc);
                    b.add(r, 0.0, y);
                    b.w = b.w.max(w);
                    y += d;
                }
                b
            }
            "rPr" | "ctrlPr" | "oMathParaPr" | "argPr" => MBox::default(),
            _ => self.seq(Some(e), size),
        }
    }
}

/// Lay out an equation (`m:oMath` / `m:oMathPara`) at `size`: (items relative to the
/// top-left, width, height, descent below the baseline).
pub fn layout(e: &Element, fonts: &FontDb, size: f32, color: Color) -> (Vec<Item>, f32, f32, f32) {
    let m = Math { fonts, color };
    let mut b = MBox::default();
    if e.local() == "oMathPara" {
        for (k, o) in e.elements().filter(|x| x.local() == "oMath").enumerate() {
            if k > 0 {
                b.w += size;
            }
            b.push(m.seq(Some(o), size));
        }
    } else {
        b = m.seq(Some(e), size);
    }
    let (asc, desc) = (b.asc + size * 0.05, b.desc + size * 0.05);
    for it in b.items.iter_mut() {
        it.translate(0.0, asc);
    }
    (b.items, b.w, asc + desc, desc)
}

/// An element is an equation.
pub fn is_math(e: &Element) -> bool {
    matches!(e.local(), "oMath" | "oMathPara") && e.name.starts_with("m:")
}

/// Remove nodes that aren't elements (pretty-printing whitespace) from a parsed equation.
pub fn tidy(e: &mut Element) {
    let keep_text = e.local() == "t";
    e.children.retain(|n| keep_text || !matches!(n, Node::Text(t) if t.trim().is_empty()));
    for c in e.elements_mut() {
        tidy(c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latex_round_trip() {
        for (_, src) in GALLERY {
            let e = latex_to_omml(src, false);
            let back = omml_to_latex(&e);
            let again = latex_to_omml(&back, false);
            assert_eq!(e.to_xml(), again.to_xml(), "{src} -> {back}");
        }
        let e = latex_to_omml(r"x=\frac{-b\pm\sqrt{b^{2}-4ac}}{2a}", true);
        let x = e.to_xml();
        assert!(x.starts_with("<m:oMathPara>") && x.contains("<m:f>") && x.contains("<m:rad>") && x.contains("<m:sSup>"), "{x}");
    }

    #[test]
    fn layout_stacks_fractions() {
        let fonts = FontDb::load_system();
        let flat = latex_to_omml("ab", false);
        let frac = latex_to_omml(r"\frac{a}{b}", false);
        let (_, _, h1, _) = layout(&flat, &fonts, 11.0, Color::BLACK);
        let (items, w, h2, d2) = layout(&frac, &fonts, 11.0, Color::BLACK);
        assert!(h2 > h1 * 1.5 && d2 > 3.0, "fraction is taller: {h1} {h2}");
        assert!(w > 0.0 && items.iter().any(|i| matches!(i, Item::Rect { .. })), "fraction bar");
        for (_, src) in GALLERY {
            let (items, w, h, _) = layout(&latex_to_omml(src, true), &fonts, 11.0, Color::BLACK);
            assert!(!items.is_empty() && w > 10.0 && h > 8.0, "{src}");
        }
    }
}
