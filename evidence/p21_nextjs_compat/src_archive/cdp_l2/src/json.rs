//! Minimal pure-std JSON parser and serializer.

#[derive(Clone, Debug, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    String(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        match self {
            JsonValue::Object(pairs) => pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(|v| match v {
            JsonValue::String(s) => Some(s.as_str()),
            _ => None,
        })
    }

    pub fn get_i64(&self, key: &str) -> Option<i64> {
        self.get(key).and_then(|v| v.as_i64())
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            JsonValue::Int(i) => Some(*i),
            JsonValue::Float(f) => Some(*f as i64),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            JsonValue::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[JsonValue]> {
        match self {
            JsonValue::Array(a) => Some(a.as_slice()),
            _ => None,
        }
    }

    pub fn to_json_string(&self) -> String {
        let mut out = String::new();
        self.write_json(&mut out);
        out
    }

    fn write_json(&self, out: &mut String) {
        match self {
            JsonValue::Null => out.push_str("null"),
            JsonValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            JsonValue::Int(i) => out.push_str(&i.to_string()),
            JsonValue::Float(f) => {
                if f.is_finite() {
                    let s = f.to_string();
                    out.push_str(&s);
                    if !s.contains('.') && !s.contains('e') && !s.contains('E') {
                        out.push_str(".0");
                    }
                } else {
                    out.push_str("null");
                }
            }
            JsonValue::String(s) => write_json_string(s, out),
            JsonValue::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write_json(out);
                }
                out.push(']');
            }
            JsonValue::Object(pairs) => {
                out.push('{');
                for (i, (k, v)) in pairs.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write_json_string(k, out);
                    out.push(':');
                    v.write_json(out);
                }
                out.push('}');
            }
        }
    }

    pub fn obj(pairs: Vec<(&str, JsonValue)>) -> JsonValue {
        JsonValue::Object(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }

    pub fn str(s: impl Into<String>) -> JsonValue {
        JsonValue::String(s.into())
    }
}

fn write_json_string(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

pub fn parse_json(input: &str) -> Result<JsonValue, String> {
    let bytes = input.as_bytes();
    let mut p = Parser { b: bytes, pos: 0 };
    p.skip_ws();
    let v = p.parse_value(0)?;
    p.skip_ws();
    if p.pos != p.b.len() {
        return Err(format!("trailing bytes in JSON at offset {}", p.pos));
    }
    Ok(v)
}

struct Parser<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.b.len() {
            match self.b[self.pos] {
                b' ' | b'\t' | b'\n' | b'\r' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn parse_value(&mut self, depth: usize) -> Result<JsonValue, String> {
        if depth > 128 {
            return Err("JSON nesting depth > 128 exceeded".to_string());
        }
        self.skip_ws();
        if self.pos >= self.b.len() {
            return Err("unexpected end of JSON".to_string());
        }
        match self.b[self.pos] {
            b'"' => Ok(JsonValue::String(self.parse_string()?)),
            b'{' => self.parse_object(depth + 1),
            b'[' => self.parse_array(depth + 1),
            b't' => {
                self.expect_lit(b"true")?;
                Ok(JsonValue::Bool(true))
            }
            b'f' => {
                self.expect_lit(b"false")?;
                Ok(JsonValue::Bool(false))
            }
            b'n' => {
                self.expect_lit(b"null")?;
                Ok(JsonValue::Null)
            }
            b'-' | b'0'..=b'9' => self.parse_number(),
            c => Err(format!("unexpected byte 0x{c:02x} at offset {}", self.pos)),
        }
    }

    fn expect_lit(&mut self, lit: &[u8]) -> Result<(), String> {
        if self.b.len() - self.pos < lit.len() || &self.b[self.pos..self.pos + lit.len()] != lit {
            return Err(format!("invalid literal at offset {}", self.pos));
        }
        self.pos += lit.len();
        Ok(())
    }

    fn parse_number(&mut self) -> Result<JsonValue, String> {
        let start = self.pos;
        if self.b[self.pos] == b'-' {
            self.pos += 1;
        }
        let mut is_float = false;
        while self.pos < self.b.len() {
            match self.b[self.pos] {
                b'0'..=b'9' => self.pos += 1,
                b'.' | b'e' | b'E' | b'+' | b'-' => {
                    is_float = true;
                    self.pos += 1;
                }
                _ => break,
            }
        }
        let s = std::str::from_utf8(&self.b[start..self.pos])
            .map_err(|e| format!("number utf8 error: {e}"))?;
        if !is_float {
            if let Ok(i) = s.parse::<i64>() {
                return Ok(JsonValue::Int(i));
            }
        }
        s.parse::<f64>()
            .map(JsonValue::Float)
            .map_err(|e| format!("invalid number '{s}': {e}"))
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        if self.pos + 4 > self.b.len() {
            return Err("incomplete \\u escape".to_string());
        }
        let s = std::str::from_utf8(&self.b[self.pos..self.pos + 4])
            .map_err(|e| e.to_string())?;
        let v = u16::from_str_radix(s, 16).map_err(|e| format!("bad \\u hex '{s}': {e}"))?;
        self.pos += 4;
        Ok(v)
    }

    fn parse_string(&mut self) -> Result<String, String> {
        if self.b[self.pos] != b'"' {
            return Err("expected opening quote".to_string());
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.b.len() {
            let c = self.b[self.pos];
            if c == b'"' {
                self.pos += 1;
                return Ok(out);
            }
            if c == b'\\' {
                self.pos += 1;
                if self.pos >= self.b.len() {
                    return Err("trailing backslash in string".to_string());
                }
                let esc = self.b[self.pos];
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\x08'),
                    b'f' => out.push('\x0c'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let u1 = self.parse_hex4()?;
                        let code = if (0xD800..=0xDBFF).contains(&u1) {
                            // High surrogate: require \uDC00..\uDFFF low surrogate.
                            if self.pos + 2 > self.b.len()
                                || self.b[self.pos] != b'\\'
                                || self.b[self.pos + 1] != b'u'
                            {
                                return Err("high surrogate missing low surrogate".to_string());
                            }
                            self.pos += 2;
                            let u2 = self.parse_hex4()?;
                            if !(0xDC00..=0xDFFF).contains(&u2) {
                                return Err("invalid low surrogate code unit".to_string());
                            }
                            0x10000 + (((u1 as u32 - 0xD800) << 10) | (u2 as u32 - 0xDC00))
                        } else if (0xDC00..=0xDFFF).contains(&u1) {
                            return Err("lone low surrogate in JSON string".to_string());
                        } else {
                            u1 as u32
                        };
                        let ch = char::from_u32(code).ok_or("invalid unicode scalar")?;
                        out.push(ch);
                    }
                    _ => return Err(format!("invalid escape 0x{esc:02x}")),
                }
            } else if c < 0x20 {
                return Err("unescaped control character in string".to_string());
            } else {
                // Decode one UTF-8 scalar.
                let start = self.pos;
                let width = if c < 0x80 {
                    1
                } else if c & 0xE0 == 0xC0 {
                    2
                } else if c & 0xF0 == 0xE0 {
                    3
                } else {
                    4
                };
                if start + width > self.b.len() {
                    return Err("truncated UTF-8 in string".to_string());
                }
                let slice = &self.b[start..start + width];
                let s = std::str::from_utf8(slice).map_err(|e| format!("bad UTF-8: {e}"))?;
                out.push_str(s);
                self.pos += width;
            }
        }
        Err("unterminated string".to_string())
    }

    fn parse_array(&mut self, depth: usize) -> Result<JsonValue, String> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        self.skip_ws();
        if self.pos < self.b.len() && self.b[self.pos] == b']' {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            items.push(self.parse_value(depth)?);
            self.skip_ws();
            if self.pos >= self.b.len() {
                return Err("unterminated array".to_string());
            }
            if self.b[self.pos] == b']' {
                self.pos += 1;
                return Ok(JsonValue::Array(items));
            }
            if self.b[self.pos] != b',' {
                return Err(format!("expected ',' in array at {}", self.pos));
            }
            self.pos += 1;
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonValue, String> {
        self.pos += 1; // '{'
        let mut pairs = Vec::new();
        self.skip_ws();
        if self.pos < self.b.len() && self.b[self.pos] == b'}' {
            self.pos += 1;
            return Ok(JsonValue::Object(pairs));
        }
        loop {
            self.skip_ws();
            if self.pos >= self.b.len() || self.b[self.pos] != b'"' {
                return Err(format!("expected string key at {}", self.pos));
            }
            let key = self.parse_string()?;
            self.skip_ws();
            if self.pos >= self.b.len() || self.b[self.pos] != b':' {
                return Err(format!("expected ':' at {}", self.pos));
            }
            self.pos += 1;
            let val = self.parse_value(depth)?;
            pairs.push((key, val));
            self.skip_ws();
            if self.pos >= self.b.len() {
                return Err("unterminated object".to_string());
            }
            if self.b[self.pos] == b'}' {
                self.pos += 1;
                return Ok(JsonValue::Object(pairs));
            }
            if self.b[self.pos] != b',' {
                return Err(format!("expected ',' in object at {}", self.pos));
            }
            self.pos += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cdp_nested_response_with_unicode_and_escapes() {
        let raw = r#"{"id":42,"result":{"result":{"type":"string","value":"line1\n\"quoted\"\\tab\t\u4f60\u597d \uD83D\uDE00\u0000"},"num":-12.5e2,"arr":[true,false,null,0],"big":9007199254740991}}"#;
        let v = parse_json(raw).unwrap();
        assert_eq!(v.get_i64("id"), Some(42));
        let res = v.get("result").unwrap().get("result").unwrap();
        assert_eq!(
            res.get_str("value").unwrap(),
            "line1\n\"quoted\"\\tab\t你好 😀\0"
        );
        assert_eq!(v.get("result").unwrap().get("num"), Some(&JsonValue::Float(-1250.0)));
        assert_eq!(v.get("result").unwrap().get("big").unwrap().as_i64(), Some(9007199254740991));
        let round = parse_json(&v.to_json_string()).unwrap();
        assert_eq!(round, v);
    }

    #[test]
    fn serializer_escapes_control_and_quotes() {
        let v = JsonValue::str("a\"b\\c\nd\x01");
        assert_eq!(v.to_json_string(), "\"a\\\"b\\\\c\\nd\\u0001\"");
        assert_eq!(parse_json(&v.to_json_string()).unwrap(), v);
    }

    #[test]
    fn rejects_malformed_json() {
        assert!(parse_json("{\"a\":}").is_err());
        assert!(parse_json("[1,2").is_err());
        assert!(parse_json("\"\\uD800\"").is_err()); // lone high surrogate
        assert!(parse_json("{} garbage").is_err());
    }
}
