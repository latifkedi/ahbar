//! LaTeX formulas inside prose: finding them, and drawing a small subset of LaTeX as native MathML
//! (web pages) or as plain Unicode text (e-mail, Telegram). `latexToMathml` in app.js mirrors it.

use crate::guardrails::is_likely_latex_math;

/// Nesting beyond this is not drawn; it only occurs in broken or hostile input.
const MAX_DEPTH: usize = 24;
/// Longer than this (in UTF-16 units, as app.js counts), it is a paragraph between two stray delimiters, not a formula.
const MAX_LEN: usize = 1_000;

/// A piece of prose, or a formula found in it.
#[derive(Debug, PartialEq, Eq)]
pub enum Segment<'a> {
    Text(String),
    /// `raw` includes the delimiters, `expr` does not.
    Math { raw: &'a str, expr: &'a str, display: bool },
}

/// Splits text at `$...$`, `$$...$$`, `\(...\)` and `\[...\]`. Amounts of money, `\$` and
/// delimiters without a partner stay text.
pub fn split_math(input: &str) -> Vec<Segment<'_>> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut i = 0;
    while i < input.len() {
        let rest = &input[i..];
        if rest.starts_with("\\$") {
            text.push('$');
            i += 2;
            continue;
        }
        let found = [("\\(", "\\)", false), ("\\[", "\\]", true), ("$$", "$$", true), ("$", "$", false)]
            .into_iter()
            .find(|(open, _, _)| rest.starts_with(open))
            .and_then(|(open, close, display)| {
                let len = find_unescaped(&rest[open.len()..], close)?;
                let expr = &rest[open.len()..open.len() + len];
                let raw = &rest[..open.len() + len + close.len()];
                // "$5M-$10M": the second sign starts another amount.
                let amount = expr.starts_with(|c: char| c.is_ascii_digit())
                    && rest[raw.len()..].starts_with(|c: char| c.is_ascii_digit());
                let is_math = open != "$" || (is_likely_latex_math(expr) && !amount);
                (is_math && expr.encode_utf16().count() <= MAX_LEN && !expr.trim().is_empty()).then_some((raw, expr, display))
            });
        if let Some((raw, expr, display)) = found {
            if !text.is_empty() {
                out.push(Segment::Text(std::mem::take(&mut text)));
            }
            out.push(Segment::Math { raw, expr, display });
            i += raw.len();
        } else if let Some(c) = rest.chars().next() {
            text.push(c);
            i += c.len_utf8();
        }
    }
    if !text.is_empty() {
        out.push(Segment::Text(text));
    }
    out
}

/// Byte offset of `close`, skipping `\x` pairs that are not themselves the delimiter.
fn find_unescaped(s: &str, close: &str) -> Option<usize> {
    let mut chars = s.char_indices();
    while let Some((at, c)) = chars.next() {
        if s[at..].starts_with(close) {
            return Some(at);
        }
        if c == '\\' {
            chars.next();
        }
    }
    None
}

/// Prose with formulas as safe HTML. Everything outside a formula is escaped.
pub fn latex_to_html_math(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 64);
    for segment in split_math(input) {
        match segment {
            Segment::Text(text) => push_escaped(&mut out, &text),
            Segment::Math { expr, display, .. } => {
                out.push_str(if display {
                    "<math display=\"block\" class=\"m m-block\">"
                } else {
                    "<math display=\"inline\" class=\"m\">"
                });
                to_mathml(&parse(expr), &mut out);
                out.push_str("</math>");
            }
        }
    }
    out
}

/// Prose with formulas as plain Unicode: mail clients and Telegram do not draw MathML.
pub fn latex_to_email_unicode(input: &str) -> String {
    split_math(input)
        .into_iter()
        .map(|segment| match segment {
            Segment::Text(text) => prose_commands_to_unicode(&text),
            Segment::Math { expr, .. } => plain(&parse(expr)).trim().to_string(),
        })
        .collect()
}

/// Feeds also carry bare commands outside any delimiter ("grows \times 10"); unknown ones stay.
fn prose_commands_to_unicode(text: &str) -> String {
    if !text.contains('\\') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let name_len = after.bytes().take_while(u8::is_ascii_alphabetic).count();
        let (name, tail) = after.split_at(name_len);
        rest = tail;
        let group = tail.strip_prefix('{').and_then(|t| t.split_once('}'));
        match (name, group) {
            ("left" | "right", _) => {}
            (
                "mathbb" | "mathcal" | "text" | "emph" | "textit" | "textbf" | "textrm" | "textsf" | "texttt" | "textsc",
                Some((inner, tail)),
            ) => {
                out.push_str(&plain(&parse(&format!("\\{name}{{{inner}}}"))));
                rest = tail;
            }
            ("", _) if tail.starts_with('%') => {}
            _ => match symbol(name) {
                Some(s) => out.push_str(s),
                None => {
                    out.push('\\');
                    out.push_str(name);
                }
            },
        }
    }
    out.push_str(rest);
    out
}

fn push_escaped(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
}

#[derive(Debug)]
enum Node {
    /// Blank in the source: nothing in MathML, a blank in plain text.
    Space,
    /// A command that only concerns print layout: `\left`.
    Nothing,
    Ident(String),
    Number(String),
    Operator(String),
    Text(String),
    /// Name of a function or of a command this subset does not know: `\log`. The flags say on
    /// which sides a thin space separates it from its neighbours.
    Word(String, bool, bool),
    Row(Vec<Node>),
    Fraction { over: Box<Node>, under: Box<Node>, line: bool },
    Root(Box<Node>),
    Accent(Box<Node>, Accent),
    Script { base: Box<Node>, sub: Vec<Node>, sup: Vec<Node> },
}

/// Mark over a letter: its own sign for MathML, the combining character for plain text.
type Accent = (&'static str, char);

fn accent(name: &str) -> Option<Accent> {
    Some(match name {
        "tilde" | "widetilde" => ("~", '\u{303}'),
        "bar" | "overline" => ("¯", '\u{304}'),
        "hat" | "widehat" => ("^", '\u{302}'),
        "dot" => ("˙", '\u{307}'),
        "ddot" => ("¨", '\u{308}'),
        "vec" => ("→", '\u{20d7}'),
        _ => return None,
    })
}

fn symbol(name: &str) -> Option<&'static str> {
    Some(match name {
        "times" => "×", "cdot" => "·", "le" | "leq" | "leqslant" => "≤", "ge" | "geq" | "geqslant" => "≥",
        "ne" | "neq" => "≠", "approx" => "≈", "sim" => "∼", "simeq" => "≃", "cong" => "≅", "equiv" => "≡",
        "propto" => "∝", "ll" => "≪", "gg" => "≫", "lesssim" => "≲", "gtrsim" => "≳",
        "to" | "rightarrow" | "longrightarrow" => "→", "leftarrow" => "←", "mapsto" => "↦", "Rightarrow" => "⇒",
        "leftrightarrow" => "↔", "infty" => "∞", "pm" => "±", "mp" => "∓", "in" => "∈", "notin" => "∉",
        "subset" => "⊂", "subseteq" => "⊆", "supset" => "⊃", "supseteq" => "⊇", "cup" => "∪", "cap" => "∩",
        "setminus" => "∖", "emptyset" => "∅", "forall" => "∀", "exists" => "∃", "nabla" => "∇",
        "partial" => "∂", "sum" => "∑", "prod" => "∏", "int" => "∫", "circ" => "∘", "ast" => "∗",
        "star" => "⋆", "otimes" => "⊗", "oplus" => "⊕", "wedge" => "∧", "vee" => "∨", "parallel" => "∥",
        "perp" => "⊥", "mid" => "∣", "sharp" => "♯", "dagger" => "†", "prime" => "′", "langle" => "⟨",
        "rangle" => "⟩", "lfloor" => "⌊", "rfloor" => "⌋", "lceil" => "⌈", "rceil" => "⌉",
        "dots" | "ldots" => "…", "cdots" => "⋯", "vdots" => "⋮", "colon" => ":", "odot" => "⊙",
        "downarrow" => "↓", "lVert" | "rVert" | "Vert" => "‖", "lvert" | "rvert" | "vert" => "|",
        "alpha" => "α", "beta" => "β", "gamma" => "γ", "delta" => "δ", "epsilon" | "varepsilon" => "ε",
        "zeta" => "ζ", "eta" => "η", "theta" => "θ", "iota" => "ι", "kappa" => "κ", "lambda" => "λ",
        "mu" => "μ", "nu" => "ν", "xi" => "ξ", "pi" => "π", "rho" => "ρ", "sigma" => "σ", "tau" => "τ",
        "upsilon" => "υ", "phi" | "varphi" => "φ", "chi" => "χ", "psi" => "ψ", "omega" => "ω",
        "Gamma" => "Γ", "Delta" => "Δ", "Theta" => "Θ", "Lambda" => "Λ", "Xi" => "Ξ", "Pi" => "Π",
        "Sigma" => "Σ", "Phi" => "Φ", "Psi" => "Ψ", "Omega" => "Ω", "ell" => "ℓ", "hbar" => "ℏ",
        "Re" => "ℜ", "Im" => "ℑ", "aleph" => "ℵ",
        _ => return None,
    })
}

/// True for `\name` when it is a command people write in formulas, drawn here or not.
pub fn is_latex_command(name: &str) -> bool {
    symbol(name).is_some()
        || accent(name).is_some()
        || matches!(
            name,
            "frac" | "dfrac" | "tfrac" | "binom" | "sqrt" | "text" | "textbf" | "textit" | "textrm"
                | "texttt" | "bf" | "bm" | "boldsymbol" | "big" | "bigl" | "bigr" | "Big" | "bigg"
                | "bigcup" | "bigcap" | "bigoplus" | "bot" | "bullet" | "boxed" | "begin" | "forall"
                | "flat" | "frown" | "neg" | "ni" | "nmid" | "nexists" | "nonumber" | "not" | "right"
                | "rm" | "rvert" | "rVert" | "top" | "triangle" | "trianglelefteq" | "tanh" | "tan"
                | "underline" | "underbrace" | "underset" | "uparrow" | "uplus" | "unlhd"
        )
}

/// Capitals of a letter style: Unicode has gaps in each alphabet, filled by older characters.
fn styled(text: &str, base: u32, gaps: &[(char, char)]) -> String {
    text.chars()
        .map(|c| match gaps.iter().find(|(from, _)| *from == c) {
            Some((_, to)) => *to,
            None if c.is_ascii_uppercase() => {
                char::from_u32(base + (c as u32 - 'A' as u32)).unwrap_or(c)
            }
            None => c,
        })
        .collect()
}

const DOUBLE_STRUCK: [(char, char); 7] =
    [('C', 'ℂ'), ('H', 'ℍ'), ('N', 'ℕ'), ('P', 'ℙ'), ('Q', 'ℚ'), ('R', 'ℝ'), ('Z', 'ℤ')];
const SCRIPT: [(char, char); 8] = [
    ('B', 'ℬ'), ('E', 'ℰ'), ('F', 'ℱ'), ('H', 'ℋ'), ('I', 'ℐ'), ('L', 'ℒ'), ('M', 'ℳ'), ('R', 'ℛ'),
];

/// `\name`, `\x`, a number, a run of blanks, or a single character.
fn tokenize(src: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = src;
    while let Some(first) = rest.chars().next() {
        let run = |s: &str, f: fn(char) -> bool| s.find(|c| !f(c)).unwrap_or(s.len());
        let len = if first == '\\' {
            match run(&rest[1..], |c| c.is_ascii_alphabetic()) {
                0 => 1 + rest[1..].chars().next().map_or(0, char::len_utf8),
                n => 1 + n,
            }
        } else if first.is_ascii_digit() {
            let whole = run(rest, |c| c.is_ascii_digit());
            let decimals = rest[whole..].strip_prefix('.').map_or(0, |r| run(r, |c| c.is_ascii_digit()));
            if decimals > 0 { whole + 1 + decimals } else { whole }
        } else if first.is_whitespace() {
            run(rest, char::is_whitespace)
        } else {
            first.len_utf8()
        };
        let (token, tail) = rest.split_at(len);
        out.push(token);
        rest = tail;
    }
    out
}

fn parse(expr: &str) -> Node {
    let mut parser = Parser { tokens: tokenize(expr), at: 0, depth: 0 };
    parser.row(false)
}

struct Parser<'a> {
    tokens: Vec<&'a str>,
    at: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&'a str> {
        self.tokens.get(self.at).copied()
    }

    fn next(&mut self) -> Option<&'a str> {
        let token = self.peek();
        self.at += 1;
        token
    }

    fn skip_blanks(&mut self) {
        while self.peek().is_some_and(|t| t.trim().is_empty()) {
            self.at += 1;
        }
    }

    fn row(&mut self, in_braces: bool) -> Node {
        let mut nodes = Vec::new();
        while let Some(token) = self.peek() {
            if token == "}" {
                self.at += 1;
                if in_braces {
                    break;
                }
                continue;
            }
            nodes.push(self.scripted());
        }
        Node::Row(nodes)
    }

    fn arg(&mut self) -> Node {
        self.skip_blanks();
        match self.peek() {
            Some(token) if token != "}" => match self.atom() {
                Node::Space | Node::Nothing => Node::Row(Vec::new()),
                node => node,
            },
            _ => Node::Row(Vec::new()),
        }
    }

    fn scripted(&mut self) -> Node {
        let is_script = |t: Option<&str>| matches!(t, Some("^" | "_"));
        let base = if is_script(self.peek()) { Node::Row(Vec::new()) } else { self.atom() };
        let (mut sub, mut sup) = (Vec::new(), Vec::new());
        while is_script(self.peek()) {
            let target = if self.next() == Some("^") { &mut sup } else { &mut sub };
            target.push(self.arg());
        }
        if sub.is_empty() && sup.is_empty() {
            return base;
        }
        Node::Script { base: Box::new(base), sub, sup }
    }

    /// Text of a `{...}` argument taken as it stands, for `\text{...}` and letter styles.
    fn raw_arg(&mut self) -> String {
        self.skip_blanks();
        if self.peek() != Some("{") {
            return self.next().unwrap_or_default().to_string();
        }
        self.at += 1;
        let mut depth = 1;
        let mut out = String::new();
        while let Some(token) = self.next() {
            match token {
                "{" => depth += 1,
                "}" => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => match token.strip_prefix('\\') {
                    Some(name) => out.push_str(symbol(name).unwrap_or(name)),
                    None => out.push_str(token),
                },
            }
        }
        out
    }

    fn atom(&mut self) -> Node {
        self.depth += 1;
        let node = self.atom_inner();
        self.depth -= 1;
        node
    }

    fn atom_inner(&mut self) -> Node {
        let Some(token) = self.next() else { return Node::Row(Vec::new()) };
        let first = token.chars().next().unwrap_or(' ');
        if self.depth > MAX_DEPTH && (token == "{" || first == '\\') {
            return Node::Space;
        }
        if token == "{" {
            return self.row(true);
        }
        if first.is_whitespace() {
            return Node::Space;
        }
        if first.is_ascii_digit() {
            return Node::Number(token.to_string());
        }
        if token.len() > 1 && first == '\\' {
            return self.command(&token[1..]);
        }
        if first.is_alphabetic() {
            Node::Ident(token.to_string())
        } else {
            Node::Operator(token.to_string())
        }
    }

    fn command(&mut self, name: &'a str) -> Node {
        let boxed = Box::new;
        match name {
            "left" | "right" | "bf" | "it" | "rm" | "cal" | "displaystyle" | "limits" | "," | ";" | "!"
            | ":" | "big" | "Big" | "bigg" | "Bigg" | "bigl" | "bigr" | "Bigl" | "Bigr" | "biggl"
            | "biggr" | "Biggl" | "Biggr" | "bigm" | "Bigm" => Node::Nothing,
            "quad" | "qquad" => Node::Text("\u{a0}".into()),
            _ if name.trim().is_empty() => Node::Text("\u{a0}".into()),
            "frac" | "dfrac" | "tfrac" | "binom" => {
                let (over, under) = (boxed(self.arg()), boxed(self.arg()));
                Node::Fraction { over, under, line: name != "binom" }
            }
            "sqrt" => Node::Root(boxed(self.arg())),
            "mathbb" => Node::Ident(styled(&self.raw_arg(), 0x1d538, &DOUBLE_STRUCK)),
            "mathcal" | "mathscr" => Node::Ident(styled(&self.raw_arg(), 0x1d49c, &SCRIPT)),
            "mathbf" | "boldsymbol" | "bm" => Node::Ident(styled(&self.raw_arg(), 0x1d400, &[])),
            "text" | "textit" | "textbf" | "textrm" | "textsf" | "texttt" | "textsc" | "textnormal" | "emph"
            | "mathrm" | "mathsf" | "mathtt" | "mathit" | "mathfrak" | "operatorname" => {
                Node::Text(self.raw_arg())
            }
            _ => {
                if let Some(mark) = accent(name) {
                    return Node::Accent(boxed(self.arg()), mark);
                }
                match symbol(name) {
                    Some(s) if s.chars().all(|c| c.is_alphabetic() || matches!(c, '∞' | '∅')) => {
                        Node::Ident(s.into())
                    }
                    Some(s) => Node::Operator(s.into()),
                    None if name.starts_with(|c: char| c.is_ascii_alphabetic()) => {
                        let before = self.at.checked_sub(2).map(|i| self.tokens[i]);
                        let left = before.is_some_and(|t| !matches!(t, "(" | "[" | "{" | "|" | "^" | "_"));
                        Node::Word(name.into(), left, !matches!(self.peek(), Some("(" | "^" | "_")))
                    }
                    None => Node::Operator(name.into()), // \%, \{, \|
                }
            }
        }
    }
}

/// Text placed directly in `<mrow>` is never painted: every character goes into a token element.
fn to_mathml(node: &Node, out: &mut String) {
    let token = |out: &mut String, tag: &str, text: &str| {
        out.push_str(&format!("<{tag}>"));
        push_escaped(out, text);
        out.push_str(&format!("</{tag}>"));
    };
    let group = |out: &mut String, nodes: &[Node]| {
        out.push_str("<mrow>");
        nodes.iter().for_each(|n| to_mathml(n, out));
        out.push_str("</mrow>");
    };
    // An element with a fixed number of children needs something even for a blank one.
    let child = |out: &mut String, node: &Node| {
        let before = out.len();
        to_mathml(node, out);
        if out.len() == before {
            out.push_str("<mrow></mrow>");
        }
    };
    match node {
        Node::Space | Node::Nothing => {}
        Node::Ident(s) => token(out, "mi", s),
        Node::Number(s) => token(out, "mn", s),
        Node::Operator(s) => token(out, "mo", if s == "-" { "−" } else { s }),
        Node::Text(s) => token(out, "mtext", s),
        Node::Word(s, left, right) => {
            let space = |on: &bool| if *on { "\u{2009}" } else { "" };
            token(out, "mtext", &format!("{}{s}{}", space(left), space(right)));
        }
        Node::Row(nodes) => group(out, nodes),
        Node::Fraction { over, under, line } => {
            out.push_str(if *line { "<mfrac>" } else { "<mrow><mo>(</mo><mfrac linethickness=\"0\">" });
            child(out, over);
            child(out, under);
            out.push_str(if *line { "</mfrac>" } else { "</mfrac><mo>)</mo></mrow>" });
        }
        Node::Root(inner) => {
            out.push_str("<msqrt>");
            to_mathml(inner, out);
            out.push_str("</msqrt>");
        }
        Node::Accent(base, (mark, _)) => {
            out.push_str("<mover>");
            child(out, base);
            token(out, "mo", mark);
            out.push_str("</mover>");
        }
        Node::Script { base, sub, sup } => {
            let tag = match (sub.is_empty(), sup.is_empty()) {
                (false, false) => "msubsup",
                (false, true) => "msub",
                _ => "msup",
            };
            out.push_str(&format!("<{tag}>"));
            child(out, base);
            for script in [sub, sup] {
                if !script.is_empty() {
                    group(out, script);
                }
            }
            out.push_str(&format!("</{tag}>"));
        }
    }
}

fn plain(node: &Node) -> String {
    let mut out = String::new();
    to_plain(node, &mut out);
    out
}

fn to_plain(node: &Node, out: &mut String) {
    // "(n+1)/2": only a part of more than one character needs its brackets.
    let bracketed = |s: String| if s.chars().count() > 1 { format!("({s})") } else { s };
    match node {
        Node::Space => out.push(' '),
        Node::Nothing => {}
        Node::Ident(s) | Node::Number(s) | Node::Operator(s) => out.push_str(s),
        Node::Text(s) => out.push_str(&s.replace('\u{a0}', " ")),
        Node::Word(s, ..) => {
            if out.ends_with(char::is_alphanumeric) {
                out.push(' ');
            }
            out.push_str(s);
        }
        Node::Row(nodes) => {
            for (i, n) in nodes.iter().enumerate() {
                to_plain(n, out);
                let word_before_letter = matches!(n, Node::Word(..))
                    && matches!(nodes.get(i + 1), Some(Node::Ident(_) | Node::Number(_)));
                if word_before_letter {
                    out.push(' ');
                }
            }
        }
        Node::Fraction { over, under, line } => {
            let (over, under) = (plain(over).trim().to_string(), plain(under).trim().to_string());
            if *line {
                let simple = |s: &str| s.chars().all(|c| c.is_ascii_digit());
                let part = |s: String| if simple(&s) { s } else { bracketed(s) };
                out.push_str(&format!("{}/{}", part(over), part(under)));
            } else {
                out.push_str(&format!("C({over}, {under})"));
            }
        }
        Node::Root(inner) => out.push_str(&format!("√{}", bracketed(plain(inner)))),
        Node::Accent(base, (_, mark)) => {
            let base = plain(base);
            out.push_str(&base);
            if base.chars().count() == 1 {
                out.push(*mark);
            }
        }
        Node::Script { base, sub, sup } => {
            to_plain(base, out);
            for (script, sign, digits) in [(sub, '_', "₀₁₂₃₄₅₆₇₈₉₊₋"), (sup, '^', "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻")] {
                if script.is_empty() {
                    continue;
                }
                let text: String = script.iter().map(plain).collect();
                let small: Option<String> = text
                    .chars()
                    .map(|c| "0123456789+-".find(c).and_then(|i| digits.chars().nth(i)))
                    .collect();
                match small {
                    Some(small) => out.push_str(&small),
                    None if matches!(text.as_str(), "∘" | "′" | "∗" | "†") => {
                        out.push_str(if text == "∘" { "°" } else { &text })
                    }
                    None => out.push_str(&format!("{sign}{}", bracketed(text))),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All that begin like a JSON escape (`\\b`, `\\f`, `\\n`, `\\r`, `\\t`) and are common in abstracts.
    #[test]
    fn commands_that_begin_like_a_json_escape_are_known() {
        for name in "beta bar binom bf big bigl bigr bm boldsymbol bullet bot frac forall flat nabla ne neq \
                     neg ni not notin nu rho rangle rceil rfloor right rightarrow rm rVert tau tan tanh text \
                     textbf textit textrm tfrac theta tilde times to top triangle"
            .split_whitespace()
        {
            assert!(is_latex_command(name), "{name}");
        }
        // Words after a line break or a tab in ordinary text.
        for word in ["new", "the", "result", "but", "for", "nThe", "note", "bir", "ne\u{301}"] {
            assert!(!is_latex_command(word), "{word}");
        }
    }

    #[test]
    fn an_argument_is_never_missing() {
        assert_eq!(mathml("\\sqrt\\left"), "<mrow><msqrt><mrow></mrow></msqrt></mrow>");
        assert_eq!(
            mathml("\\frac{a}\\,"),
            "<mrow><mfrac><mrow><mi>a</mi></mrow><mrow></mrow></mfrac></mrow>"
        );
    }

    fn mathml(expr: &str) -> String {
        let mut out = String::new();
        to_mathml(&parse(expr), &mut out);
        out
    }

    /// What a browser paints: the text of token elements only.
    fn painted(html: &str) -> String {
        let mut out = String::new();
        for tag in ["mi", "mn", "mo", "mtext"].iter().flat_map(|t| html.match_indices(&format!("<{t}>")).map(|(at, m)| at + m.len()).collect::<Vec<_>>()).collect::<std::collections::BTreeSet<_>>() {
            out.push_str(html[tag..].split('<').next().unwrap_or(""));
        }
        out
    }

    /// 22.12.2026: "at least $1/15$, and" was shown as "at least , and".
    #[test]
    fn formulas_put_every_character_in_a_token_element() {
        assert_eq!(
            latex_to_html_math("at least $1/15$, and"),
            "at least <math display=\"inline\" class=\"m\"><mrow><mn>1</mn><mo>/</mo><mn>15</mn></mrow></math>, and"
        );
        assert_eq!(mathml("x_i^2"), "<mrow><msubsup><mi>x</mi><mrow><mi>i</mi></mrow><mrow><mn>2</mn></mrow></msubsup></mrow>");
        assert_eq!(painted(&mathml("\\frac{n}{4}")), "n4");
        assert_eq!(painted(&mathml("O(\\log n) \\le \\mathbb{R}")), "O(log\u{2009}n)≤ℝ");
        assert_eq!(painted(&mathml("\\text{<img src=x>}")), "&lt;img src=x&gt;");
        assert_eq!(painted(&mathml("a-b")), "a−b");
    }

    #[test]
    fn money_and_lone_signs_stay_text() {
        for text in [
            "Costs $5 million this year.",
            "Between $5 million and $10 million.",
            "A $5-$10 fee, or $5M-$10M in total.",
            "Net worth exceeding $1 billion yields $30 billion (range $28 to $36 billion).",
            "A lone $ sign",
            "Ends with $",
            "Torn formula $x_1 + …",
            "Open \\(x and no end",
            "$$",
            "$$$$",
            &format!("$${}$$", "{".repeat(5_000)),
        ] {
            assert_eq!(split_math(text), [Segment::Text(text.to_string())], "{text}");
            assert_eq!(latex_to_html_math(text), text);
            assert_eq!(latex_to_email_unicode(text), text);
        }
        assert_eq!(latex_to_email_unicode("It costs \\$5 for $n$ runs"), "It costs $5 for n runs");
        let mixed = latex_to_html_math("Costs $50 for $O(n)$ queries & more.");
        assert!(mixed.starts_with("Costs $50 for <math"), "{mixed}");
        assert!(mixed.ends_with("</math> queries &amp; more."), "{mixed}");
    }

    #[test]
    fn all_four_delimiters_are_formulas() {
        for (text, display) in [("a $x$ b", false), ("a \\(x\\) b", false), ("a $$x$$ b", true), ("a \\[x\\] b", true)] {
            let html = latex_to_html_math(text);
            assert_eq!(html.contains("display=\"block\""), display, "{text}");
            assert!(html.starts_with("a <math") && html.ends_with("<mi>x</mi></mrow></math> b"), "{html}");
            assert_eq!(latex_to_email_unicode(text), "a x b");
        }
    }

    #[test]
    fn plain_text_keeps_the_meaning() {
        for (tex, text) in [
            ("$x \\leq y$ and $\\left(a \\to b\\right)$ with $x \\le 1$.", "x ≤ y and (a → b) with x ≤ 1."),
            ("$O(n \\log n)$, $n\\log n$, $\\log\\log n$", "O(n log n), n log n, log log n"),
            ("$2^{0.5n}$, $x^2$, $x_{12}$, $10^{-6}$, $x_i$", "2^(0.5n), x², x₁₂, 10⁻⁶, x_i"),
            ("$\\frac{1}{15}$, $\\frac{n+1}{2}$, $\\sqrt{n}$, $\\sqrt{n+1}$", "1/15, (n+1)/2, √n, √(n+1)"),
            ("$\\mathbf{x} \\in \\mathbb{R}^d$ and $\\hat{x}$", "x ∈ ℝ^d and x\u{302}"),
            ("$\\textsf{FROST}$, $\\texttt{a_b}$, $\\mathfrak{g}$, $M_\\odot$", "FROST, a_b, g, M_⊙"),
            ("$\\|x\\|$, $\\lVert x\\rVert$, $f\\colon X$", "|x|, ‖ x‖, f: X"),
            ("from \\textsf{A} to \\emph{b c}", "from A to b c"),
            ("$45^\\circ$, 5\\% and 3 \\times 4, \\emph kept", "45°, 5% and 3 × 4, \\emph kept"),
        ] {
            assert_eq!(latex_to_email_unicode(tex), text);
        }
    }

    #[test]
    fn broken_and_hostile_formulas_are_survived() {
        let deep = ["{", "\\sqrt", "^", "\\frac{", "\\hat"].map(|s| s.repeat(20_000));
        for s in ["", "{", "}", "^", "_", "x^", "\\frac", "\\", "\\frac{a", "a}}b", "\\ğ", "x^^2__3"].into_iter().chain(deep.iter().map(String::as_str)) {
            let html = mathml(s);
            assert_eq!(html.matches("<m").count(), html.matches("</m").count(), "{:.40}", s);
            plain(&parse(s));
        }
    }

    /// Every formula of the published issues ends up visible.
    #[test]
    fn no_published_formula_leaves_text_outside_a_token() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/issues");
        let mut count = 0;
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.ends_with(".en.json") {
                continue;
            }
            let issue: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(entry.path()).unwrap()).unwrap();
            for item in issue["items"].as_array().unwrap() {
                for segment in split_math(item["summary"].as_str().unwrap_or_default()) {
                    let Segment::Math { expr, .. } = segment else { continue };
                    let html = mathml(expr);
                    let mut rest = html.as_str();
                    while let Some(at) = rest.find('<') {
                        assert_eq!(&rest[..at], "", "{expr} -> {html}");
                        let tag = rest[1..].split(['>', ' ']).next().unwrap();
                        let end = if ["mi", "mn", "mo", "mtext"].contains(&tag) {
                            rest.find(&format!("</{tag}>")).unwrap() + tag.len() + 3
                        } else {
                            rest.find('>').unwrap() + 1
                        };
                        rest = &rest[end..];
                    }
                    assert_eq!(rest, "");
                    count += 1;
                }
            }
        }
        assert!(count > 200, "{count}");
    }
}
