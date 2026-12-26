// idioma: Rust 2021, arquivo: yara.rs, runtime: Windows 11, alvo: voidcore
//! Motor YARA em Rust puro: subconjunto real da linguagem (strings texto/hex/regex,
//! meta, tags e condições booleanas com `any of them`, contadores e `filesize`).

use regex::bytes::Regex;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Low,
    Medium,
    High,
    Critical,
}

impl Severity {
    pub fn label(self) -> &'static str {
        match self {
            Severity::Low => "baixa",
            Severity::Medium => "média",
            Severity::High => "alta",
            Severity::Critical => "crítica",
        }
    }

    pub fn from_meta(text: &str) -> Option<Self> {
        match text.trim().to_lowercase().as_str() {
            "low" | "baixa" => Some(Severity::Low),
            "medium" | "media" | "média" => Some(Severity::Medium),
            "high" | "alta" => Some(Severity::High),
            "critical" | "critica" | "crítica" => Some(Severity::Critical),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum HexToken {
    Byte(u8),
    Any,
    Nibble(Option<u8>, Option<u8>),
    Jump(u8, u8),
}

#[derive(Clone, Debug)]
pub enum PatternKind {
    Text {
        value: String,
        nocase: bool,
        wide: bool,
        ascii: bool,
        fullword: bool,
    },
    Hex(Vec<HexToken>),
    Regex(Regex),
}

#[derive(Clone, Debug)]
pub struct Pattern {
    pub ident: String,
    pub kind: PatternKind,
}

#[derive(Clone, Copy, Debug)]
pub enum Cmp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl Cmp {
    fn test(self, left: u64, right: u64) -> bool {
        match self {
            Cmp::Eq => left == right,
            Cmp::Ne => left != right,
            Cmp::Lt => left < right,
            Cmp::Le => left <= right,
            Cmp::Gt => left > right,
            Cmp::Ge => left >= right,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Expr {
    True,
    False,
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Not(Box<Expr>),
    Match(String),
    MatchAt(String, u64),
    MatchIn(String, u64, u64),
    Count(String, Cmp, u64),
    FirstOffset(String, Cmp, u64),
    AnyOfThem,
    AllOfThem,
    NOfThem(u64),
    AnyOfGroup(String),
    NOfGroup(u64, String),
    Filesize(Cmp, u64),
    UInt {
        size: u8,
        offset: u64,
        cmp: Cmp,
        value: u64,
    },
}

#[derive(Clone, Debug)]
pub struct Rule {
    pub name: String,
    pub tags: Vec<String>,
    pub meta: Vec<(String, String)>,
    pub patterns: Vec<Pattern>,
    pub condition: Expr,
    pub severity: Severity,
    pub description: String,
}

impl Rule {
    pub fn meta_value(&self, key: &str) -> Option<&str> {
        self.meta
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }
}

// ------------------------------------------------------------------ lexer

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Ident(String),
    Str(String),
    Regex(String, String),
    Num(u64),
    Dollar(String),
    Hash(String),
    At(String),
    Punct(char),
    Op(String),
}

struct Lexer<'a> {
    chars: Vec<char>,
    pos: usize,
    _src: &'a str,
}

impl<'a> Lexer<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            chars: src.chars().collect(),
            pos: 0,
            _src: src,
        }
    }

    fn peek_char(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.chars.get(self.pos).copied();
        if ch.is_some() {
            self.pos += 1;
        }
        ch
    }

    fn skip_ws(&mut self) {
        loop {
            match self.peek_char() {
                Some(c) if c.is_whitespace() => {
                    self.pos += 1;
                }
                Some('/') if self.chars.get(self.pos + 1) == Some(&'/') => {
                    while let Some(c) = self.peek_char() {
                        self.pos += 1;
                        if c == '\n' {
                            break;
                        }
                    }
                }
                Some('/') if self.chars.get(self.pos + 1) == Some(&'*') => {
                    self.pos += 2;
                    while self.pos < self.chars.len() {
                        if self.chars[self.pos] == '*'
                            && self.chars.get(self.pos + 1) == Some(&'/')
                        {
                            self.pos += 2;
                            break;
                        }
                        self.pos += 1;
                    }
                }
                _ => break,
            }
        }
    }

    fn next(&mut self) -> Option<Tok> {
        self.skip_ws();
        let ch = self.peek_char()?;
        match ch {
            '"' => {
                self.pos += 1;
                let mut text = String::new();
                while let Some(c) = self.bump() {
                    if c == '\\' {
                        match self.bump() {
                            Some('n') => text.push('\n'),
                            Some('t') => text.push('\t'),
                            Some('r') => text.push('\r'),
                            Some('"') => text.push('"'),
                            Some('\\') => text.push('\\'),
                            Some('x') => {
                                let mut hex = String::new();
                                for _ in 0..2 {
                                    if let Some(h) = self.bump() {
                                        hex.push(h);
                                    }
                                }
                                if let Ok(byte) = u8::from_str_radix(&hex, 16) {
                                    text.push(byte as char);
                                }
                            }
                            Some(other) => text.push(other),
                            None => break,
                        }
                    } else if c == '"' {
                        break;
                    } else {
                        text.push(c);
                    }
                }
                Some(Tok::Str(text))
            }
            '$' => {
                self.pos += 1;
                let mut ident = String::new();
                while let Some(c) = self.peek_char() {
                    if c.is_alphanumeric() || c == '_' || c == '*' {
                        ident.push(c);
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                Some(Tok::Dollar(ident))
            }
            '#' | '@' | '!' => {
                self.pos += 1;
                let mut ident = String::new();
                while let Some(c) = self.peek_char() {
                    if c.is_alphanumeric() || c == '_' || c == '*' {
                        ident.push(c);
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                if ch == '#' {
                    Some(Tok::Hash(ident))
                } else if ch == '@' {
                    Some(Tok::At(ident))
                } else {
                    Some(Tok::Ident(format!("!{ident}")))
                }
            }
            '0'..='9' => {
                let mut text = String::new();
                while let Some(c) = self.peek_char() {
                    if c.is_alphanumeric() {
                        text.push(c);
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                let (num_part, suffix) = split_number_suffix(&text);
                let value = if let Some(hex) = num_part
                    .strip_prefix("0x")
                    .or_else(|| num_part.strip_prefix("0X"))
                {
                    u64::from_str_radix(hex, 16).unwrap_or(0)
                } else {
                    num_part.parse::<u64>().unwrap_or(0)
                };
                let value = match suffix.as_str() {
                    "KB" => value.saturating_mul(1024),
                    "MB" => value.saturating_mul(1024 * 1024),
                    "GB" => value.saturating_mul(1024 * 1024 * 1024),
                    _ => value,
                };
                Some(Tok::Num(value))
            }
            '{' | '}' | '(' | ')' | ',' | ':' | '[' | ']' | '.' => {
                self.pos += 1;
                Some(Tok::Punct(ch))
            }
            '=' | '<' | '>' | '~' => {
                let mut op = String::new();
                op.push(ch);
                self.pos += 1;
                if let Some(next) = self.peek_char() {
                    if next == '=' {
                        op.push(next);
                        self.pos += 1;
                    }
                }
                Some(Tok::Op(op))
            }
            '/' => {
                // regex literal: /.../flags
                self.pos += 1;
                let mut pattern = String::new();
                let mut escaped = false;
                while let Some(c) = self.bump() {
                    if escaped {
                        pattern.push('\\');
                        pattern.push(c);
                        escaped = false;
                    } else if c == '\\' {
                        escaped = true;
                    } else if c == '/' {
                        break;
                    } else {
                        pattern.push(c);
                    }
                }
                let mut flags = String::new();
                while let Some(c) = self.peek_char() {
                    if c.is_alphabetic() {
                        flags.push(c);
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                Some(Tok::Regex(pattern, flags))
            }
            _ if ch.is_alphabetic() || ch == '_' => {
                let mut ident = String::new();
                while let Some(c) = self.peek_char() {
                    if c.is_alphanumeric() || c == '_' || c == '.' {
                        ident.push(c);
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                Some(Tok::Ident(ident))
            }
            _ => {
                self.pos += 1;
                Some(Tok::Punct(ch))
            }
        }
    }
}

fn split_number_suffix(text: &str) -> (String, String) {
    let split = text
        .char_indices()
        .find(|(_, c)| c.is_ascii_alphabetic() && !text.starts_with("0x") && !text.starts_with("0X"))
        .map(|(i, _)| i)
        .unwrap_or(text.len());
    (text[..split].to_string(), text[split..].to_string())
}

// ------------------------------------------------------------------ parser

pub struct ParseError {
    pub line: usize,
    pub message: String,
}

struct Parser {
    tokens: Vec<Tok>,
    pos: usize,
    hex_map: HashMap<String, Vec<HexToken>>,
}

/// Remove os corpos hexadecimais do texto antes do lexer e guarda os tokens.
/// Evita que `4D 5A` seja lido como número decimal pelo lexer genérico.
fn extract_hex(src: &str) -> (String, HashMap<String, Vec<HexToken>>) {
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let mut map = HashMap::new();
    let mut i = 0usize;
    let mut counter = 0usize;
    while i < chars.len() {
        if chars[i] == '{' {
            let body_start = i + 1;
            let mut end = body_start;
            while end < chars.len() && chars[end] != '}' {
                end += 1;
            }
            let body: String = chars[body_start..end.min(chars.len())].iter().collect();
            let is_hex = !body.trim().is_empty()
                && body.chars().all(|c| {
                    c.is_ascii_hexdigit()
                        || c.is_whitespace()
                        || matches!(c, '?' | '[' | ']' | '-' | '(' | ')')
                });
            if is_hex {
                if let Some(tokens) = parse_hex_body(&body) {
                    let key = format!("__hex{counter}__");
                    counter += 1;
                    map.insert(key.clone(), tokens);
                    out.push(' ');
                    out.push_str(&key);
                    out.push(' ');
                    i = end + 1;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    (out, map)
}

fn parse_hex_body(body: &str) -> Option<Vec<HexToken>> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = body.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '[' {
            let mut end = i + 1;
            while end < chars.len() && chars[end] != ']' {
                end += 1;
            }
            let inner: String = chars[i + 1..end.min(chars.len())].iter().collect();
            let inner = inner.trim();
            if let Some((min, max)) = inner.split_once('-') {
                let min = min.trim().parse::<u8>().unwrap_or(0);
                let max = max.trim().parse::<u8>().unwrap_or(min);
                tokens.push(HexToken::Jump(min, max));
            } else {
                let n = inner.parse::<u8>().unwrap_or(0);
                tokens.push(HexToken::Jump(n, n));
            }
            i = end + 1;
            continue;
        }
        if c == '(' || c == ')' || c == '-' {
            i += 1;
            continue;
        }
        if c == '?' {
            let next = chars.get(i + 1).copied().unwrap_or('?');
            if next == '?' {
                tokens.push(HexToken::Any);
                i += 2;
                continue;
            }
            if let Some(low) = next.to_digit(16) {
                tokens.push(HexToken::Nibble(None, Some(low as u8)));
                i += 2;
                continue;
            }
            tokens.push(HexToken::Any);
            i += 1;
            continue;
        }
        if let Some(high) = c.to_digit(16) {
            let next = chars.get(i + 1).copied();
            if next == Some('?') {
                tokens.push(HexToken::Nibble(Some(high as u8), None));
                i += 2;
                continue;
            }
            if let Some(low) = next.and_then(|n| n.to_digit(16)) {
                tokens.push(HexToken::Byte(((high << 4) | low) as u8));
                i += 2;
                continue;
            }
            tokens.push(HexToken::Byte(high as u8));
            i += 1;
            continue;
        }
        i += 1;
    }
    if tokens.is_empty() {
        None
    } else {
        Some(tokens)
    }
}

impl Parser {
    fn new(src: &str) -> Self {
        let (clean, hex_map) = extract_hex(src);
        let mut lexer = Lexer::new(&clean);
        let mut tokens = Vec::new();
        while let Some(tok) = lexer.next() {
            tokens.push(tok);
        }
        Self {
            tokens,
            pos: 0,
            hex_map,
        }
    }

    fn peek(&self) -> Option<&Tok> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Tok> {
        let tok = self.tokens.get(self.pos).cloned();
        if tok.is_some() {
            self.pos += 1;
        }
        tok
    }

    fn eat_punct(&mut self, ch: char) -> bool {
        if self.peek() == Some(&Tok::Punct(ch)) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn eat_assign(&mut self) -> bool {
        if let Some(Tok::Op(op)) = self.peek() {
            if op == "=" {
                self.pos += 1;
                return true;
            }
        }
        self.eat_punct('=')
    }

    fn expect_punct(&mut self, ch: char) -> Result<(), String> {
        if self.eat_punct(ch) {
            Ok(())
        } else {
            Err(format!("esperado '{ch}'"))
        }
    }

    fn expect_ident(&mut self) -> Result<String, String> {
        match self.next() {
            Some(Tok::Ident(text)) => Ok(text),
            other => Err(format!("esperado identificador, veio {other:?}")),
        }
    }

    fn parse_rules(&mut self) -> Vec<Rule> {
        let mut rules = Vec::new();
        while self.pos < self.tokens.len() {
            if let Some(Tok::Ident(word)) = self.peek() {
                let word = word.clone();
                if word == "import" || word == "include" {
                    self.pos += 1;
                    let _ = self.next();
                    continue;
                }
                if word == "private" || word == "global" {
                    self.pos += 1;
                    continue;
                }
                if word == "rule" {
                    self.pos += 1;
                    match self.parse_rule() {
                        Ok(rule) => rules.push(rule),
                        Err(_) => {
                            self.skip_to_rule_end();
                        }
                    }
                    continue;
                }
            }
            self.pos += 1;
        }
        rules
    }

    fn skip_to_rule_end(&mut self) {
        let mut depth = 0i32;
        while let Some(tok) = self.next() {
            match tok {
                Tok::Punct('{') => depth += 1,
                Tok::Punct('}') => {
                    depth -= 1;
                    if depth <= 0 {
                        break;
                    }
                }
                _ => {}
            }
        }
    }

    fn parse_rule(&mut self) -> Result<Rule, String> {
        let name = self.expect_ident()?;
        let mut tags = Vec::new();
        if self.eat_punct(':') {
            while let Some(Tok::Ident(tag)) = self.peek() {
                tags.push(tag.clone());
                self.pos += 1;
            }
        }
        self.expect_punct('{')?;

        let mut meta = Vec::new();
        let mut patterns = Vec::new();
        let mut condition = Expr::True;

        loop {
            match self.next() {
                Some(Tok::Punct('}')) => break,
                Some(Tok::Ident(section)) => {
                    if !self.eat_punct(':') {
                        continue;
                    }
                    match section.as_str() {
                        "meta" => {
                            while let Some(Tok::Ident(key)) = self.peek() {
                                let key = key.clone();
                                self.pos += 1;
                                if !self.eat_assign() {
                                    break;
                                }
                                match self.next() {
                                    Some(Tok::Str(value)) => meta.push((key, value)),
                                    Some(Tok::Num(value)) => meta.push((key, value.to_string())),
                                    Some(Tok::Ident(value)) => meta.push((key, value)),
                                    _ => break,
                                }
                            }
                        }
                        "strings" => {
                            while let Some(Tok::Dollar(_)) = self.peek() {
                                if let Some(pattern) = self.parse_pattern()? {
                                    patterns.push(pattern);
                                }
                            }
                        }
                        "condition" => {
                            condition = self.parse_expr()?;
                        }
                        _ => {}
                    }
                }
                Some(_) => continue,
                None => break,
            }
        }

        let severity = meta
            .iter()
            .find(|(k, _)| k == "severity")
            .and_then(|(_, v)| Severity::from_meta(v))
            .or_else(|| {
                tags.iter().find_map(|tag| match tag.to_lowercase().as_str() {
                    "critical" => Some(Severity::Critical),
                    "high" => Some(Severity::High),
                    "medium" => Some(Severity::Medium),
                    "low" => Some(Severity::Low),
                    _ => None,
                })
            })
            .unwrap_or(Severity::Medium);

        let description = meta
            .iter()
            .find(|(k, _)| k == "description")
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| name.clone());

        Ok(Rule {
            name,
            tags,
            meta,
            patterns,
            condition,
            severity,
            description,
        })
    }

    fn parse_pattern(&mut self) -> Result<Option<Pattern>, String> {
        let Some(Tok::Dollar(ident)) = self.next() else {
            return Ok(None);
        };
        if !self.eat_assign() {
            return Ok(None);
        }
        let kind = match self.next() {
            Some(Tok::Str(value)) => {
                let mut nocase = false;
                let mut wide = false;
                let mut ascii = false;
                let mut fullword = false;
                while let Some(Tok::Ident(modifier)) = self.peek() {
                    match modifier.as_str() {
                        "nocase" => nocase = true,
                        "wide" => wide = true,
                        "ascii" => ascii = true,
                        "fullword" => fullword = true,
                        _ => break,
                    }
                    self.pos += 1;
                }
                if !wide && !ascii {
                    ascii = true;
                }
                PatternKind::Text {
                    value,
                    nocase,
                    wide,
                    ascii,
                    fullword,
                }
            }
            Some(Tok::Ident(key)) if key.starts_with("__hex") => match self.hex_map.get(&key) {
                Some(tokens) => PatternKind::Hex(tokens.clone()),
                None => return Ok(None),
            },
            Some(Tok::Regex(pattern, flags)) => {
                let mut builder = regex::bytes::RegexBuilder::new(&pattern);
                for flag in flags.chars() {
                    match flag {
                        'i' => {
                            builder.case_insensitive(true);
                        }
                        's' => {
                            builder.dot_matches_new_line(true);
                        }
                        'm' => {
                            builder.multi_line(true);
                        }
                        _ => {}
                    }
                }
                match builder.size_limit(8 * 1024 * 1024).build() {
                    Ok(regex) => PatternKind::Regex(regex),
                    Err(_) => return Ok(None),
                }
            }
            _ => return Ok(None),
        };
        Ok(Some(Pattern { ident, kind }))
    }

    fn parse_expr(&mut self) -> Result<Expr, String> {
        self.parse_or()
    }

    fn parse_or(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_and()?;
        loop {
            match self.peek() {
                Some(Tok::Ident(word)) if word == "or" => {
                    self.pos += 1;
                    let right = self.parse_and()?;
                    left = Expr::Or(Box::new(left), Box::new(right));
                }
                _ => break,
            }
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_not()?;
        loop {
            match self.peek() {
                Some(Tok::Ident(word)) if word == "and" => {
                    self.pos += 1;
                    let right = self.parse_not()?;
                    left = Expr::And(Box::new(left), Box::new(right));
                }
                _ => break,
            }
        }
        Ok(left)
    }

    fn parse_not(&mut self) -> Result<Expr, String> {
        if let Some(Tok::Ident(word)) = self.peek() {
            if word == "not" {
                self.pos += 1;
                let inner = self.parse_not()?;
                return Ok(Expr::Not(Box::new(inner)));
            }
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        let tok = self.next().ok_or("condição incompleta")?;
        match tok {
            Tok::Punct('(') => {
                let expr = self.parse_expr()?;
                self.expect_punct(')')?;
                Ok(expr)
            }
            Tok::Num(value) => {
                // N of them / N of ($a*)
                if let Some(Tok::Ident(word)) = self.peek() {
                    if word == "of" {
                        self.pos += 1;
                        return self.parse_of(Some(value));
                    }
                }
                Ok(Expr::True)
            }
            Tok::Ident(word) => match word.as_str() {
                "true" => Ok(Expr::True),
                "false" => Ok(Expr::False),
                "any" => {
                    self.expect_word("of")?;
                    self.parse_of(None)
                }
                "all" => {
                    self.expect_word("of")?;
                    let group = self.parse_group()?;
                    Ok(match group {
                        Group::Them => Expr::AllOfThem,
                        Group::Ids(ids) => Expr::NOfGroup(ids.len() as u64, join_ids(&ids)),
                    })
                }
                "filesize" => {
                    let (cmp, value) = self.parse_cmp_number()?;
                    Ok(Expr::Filesize(cmp, value))
                }
                "uint8" | "uint16" | "uint32" | "int8" | "int16" | "int32" => {
                    let size = match word.as_str() {
                        "uint8" | "int8" => 1,
                        "uint16" | "int16" => 2,
                        _ => 4,
                    };
                    self.expect_punct('(')?;
                    let offset = match self.next() {
                        Some(Tok::Num(v)) => v,
                        _ => 0,
                    };
                    self.expect_punct(')')?;
                    let (cmp, value) = self.parse_cmp_number()?;
                    Ok(Expr::UInt {
                        size,
                        offset,
                        cmp,
                        value,
                    })
                }
                _ => Ok(Expr::True),
            },
            Tok::Dollar(ident) => {
                if let Some(Tok::Ident(word)) = self.peek() {
                    if word == "at" {
                        self.pos += 1;
                        let offset = match self.next() {
                            Some(Tok::Num(v)) => v,
                            _ => 0,
                        };
                        return Ok(Expr::MatchAt(ident, offset));
                    }
                    if word == "in" {
                        self.pos += 1;
                        self.expect_punct('(')?;
                        let start = match self.next() {
                            Some(Tok::Num(v)) => v,
                            _ => 0,
                        };
                        // consome '..'
                        if self.peek() == Some(&Tok::Punct('.')) {
                            self.pos += 1;
                        }
                        if self.peek() == Some(&Tok::Punct('.')) {
                            self.pos += 1;
                        }
                        let end = match self.next() {
                            Some(Tok::Num(v)) => v,
                            _ => u64::MAX,
                        };
                        self.expect_punct(')')?;
                        return Ok(Expr::MatchIn(ident, start, end));
                    }
                }
                Ok(Expr::Match(ident))
            }
            Tok::Hash(ident) => {
                let (cmp, value) = self.parse_cmp_number()?;
                Ok(Expr::Count(ident, cmp, value))
            }
            Tok::At(ident) => {
                let (cmp, value) = self.parse_cmp_number()?;
                Ok(Expr::FirstOffset(ident, cmp, value))
            }
            _ => Ok(Expr::True),
        }
    }

    fn expect_word(&mut self, word: &str) -> Result<(), String> {
        match self.next() {
            Some(Tok::Ident(found)) if found == word => Ok(()),
            _ => Err(format!("esperado '{word}'")),
        }
    }

    fn parse_of(&mut self, count: Option<u64>) -> Result<Expr, String> {
        let group = self.parse_group()?;
        Ok(match (count, group) {
            (None, Group::Them) => Expr::AnyOfThem,
            (Some(n), Group::Them) => Expr::NOfThem(n),
            (None, Group::Ids(ids)) => Expr::AnyOfGroup(join_ids(&ids)),
            (Some(n), Group::Ids(ids)) => Expr::NOfGroup(n, join_ids(&ids)),
        })
    }

    fn parse_group(&mut self) -> Result<Group, String> {
        if let Some(Tok::Ident(word)) = self.peek() {
            if word == "them" {
                self.pos += 1;
                return Ok(Group::Them);
            }
        }
        self.expect_punct('(')?;
        let mut ids = Vec::new();
        loop {
            match self.next() {
                Some(Tok::Dollar(ident)) => ids.push(ident),
                Some(Tok::Punct(')')) => break,
                Some(Tok::Punct(',')) => continue,
                None => break,
                _ => continue,
            }
        }
        Ok(Group::Ids(ids))
    }

    fn parse_cmp_number(&mut self) -> Result<(Cmp, u64), String> {
        let cmp = match self.next() {
            Some(Tok::Op(op)) => match op.as_str() {
                "==" | "=" => Cmp::Eq,
                "!=" => Cmp::Ne,
                "<" => Cmp::Lt,
                "<=" => Cmp::Le,
                ">" => Cmp::Gt,
                ">=" => Cmp::Ge,
                _ => Cmp::Eq,
            },
            _ => Cmp::Eq,
        };
        let value = match self.next() {
            Some(Tok::Num(value)) => value,
            _ => 0,
        };
        Ok((cmp, value))
    }
}

enum Group {
    Them,
    Ids(Vec<String>),
}

fn join_ids(ids: &[String]) -> String {
    ids.join(",")
}

/// Compila uma fonte YARA; devolve as regras válidas.
pub fn compile(source: &str) -> Vec<Rule> {
    Parser::new(source).parse_rules()
}

/// Compila e reporta falhas por regra ausente (contagem simples).
pub fn compile_report(source: &str) -> (Vec<Rule>, usize) {
    let rules = compile(source);
    let declared = source.matches("rule ").count();
    let compiled = rules.len();
    (rules, declared.saturating_sub(compiled))
}

// ------------------------------------------------------------------ engine

pub struct ScanResult {
    pub rule: String,
    pub severity: Severity,
    pub description: String,
    pub matches: Vec<String>,
}

struct EvalContext<'a> {
    data: &'a [u8],
    patterns: HashMap<String, &'a Pattern>,
    offsets: HashMap<String, Vec<usize>>,
}

impl<'a> EvalContext<'a> {
    fn new(data: &'a [u8], patterns: &'a [Pattern]) -> Self {
        let mut map = HashMap::new();
        for pattern in patterns {
            map.insert(pattern.ident.clone(), pattern);
        }
        Self {
            data,
            patterns: map,
            offsets: HashMap::new(),
        }
    }

    fn offsets_for(&mut self, ident: &str) -> &Vec<usize> {
        if !self.offsets.contains_key(ident) {
            let found = match self.patterns.get(ident) {
                Some(pattern) => find_offsets(&pattern.kind, self.data),
                None => Vec::new(),
            };
            self.offsets.insert(ident.to_string(), found);
        }
        self.offsets.get(ident).map(|v| v).unwrap_or(&EMPTY)
    }

    fn matches_group(&mut self, group: &str) -> Vec<String> {
        let ids: Vec<String> = self.patterns.keys().cloned().collect();
        if group.is_empty() {
            return ids;
        }
        let wanted: Vec<String> = group.split(',').map(|s| s.trim().to_string()).collect();
        ids.into_iter()
            .filter(|id| {
                wanted.iter().any(|w| {
                    if let Some(prefix) = w.strip_suffix('*') {
                        id.starts_with(prefix)
                    } else {
                        id == w
                    }
                })
            })
            .collect()
    }
}

static EMPTY: Vec<usize> = Vec::new();

fn find_offsets(kind: &PatternKind, data: &[u8]) -> Vec<usize> {
    match kind {
        PatternKind::Text {
            value,
            nocase,
            wide,
            ascii,
            fullword,
        } => {
            let mut out = Vec::new();
            if *ascii {
                let needle = if *nocase {
                    value.to_ascii_lowercase().into_bytes()
                } else {
                    value.as_bytes().to_vec()
                };
                let haystack = if *nocase {
                    data.to_ascii_lowercase()
                } else {
                    data.to_vec()
                };
                collect_needle(&haystack, &needle, *fullword, &mut out);
            }
            if *wide {
                let units: Vec<u16> = value.encode_utf16().collect();
                let mut needle = Vec::with_capacity(units.len() * 2);
                for unit in units {
                    let unit = if *nocase {
                        let lower = char::from_u32(unit as u32)
                            .map(|c| c.to_ascii_lowercase())
                            .unwrap_or('\0');
                        lower as u16
                    } else {
                        unit
                    };
                    needle.extend_from_slice(&unit.to_le_bytes());
                }
                let haystack = if *nocase {
                    let mut wide_data = Vec::with_capacity(data.len());
                    for chunk in data.chunks_exact(2) {
                        let unit = u16::from_le_bytes([chunk[0], chunk[1]]);
                        let lower = char::from_u32(unit as u32)
                            .map(|c| c.to_ascii_lowercase())
                            .unwrap_or('\0') as u16;
                        wide_data.extend_from_slice(&lower.to_le_bytes());
                    }
                    wide_data
                } else {
                    data.to_vec()
                };
                collect_needle(&haystack, &needle, *fullword, &mut out);
            }
            out.sort_unstable();
            out.dedup();
            out.truncate(10_000);
            out
        }
        PatternKind::Hex(tokens) => {
            let mut out = Vec::new();
            if tokens.is_empty() || data.is_empty() {
                return out;
            }
            for start in 0..data.len() {
                if match_hex(tokens, 0, data, start) {
                    out.push(start);
                    if out.len() >= 10_000 {
                        break;
                    }
                }
            }
            out
        }
        PatternKind::Regex(regex) => regex
            .find_iter(data)
            .take(10_000)
            .map(|m| m.start())
            .collect(),
    }
}

fn match_hex(tokens: &[HexToken], index: usize, data: &[u8], offset: usize) -> bool {
    if index >= tokens.len() {
        return true;
    }
    match &tokens[index] {
        HexToken::Jump(min, max) => {
            for skip in *min as usize..=*max as usize {
                let next = offset + skip;
                if next <= data.len() && match_hex(tokens, index + 1, data, next) {
                    return true;
                }
            }
            false
        }
        token => {
            if offset >= data.len() {
                return false;
            }
            let byte = data[offset];
            let ok = match token {
                HexToken::Byte(expected) => byte == *expected,
                HexToken::Any => true,
                HexToken::Nibble(hi, lo) => {
                    let high_ok = hi.map(|h| byte >> 4 == h).unwrap_or(true);
                    let low_ok = lo.map(|l| byte & 0x0F == l).unwrap_or(true);
                    high_ok && low_ok
                }
                HexToken::Jump(_, _) => unreachable!(),
            };
            ok && match_hex(tokens, index + 1, data, offset + 1)
        }
    }
}

fn collect_needle(haystack: &[u8], needle: &[u8], fullword: bool, out: &mut Vec<usize>) {
    if needle.is_empty() || haystack.len() < needle.len() {
        return;
    }
    let mut index = 0usize;
    while index + needle.len() <= haystack.len() {
        if &haystack[index..index + needle.len()] == needle {
            let boundary_ok = if fullword {
                let before_ok = index == 0 || !is_word_byte(haystack[index - 1]);
                let after = index + needle.len();
                let after_ok = after >= haystack.len() || !is_word_byte(haystack[after]);
                before_ok && after_ok
            } else {
                true
            };
            if boundary_ok {
                out.push(index);
                if out.len() >= 10_000 {
                    return;
                }
            }
            index += 1;
        } else {
            index += 1;
        }
    }
}

fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn eval(expr: &Expr, ctx: &mut EvalContext) -> bool {
    match expr {
        Expr::True => true,
        Expr::False => false,
        Expr::And(a, b) => eval(a, ctx) && eval(b, ctx),
        Expr::Or(a, b) => eval(a, ctx) || eval(b, ctx),
        Expr::Not(inner) => !eval(inner, ctx),
        Expr::Match(ident) => !ctx.offsets_for(ident).is_empty(),
        Expr::MatchAt(ident, offset) => ctx.offsets_for(ident).contains(&(*offset as usize)),
        Expr::MatchIn(ident, start, end) => ctx
            .offsets_for(ident)
            .iter()
            .any(|offset| *offset as u64 >= *start && (*offset as u64) <= *end),
        Expr::Count(ident, cmp, value) => {
            let count = ctx.offsets_for(ident).len() as u64;
            cmp.test(count, *value)
        }
        Expr::FirstOffset(ident, cmp, value) => {
            let first = ctx.offsets_for(ident).first().copied().unwrap_or(u64::MAX as usize) as u64;
            cmp.test(first, *value)
        }
        Expr::AnyOfThem => {
            let ids = ctx.matches_group("");
            ids.iter().any(|id| !ctx.offsets_for(id).is_empty())
        }
        Expr::AllOfThem => {
            let ids = ctx.matches_group("");
            !ids.is_empty() && ids.iter().all(|id| !ctx.offsets_for(id).is_empty())
        }
        Expr::NOfThem(n) => {
            let ids = ctx.matches_group("");
            let hits = ids
                .iter()
                .filter(|id| !ctx.offsets_for(id).is_empty())
                .count() as u64;
            hits >= *n
        }
        Expr::AnyOfGroup(group) => {
            let ids = ctx.matches_group(group);
            ids.iter().any(|id| !ctx.offsets_for(id).is_empty())
        }
        Expr::NOfGroup(n, group) => {
            let ids = ctx.matches_group(group);
            let hits = ids
                .iter()
                .filter(|id| !ctx.offsets_for(id).is_empty())
                .count() as u64;
            hits >= *n
        }
        Expr::Filesize(cmp, value) => cmp.test(ctx.data.len() as u64, *value),
        Expr::UInt {
            size,
            offset,
            cmp,
            value,
        } => {
            let offset = *offset as usize;
            if offset + *size as usize > ctx.data.len() {
                return false;
            }
            let mut bytes = [0u8; 4];
            bytes[..*size as usize].copy_from_slice(&ctx.data[offset..offset + *size as usize]);
            let read = u32::from_le_bytes(bytes) as u64;
            cmp.test(read, *value)
        }
    }
}

/// Executa uma regra contra um buffer.
pub fn scan_buffer(rules: &[Rule], data: &[u8]) -> Vec<ScanResult> {
    let mut results = Vec::new();
    for rule in rules {
        let mut ctx = EvalContext::new(data, &rule.patterns);
        if !eval(&rule.condition, &mut ctx) {
            continue;
        }
        let mut matches = Vec::new();
        for pattern in &rule.patterns {
            let offsets = ctx.offsets_for(&pattern.ident).clone();
            if offsets.is_empty() {
                continue;
            }
            let sample = offsets
                .iter()
                .take(3)
                .map(|o| format!("0x{o:x}"))
                .collect::<Vec<_>>()
                .join(", ");
            matches.push(format!(
                "{} · {} ocorrência(s) em {}",
                pattern.ident,
                offsets.len(),
                sample
            ));
        }
        results.push(ScanResult {
            rule: rule.name.clone(),
            severity: rule.severity,
            description: rule.description.clone(),
            matches,
        });
    }
    results
}

/// Carrega todos os `.yar`/`.yara` de um diretório.
pub fn load_rules(dir: &std::path::Path) -> (Vec<Rule>, Vec<String>) {
    let mut rules = Vec::new();
    let mut errors = Vec::new();
    let Ok(read) = std::fs::read_dir(dir) else {
        return (rules, errors);
    };
    for entry in read.flatten() {
        let path = entry.path();
        let is_rule = path
            .extension()
            .map(|ext| {
                let ext = ext.to_string_lossy().to_lowercase();
                ext == "yar" || ext == "yara"
            })
            .unwrap_or(false);
        if !is_rule {
            continue;
        }
        match std::fs::read_to_string(&path) {
            Ok(source) => {
                let (compiled, failures) = compile_report(&source);
                if failures > 0 {
                    errors.push(format!(
                        "{}: {} regra(s) não compilada(s)",
                        path.file_name().unwrap_or_default().to_string_lossy(),
                        failures
                    ));
                }
                rules.extend(compiled);
            }
            Err(err) => errors.push(format!("{}: {err}", path.display())),
        }
    }
    (rules, errors)
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_rules_compile_clean() {
        let source = include_str!("../rules/default.yar");
        let (rules, failures) = compile_report(source);
        assert_eq!(failures, 0, "todas as regras base precisam compilar");
        assert!(rules.len() >= 12, "esperado o pacote completo de regras");
    }

    #[test]
    fn matches_text_and_hex() {
        let source = r#"
rule Teste_Texto {
    strings:
        $a = "hello" nocase
        $b = { 4D 5A ?? 00 }
    condition:
        $a and $b
}
"#;
        let rules = compile(source);
        assert_eq!(rules.len(), 1);
        let data = b"HELLO MZ\x90\x00 mundo";
        let results = scan_buffer(&rules, data);
        assert_eq!(results.len(), 1, "texto + hex devem casar");
    }

    #[test]
    fn counts_and_groups() {
        let source = r#"
rule Contagem {
    strings:
        $a = "ab"
        $b = "zz"
        $c = "cd"
    condition:
        #a == 3 and 2 of ($b, $c)
}
"#;
        let rules = compile(source);
        assert_eq!(rules.len(), 1);
        let data = b"ab ab ab cd zz";
        let results = scan_buffer(&rules, data);
        assert_eq!(results.len(), 1, "contador + grupo devem casar");
    }

    #[test]
    fn filesize_and_header() {
        let source = r#"
rule Cabecalho {
    condition:
        filesize < 1KB and uint16(0) == 0x5A4D
}
"#;
        let rules = compile(source);
        let data = b"MZ\x90\x00 curto";
        assert_eq!(scan_buffer(&rules, data).len(), 1);
        let big = vec![0x4D, 0x5A, 0x90, 0x00];
        assert_eq!(scan_buffer(&rules, &big).len(), 1);
    }

    #[test]
    fn hex_jump_matches() {
        let source = r#"
rule Salto {
    strings:
        $a = { 41 [2-4] 42 }
    condition:
        $a
}
"#;
        let rules = compile(source);
        assert_eq!(scan_buffer(&rules, b"AxxB").len(), 1);
        assert_eq!(scan_buffer(&rules, b"AxxxxB").len(), 1);
        assert_eq!(scan_buffer(&rules, b"AxxxxxxB").len(), 0);
    }
}
