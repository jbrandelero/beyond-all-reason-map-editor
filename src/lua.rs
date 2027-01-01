//! Writes Lua tables, and reads the plain data part of files such as mapinfo.lua.

use std::fmt::Write;

#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Num(f64),
    Str(String),
    Bool(bool),
    /// Named entries, then positional ones with their 1-based index as the name.
    Table(Vec<(String, Val)>),
    Nil,
}

impl From<f32> for Val {
    fn from(v: f32) -> Self {
        Val::Num((v as f64 * 1e5).round() / 1e5)
    }
}
impl From<bool> for Val {
    fn from(v: bool) -> Self {
        Val::Bool(v)
    }
}
impl From<&str> for Val {
    fn from(v: &str) -> Self {
        Val::Str(v.into())
    }
}
impl From<[f32; 3]> for Val {
    fn from(v: [f32; 3]) -> Self {
        list(v)
    }
}
impl From<[f32; 4]> for Val {
    fn from(v: [f32; 4]) -> Self {
        list(v)
    }
}

pub fn list<T: Into<Val>>(v: impl IntoIterator<Item = T>) -> Val {
    Val::Table(v.into_iter().enumerate().map(|(i, v)| ((i + 1).to_string(), v.into())).collect())
}

/// `tab![ key: value, ... ]`
#[macro_export]
macro_rules! tab {
    ($($k:ident : $v:expr),* $(,)?) => { $crate::lua::Val::Table(vec![$((stringify!($k).to_string(), $crate::lua::Val::from($v))),*]) };
}

impl Val {
    /// Case-insensitive lookup, as the engine does it.
    pub fn get(&self, k: &str) -> &Val {
        match self {
            Val::Table(t) => t.iter().find(|e| e.0.eq_ignore_ascii_case(k)).map(|e| &e.1).unwrap_or(&Val::Nil),
            _ => &Val::Nil,
        }
    }
    pub fn has(&self, k: &str) -> bool {
        matches!(self, Val::Table(t) if t.iter().any(|e| e.0.eq_ignore_ascii_case(k)))
    }
    /// Sets an entry, keeping the way its name is written.
    pub fn set(&mut self, k: &str, v: Val) {
        if let Val::Table(t) = self {
            match t.iter_mut().find(|e| e.0.eq_ignore_ascii_case(k)) {
                Some(e) => e.1 = v,
                None => t.push((k.into(), v)),
            }
        }
    }
    /// The table under this name, made if it is missing.
    pub fn sub(&mut self, k: &str) -> &mut Val {
        if !matches!(self, Val::Table(_)) {
            *self = Val::Table(vec![]);
        }
        if !matches!(self.get(k), Val::Table(_)) {
            self.set(k, Val::Table(vec![]));
        }
        let Val::Table(t) = self else { unreachable!() };
        &mut t.iter_mut().find(|e| e.0.eq_ignore_ascii_case(k)).unwrap().1
    }
    /// Every text inside.
    pub fn strings(&self, out: &mut Vec<String>) {
        match self {
            Val::Str(s) => out.push(s.clone()),
            Val::Table(t) => t.iter().for_each(|e| e.1.strings(out)),
            _ => {}
        }
    }
    pub fn num(&self) -> Option<f32> {
        match self {
            Val::Num(n) => Some(*n as f32),
            Val::Str(s) => s.trim().parse().ok(),
            _ => None,
        }
    }
    pub fn str(&self) -> Option<&str> {
        match self {
            Val::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn vec3(&self) -> Option<[f32; 3]> {
        Some([self.get("1").num()?, self.get("2").num()?, self.get("3").num()?])
    }
    fn write(&self, o: &mut String, ind: usize) {
        match self {
            Val::Num(n) => drop(write!(o, "{n}")),
            Val::Bool(b) => drop(write!(o, "{b}")),
            Val::Nil => o.push_str("nil"),
            Val::Str(s) => {
                o.push('"');
                for c in s.chars() {
                    match c {
                        '"' | '\\' => o.extend(['\\', c]),
                        '\n' => o.push_str("\\n"),
                        '\r' => {}
                        c => o.push(c),
                    }
                }
                o.push('"');
            }
            Val::Table(t) => {
                let array = t.iter().enumerate().all(|(i, e)| e.0 == (i + 1).to_string());
                if array && t.iter().all(|e| !matches!(e.1, Val::Table(_))) {
                    o.push_str("{ ");
                    for (i, e) in t.iter().enumerate() {
                        if i > 0 {
                            o.push_str(", ");
                        }
                        e.1.write(o, ind);
                    }
                    o.push_str(" }");
                    return;
                }
                o.push_str("{\n");
                for (k, v) in t {
                    o.extend(std::iter::repeat_n('\t', ind + 1));
                    if !array {
                        let ident = k.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                        if ident {
                            o.push_str(k);
                        } else if k.parse::<i64>().is_ok() {
                            let _ = write!(o, "[{k}]");
                        } else {
                            o.push('[');
                            Val::Str(k.clone()).write(o, 0);
                            o.push(']');
                        }
                        o.push_str(" = ");
                    }
                    v.write(o, ind + 1);
                    o.push_str(",\n");
                }
                o.extend(std::iter::repeat_n('\t', ind));
                o.push('}');
            }
        }
    }
    /// A file that returns this table.
    pub fn file(&self, comment: &str) -> String {
        let mut o = format!("-- {comment}\n\nlocal t = ");
        self.write(&mut o, 0);
        o.push_str("\n\nreturn t\n");
        o
    }
}

/// Parses the first table assigned at the top level of a file. Anything that needs
/// running code (function calls, sums) becomes nil instead of an error.
pub fn parse(src: &str) -> Val {
    let b: Vec<char> = src.chars().collect();
    let mut p = P { b, i: 0 };
    while p.i < p.b.len() {
        p.space();
        match p.peek() {
            '{' => {
                let v = p.table();
                if matches!(&v, Val::Table(t) if !t.is_empty()) {
                    return v;
                }
            }
            '"' | '\'' => drop(p.value()),
            _ => p.i += 1,
        }
    }
    Val::Nil
}

struct P {
    b: Vec<char>,
    i: usize,
}

impl P {
    fn peek(&self) -> char {
        self.b.get(self.i).copied().unwrap_or('\0')
    }
    fn at(&self, s: &str) -> bool {
        s.chars().enumerate().all(|(k, c)| self.b.get(self.i + k) == Some(&c))
    }
    fn space(&mut self) {
        loop {
            while self.i < self.b.len() && self.peek().is_whitespace() {
                self.i += 1;
            }
            if self.at("--[[") {
                while self.i < self.b.len() && !self.at("]]") {
                    self.i += 1;
                }
                self.i += 2;
            } else if self.at("--") {
                while self.i < self.b.len() && self.peek() != '\n' {
                    self.i += 1;
                }
            } else {
                return;
            }
        }
    }
    fn word(&mut self) -> String {
        let s = self.i;
        while self.peek().is_alphanumeric() || self.peek() == '_' {
            self.i += 1;
        }
        self.b[s..self.i].iter().collect()
    }
    fn string(&mut self) -> String {
        let q = self.peek();
        self.i += 1;
        let mut s = String::new();
        while self.i < self.b.len() && self.peek() != q {
            if self.peek() == '\\' {
                self.i += 1;
                s.push(match self.peek() { 'n' => '\n', 't' => '\t', c => c });
            } else {
                s.push(self.peek());
            }
            self.i += 1;
        }
        self.i += 1;
        s
    }
    fn value(&mut self) -> Val {
        self.space();
        let v = match self.peek() {
            '{' => self.table(),
            '"' | '\'' => Val::Str(self.string()),
            '[' if self.at("[[") => {
                self.i += 2;
                let s = self.i;
                while self.i < self.b.len() && !self.at("]]") {
                    self.i += 1;
                }
                let v: String = self.b[s..self.i].iter().collect();
                self.i += 2;
                Val::Str(v)
            }
            c if c.is_ascii_digit() || c == '-' || c == '.' => {
                let s = self.i;
                self.i += 1;
                while self.peek().is_ascii_alphanumeric() || self.peek() == '.' || (matches!(self.peek(), '-' | '+') && matches!(self.b[self.i - 1], 'e' | 'E')) {
                    self.i += 1;
                }
                let t: String = self.b[s..self.i].iter().filter(|c| !c.is_whitespace()).collect();
                let hex = t.strip_prefix("0x").and_then(|h| i64::from_str_radix(h, 16).ok());
                hex.map(|h| h as f64).or(t.parse().ok()).map(Val::Num).unwrap_or(Val::Nil)
            }
            _ => match self.word().as_str() {
                "true" => Val::Bool(true),
                "false" => Val::Bool(false),
                _ => Val::Nil,
            },
        };
        // an expression goes on after the first value: skip it
        self.space();
        if !matches!(self.peek(), ',' | ';' | '}' | ']' | '\0') {
            let mut depth = 0;
            while self.i < self.b.len() {
                match self.peek() {
                    '(' | '{' | '[' => depth += 1,
                    ')' | '}' | ']' if depth == 0 => break,
                    ')' | '}' | ']' => depth -= 1,
                    ',' | ';' if depth == 0 => break,
                    '"' | '\'' => {
                        self.string();
                        continue;
                    }
                    '\n' if depth == 0 => return v,
                    _ => {}
                }
                self.i += 1;
            }
            return Val::Nil;
        }
        v
    }
    fn table(&mut self) -> Val {
        self.i += 1;
        let (mut t, mut n) = (vec![], 0);
        loop {
            self.space();
            if self.peek() == '}' || self.i >= self.b.len() {
                self.i += 1;
                return Val::Table(t);
            }
            if matches!(self.peek(), ',' | ';') {
                self.i += 1;
                continue;
            }
            let start = self.i;
            let mut key = None;
            if self.peek() == '[' && !self.at("[[") {
                self.i += 1;
                key = match self.value() {
                    Val::Num(n) => Some(n.to_string()),
                    Val::Str(s) => Some(s),
                    _ => Some(String::new()),
                };
                while self.i < self.b.len() && self.peek() != ']' {
                    self.i += 1;
                }
                self.i += 1;
            } else if self.peek().is_alphabetic() || self.peek() == '_' {
                key = Some(self.word());
            }
            self.space();
            if key.is_some() && self.peek() == '=' && !self.at("==") {
                self.i += 1;
            } else {
                key = None;
                self.i = start;
            }
            let v = self.value();
            let k = key.unwrap_or_else(|| {
                n += 1;
                n.to_string()
            });
            t.push((k, v));
            if self.i == start {
                self.i += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_what_it_writes() {
        let v = tab![name: "A \"b\" \\ c", n: 1.5, yes: true, c: [0.1, 0.2, 0.3], teams: Val::Table(vec![("0".into(), tab![x: 5.0])])];
        assert_eq!(parse(&v.file("x")), v);
    }
    #[test]
    fn skips_code() {
        let v = parse("local x = foo('a')\n--[[ { bad = 1 } ]]\nlocal mapinfo = { a = 1, b = x + 2, f = function() return {1} end, ['c d'] = -3e2; 7, sub = {maxMetal = .5,}, }\nreturn mapinfo");
        assert_eq!(v.get("A").num(), Some(1.0));
        assert_eq!(v.get("c d").num(), Some(-300.0));
        assert_eq!(v.get("1").num(), Some(7.0));
        assert_eq!(v.get("sub").get("maxmetal").num(), Some(0.5));
    }
}
