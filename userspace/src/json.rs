//! Minimal dependency-free JSON writer with insertion-ordered objects.
use std::fmt;
#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(i64),
    Float(f64),
    Str(String),
    Arr(Vec<Json>),
    /// Entries are emitted in vector order (no map reordering).
    Obj(Vec<(String, Json)>),
}
impl Json {
    pub fn obj<I, K>(entries: I) -> Json
    where
        I: IntoIterator<Item = (K, Json)>,
        K: Into<String>,
    {
        Json::Obj(
            entries
                .into_iter()
                .map(|(key, value)| (key.into(), value))
                .collect(),
        )
    }
    pub fn arr<I>(items: I) -> Json
    where
        I: IntoIterator<Item = Json>,
    {
        Json::Arr(items.into_iter().collect())
    }
}
impl From<bool> for Json {
    fn from(v: bool) -> Self {
        Json::Bool(v)
    }
}
impl From<i64> for Json {
    fn from(v: i64) -> Self {
        Json::Num(v)
    }
}
impl From<i32> for Json {
    fn from(v: i32) -> Self {
        Json::Num(i64::from(v))
    }
}
impl From<u64> for Json {
    fn from(v: u64) -> Self {
        Json::Num(v as i64)
    }
}
impl From<u32> for Json {
    fn from(v: u32) -> Self {
        Json::Num(i64::from(v))
    }
}
impl From<u8> for Json {
    fn from(v: u8) -> Self {
        Json::Num(i64::from(v))
    }
}
impl From<usize> for Json {
    fn from(v: usize) -> Self {
        Json::Num(v as i64)
    }
}
impl From<f64> for Json {
    fn from(v: f64) -> Self {
        Json::Float(v)
    }
}
impl From<&str> for Json {
    fn from(v: &str) -> Self {
        Json::Str(v.to_string())
    }
}
impl From<String> for Json {
    fn from(v: String) -> Self {
        Json::Str(v)
    }
}
impl<T: Into<Json>> From<Option<T>> for Json {
    fn from(v: Option<T>) -> Self {
        v.map_or(Json::Null, Into::into)
    }
}
fn escape_into(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}
fn write_value(value: &Json, out: &mut String) {
    match value {
        Json::Null => out.push_str("null"),
        Json::Bool(v) => out.push_str(if *v { "true" } else { "false" }),
        Json::Num(v) => out.push_str(&v.to_string()),
        Json::Float(v) => {
            if v.is_finite() {
                out.push_str(&v.to_string());
            } else {
                out.push_str("null");
            }
        }
        Json::Str(v) => escape_into(v, out),
        Json::Arr(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_value(item, out);
            }
            out.push(']');
        }
        Json::Obj(entries) => {
            out.push('{');
            for (i, (key, value)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                escape_into(key, out);
                out.push(':');
                write_value(value, out);
            }
            out.push('}');
        }
    }
}
impl fmt::Display for Json {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = String::new();
        write_value(self, &mut out);
        f.write_str(&out)
    }
}
impl Json {
    pub fn parse(input: &str) -> Result<Json, String> {
        let mut p = Parser {
            chars: input.chars().collect(),
            pos: 0,
        };
        p.skip();
        let value = p.value()?;
        p.skip();
        if p.pos != p.chars.len() {
            return Err(format!("json: trailing data at {}", p.pos));
        }
        Ok(value)
    }
}
struct Parser {
    chars: Vec<char>,
    pos: usize,
}
impl Parser {
    fn skip(&mut self) {
        while self.pos < self.chars.len() && self.chars[self.pos].is_whitespace() {
            self.pos += 1;
        }
    }
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }
    fn next(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += 1;
        Some(ch)
    }
    fn expect(&mut self, want: char) -> Result<(), String> {
        match self.next() {
            Some(ch) if ch == want => Ok(()),
            _ => Err(format!("json: expected '{want}' at {}", self.pos)),
        }
    }
    fn read_hex4(&mut self) -> Result<u32, String> {
        let mut code = 0u32;
        for _ in 0..4 {
            let h = self
                .next()
                .ok_or_else(|| "json: short unicode escape".to_string())?;
            code = code * 16
                + h.to_digit(16)
                    .ok_or_else(|| "json: bad unicode escape".to_string())?;
        }
        Ok(code)
    }
    fn value(&mut self) -> Result<Json, String> {
        self.skip();
        match self.peek() {
            Some('{') => self.object(),
            Some('[') => self.array(),
            Some('"') => self.string().map(Json::Str),
            Some('t') => self.literal("true", Json::Bool(true)),
            Some('f') => self.literal("false", Json::Bool(false)),
            Some('n') => self.literal("null", Json::Null),
            Some(c) if c == '-' || c.is_ascii_digit() => self.number(),
            Some(c) => Err(format!("json: unexpected '{c}' at {}", self.pos)),
            None => Err("json: unexpected end of input".to_string()),
        }
    }
    fn literal(&mut self, text: &str, value: Json) -> Result<Json, String> {
        for want in text.chars() {
            self.expect(want)?;
        }
        Ok(value)
    }
    fn string(&mut self) -> Result<String, String> {
        self.expect('"')?;
        let mut out = String::new();
        loop {
            let ch = self
                .next()
                .ok_or_else(|| "json: unterminated string".to_string())?;
            match ch {
                '"' => return Ok(out),
                '\\' => {
                    let esc = self.next().ok_or_else(|| "json: bad escape".to_string())?;
                    match esc {
                        '"' | '\\' | '/' => out.push(esc),
                        'b' => out.push('\u{08}'),
                        'f' => out.push('\u{0C}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => {
                            let code = self.read_hex4()?;
                            let cp = if (0xD800..=0xDBFF).contains(&code) {
                                self.expect('\\')?;
                                self.expect('u')?;
                                let low = self.read_hex4()?;
                                if !(0xDC00..=0xDFFF).contains(&low) {
                                    return Err("json: invalid unicode surrogate pair".to_string());
                                }
                                0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00)
                            } else if (0xDC00..=0xDFFF).contains(&code) {
                                return Err("json: lone unicode surrogate".to_string());
                            } else {
                                code
                            };
                            let c = char::from_u32(cp)
                                .ok_or_else(|| "json: invalid unicode escape".to_string())?;
                            out.push(c);
                        }
                        other => return Err(format!("json: bad escape '{other}'")),
                    }
                }
                c if c < '\u{20}' => return Err("json: control char in string".to_string()),
                c => out.push(c),
            }
        }
    }
    fn number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        while let Some(ch) = self.peek() {
            if ch.is_ascii_digit() || matches!(ch, '-' | '+' | '.' | 'e' | 'E') {
                self.pos += 1;
            } else {
                break;
            }
        }
        let raw: String = self.chars[start..self.pos].iter().collect();
        if raw.contains('.') || raw.contains('e') || raw.contains('E') {
            raw.parse::<f64>()
                .map(Json::Float)
                .map_err(|_| format!("json: bad number {raw}"))
        } else {
            raw.parse::<i64>()
                .map(Json::Num)
                .map_err(|_| format!("json: bad number {raw}"))
        }
    }
    fn array(&mut self) -> Result<Json, String> {
        self.expect('[')?;
        let mut items = Vec::new();
        self.skip();
        if self.peek() == Some(']') {
            self.pos += 1;
            return Ok(Json::Arr(items));
        }
        loop {
            items.push(self.value()?);
            self.skip();
            match self.next() {
                Some(',') => {}
                Some(']') => return Ok(Json::Arr(items)),
                _ => return Err(format!("json: expected ',' or ']' at {}", self.pos)),
            }
        }
    }
    fn object(&mut self) -> Result<Json, String> {
        self.expect('{')?;
        let mut entries = Vec::new();
        self.skip();
        if self.peek() == Some('}') {
            self.pos += 1;
            return Ok(Json::Obj(entries));
        }
        loop {
            self.skip();
            let key = self.string()?;
            self.skip();
            self.expect(':')?;
            let value = self.value()?;
            entries.push((key, value));
            self.skip();
            match self.next() {
                Some(',') => {}
                Some('}') => return Ok(Json::Obj(entries)),
                _ => return Err(format!("json: expected ',' or '}}' at {}", self.pos)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Json;

    #[test]
    fn unicode_surrogate_pair_round_trip() {
        let v = Json::Str("😀".to_string());
        let s = v.to_string();
        let parsed = Json::parse(&s).unwrap();
        assert_eq!(parsed, v);

        let parsed = Json::parse("\"\\uD83D\\uDE00\"").unwrap();
        assert_eq!(parsed, Json::Str("😀".to_string()));
    }

    #[test]
    fn lone_surrogate_is_rejected() {
        assert!(Json::parse("\"\\uD800\"").is_err());
        assert!(Json::parse("\"\\uDFFF\"").is_err());
        assert!(Json::parse("\"\\uDC00\"").is_err());
        assert!(Json::parse("\"\\uD83D\"").is_err());
        assert!(Json::parse("\"\\uD83D\\u0041\"").is_err());
    }
}
