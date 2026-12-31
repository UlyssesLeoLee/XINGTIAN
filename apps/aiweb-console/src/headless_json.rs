//! Dependency-free strict JSON value, parser and serializer for the headless
//! HTTP API and MCP server.
//!
//! Numbers are stored as their exact source literal (`Number(String)`) so large
//! `u64` fencing epochs and timestamps never lose precision through `f64`.
//! The parser rejects duplicate object keys, trailing garbage, invalid escapes,
//! raw control characters and nesting deeper than `MAX_JSON_DEPTH`.

use std::fmt;

pub const MAX_JSON_DEPTH: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(String),
    String(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        match self {
            JsonValue::Object(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            JsonValue::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            JsonValue::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            JsonValue::Number(n) => n.parse::<i64>().ok(),
            _ => None,
        }
    }

    pub fn as_u64(&self) -> Option<u64> {
        match self {
            JsonValue::Number(n) => n.parse::<u64>().ok(),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            JsonValue::Number(n) => n.parse::<f64>().ok().filter(|v| v.is_finite()),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[JsonValue]> {
        match self {
            JsonValue::Array(items) => Some(items.as_slice()),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&[(String, JsonValue)]> {
        match self {
            JsonValue::Object(entries) => Some(entries.as_slice()),
            _ => None,
        }
    }

    pub fn is_null(&self) -> bool {
        matches!(self, JsonValue::Null)
    }

    pub fn is_object(&self) -> bool {
        matches!(self, JsonValue::Object(_))
    }

    pub fn str(value: impl Into<String>) -> Self {
        JsonValue::String(value.into())
    }

    pub fn num_i64(value: i64) -> Self {
        JsonValue::Number(value.to_string())
    }

    pub fn num_u64(value: u64) -> Self {
        JsonValue::Number(value.to_string())
    }

    pub fn num_f64(value: f64) -> Self {
        if value.is_finite() {
            if value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
                JsonValue::Number(format!("{}", value as i64))
            } else {
                JsonValue::Number(format!("{value}"))
            }
        } else {
            JsonValue::Null
        }
    }

    pub fn arr(items: Vec<JsonValue>) -> Self {
        JsonValue::Array(items)
    }

    pub fn obj(entries: Vec<(String, JsonValue)>) -> Self {
        JsonValue::Object(entries)
    }

    pub fn to_json_string(&self) -> String {
        let mut out = String::new();
        write_json(self, &mut out);
        out
    }
}

impl fmt::Display for JsonValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_json_string())
    }
}

pub fn field(key: impl Into<String>, value: JsonValue) -> (String, JsonValue) {
    (key.into(), value)
}

pub fn json_escape_into(value: &str, out: &mut String) {
    out.push('"');
    for ch in value.chars() {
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

fn write_json(value: &JsonValue, out: &mut String) {
    match value {
        JsonValue::Null => out.push_str("null"),
        JsonValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        JsonValue::Number(n) => out.push_str(n),
        JsonValue::String(s) => json_escape_into(s, out),
        JsonValue::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_json(item, out);
            }
            out.push(']');
        }
        JsonValue::Object(entries) => {
            out.push('{');
            for (i, (k, v)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                json_escape_into(k, out);
                out.push(':');
                write_json(v, out);
            }
            out.push('}');
        }
    }
}

pub fn parse_json(input: &str) -> Result<JsonValue, String> {
    let mut parser = Parser {
        bytes: input.as_bytes(),
        pos: 0,
        input,
    };
    parser.skip_ws();
    let value = parser.parse_value(0)?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return Err(format!("trailing characters at byte {}", parser.pos));
    }
    Ok(value)
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
    input: &'a str,
}

impl<'a> Parser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\n' | b'\r')
        {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn expect_byte(&mut self, b: u8) -> Result<(), String> {
        if self.peek() == Some(b) {
            self.pos += 1;
            Ok(())
        } else {
            Err(format!("expected '{}' at byte {}", b as char, self.pos))
        }
    }

    fn parse_value(&mut self, depth: usize) -> Result<JsonValue, String> {
        if depth > MAX_JSON_DEPTH {
            return Err(format!("nesting depth exceeds {MAX_JSON_DEPTH}"));
        }
        self.skip_ws();
        match self.peek() {
            Some(b'n') => self.parse_literal("null", JsonValue::Null),
            Some(b't') => self.parse_literal("true", JsonValue::Bool(true)),
            Some(b'f') => self.parse_literal("false", JsonValue::Bool(false)),
            Some(b'"') => self.parse_string().map(JsonValue::String),
            Some(b'[') => self.parse_array(depth + 1),
            Some(b'{') => self.parse_object(depth + 1),
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            Some(other) => Err(format!(
                "unexpected character '{}' at byte {}",
                other as char, self.pos
            )),
            None => Err("unexpected end of JSON input".to_string()),
        }
    }

    fn parse_literal(&mut self, lit: &str, val: JsonValue) -> Result<JsonValue, String> {
        if self.input[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(format!("invalid literal at byte {}", self.pos))
        }
    }

    fn parse_array(&mut self, depth: usize) -> Result<JsonValue, String> {
        self.expect_byte(b'[')?;
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            items.push(self.parse_value(depth)?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                    self.skip_ws();
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonValue::Array(items));
                }
                _ => return Err(format!("expected ',' or ']' at byte {}", self.pos)),
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonValue, String> {
        self.expect_byte(b'{')?;
        self.skip_ws();
        let mut entries: Vec<(String, JsonValue)> = Vec::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(entries));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(format!("expected object key string at byte {}", self.pos));
            }
            let key = self.parse_string()?;
            if entries.iter().any(|(k, _)| k == &key) {
                return Err(format!("duplicate object key '{key}'"));
            }
            self.skip_ws();
            self.expect_byte(b':')?;
            let value = self.parse_value(depth)?;
            entries.push((key, value));
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonValue::Object(entries));
                }
                _ => return Err(format!("expected ',' or '}}' at byte {}", self.pos)),
            }
        }
    }

    fn parse_number(&mut self) -> Result<JsonValue, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => {
                self.pos += 1;
                if matches!(self.peek(), Some(b'0'..=b'9')) {
                    return Err(format!("leading zero in number at byte {start}"));
                }
            }
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err(format!("invalid number at byte {start}")),
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            let frac_start = self.pos;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
            if self.pos == frac_start {
                return Err(format!("missing fraction digits at byte {}", self.pos));
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            let exp_start = self.pos;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
            if self.pos == exp_start {
                return Err(format!("missing exponent digits at byte {}", self.pos));
            }
        }
        Ok(JsonValue::Number(self.input[start..self.pos].to_string()))
    }

    fn parse_hex4(&mut self) -> Result<u32, String> {
        if self.pos + 4 > self.bytes.len() {
            return Err("truncated \\u escape".to_string());
        }
        let hex = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
            .map_err(|_| "invalid \\u hex".to_string())?;
        let v = u32::from_str_radix(hex, 16).map_err(|_| format!("invalid \\u{hex} escape"))?;
        self.pos += 4;
        Ok(v)
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.expect_byte(b'"')?;
        let mut out = String::new();
        loop {
            let b = self
                .peek()
                .ok_or_else(|| "unterminated string".to_string())?;
            match b {
                b'"' => {
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.pos += 1;
                    let esc = self
                        .peek()
                        .ok_or_else(|| "unterminated escape".to_string())?;
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{08}'),
                        b'f' => out.push('\u{0C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let u1 = self.parse_hex4()?;
                            let code = if (0xD800..=0xDBFF).contains(&u1) {
                                if self.pos + 2 > self.bytes.len()
                                    || &self.bytes[self.pos..self.pos + 2] != b"\\u"
                                {
                                    return Err("high surrogate without low surrogate".to_string());
                                }
                                self.pos += 2;
                                let u2 = self.parse_hex4()?;
                                if !(0xDC00..=0xDFFF).contains(&u2) {
                                    return Err("invalid low surrogate".to_string());
                                }
                                0x10000 + ((u1 - 0xD800) << 10) + (u2 - 0xDC00)
                            } else if (0xDC00..=0xDFFF).contains(&u1) {
                                return Err("lone low surrogate".to_string());
                            } else {
                                u1
                            };
                            out.push(
                                char::from_u32(code)
                                    .ok_or_else(|| "invalid unicode scalar".to_string())?,
                            );
                        }
                        _ => return Err(format!("invalid escape '\\{}'", esc as char)),
                    }
                }
                0x00..=0x1F => {
                    return Err(format!(
                        "raw control character in string at byte {}",
                        self.pos
                    ));
                }
                0x20..=0x7F => {
                    out.push(b as char);
                    self.pos += 1;
                }
                _ => {
                    let rest = &self.input[self.pos..];
                    let ch = rest
                        .chars()
                        .next()
                        .ok_or_else(|| "invalid utf-8 boundary".to_string())?;
                    out.push(ch);
                    self.pos += ch.len_utf8();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_preserves_u64_precision_and_unicode() {
        let src =
            r#"{"epoch":18446744073709551615,"s":"中文😀","arr":[1,-2.5,1e3,true,false,null]}"#;
        let v = parse_json(src).unwrap();
        assert_eq!(v.get("epoch").and_then(JsonValue::as_u64), Some(u64::MAX));
        assert_eq!(v.get("s").and_then(JsonValue::as_str), Some("中文😀"));
        let encoded = v.to_json_string();
        assert_eq!(parse_json(&encoded).unwrap(), v);
    }

    #[test]
    fn surrogate_pair_and_escapes_decode() {
        let v = parse_json(r#""\u4f60\u597d \ud83d\ude00 \n\t\"\\""#).unwrap();
        assert_eq!(v.as_str(), Some("你好 😀 \n\t\"\\"));
    }

    #[test]
    fn rejects_duplicates_trailing_and_bad_numbers() {
        assert!(parse_json(r#"{"a":1,"a":2}"#).is_err());
        assert!(parse_json("[1,2] extra").is_err());
        assert!(parse_json("01").is_err());
        assert!(parse_json("1.").is_err());
        assert!(parse_json(r#""\ud800""#).is_err());
        assert!(parse_json("[1,]").is_err());
        assert!(parse_json("{\"a\":1,}").is_err());
    }

    #[test]
    fn depth_limit_is_enforced() {
        let deep = format!("{}1{}", "[".repeat(70), "]".repeat(70));
        assert!(parse_json(&deep).is_err());
    }

    #[test]
    fn non_finite_float_serializes_as_null() {
        assert_eq!(JsonValue::num_f64(f64::NAN), JsonValue::Null);
        assert_eq!(JsonValue::num_f64(1.25).to_json_string(), "1.25");
    }
}
