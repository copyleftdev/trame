//! Minimal JSON types, serializer, and deserializer.
//!
//! Zero external dependencies. Provides a [`JsonValue`] enum with pretty and
//! compact serialization plus a recursive-descent parser for JSON strings.

use std::collections::BTreeMap;
use std::fmt;

// ---------------------------------------------------------------------------
// JSON Value type
// ---------------------------------------------------------------------------

/// A JSON value.
#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    /// JSON `null`.
    Null,
    /// JSON boolean.
    Bool(bool),
    /// JSON number (stored as `f64`).
    Number(f64),
    /// JSON string.
    String(String),
    /// JSON array.
    Array(Vec<JsonValue>),
    /// JSON object (ordered by key for determinism).
    Object(BTreeMap<String, JsonValue>),
}

impl JsonValue {
    // -- Accessor helpers ---------------------------------------------------

    /// Return the value as a `&str` if it is a `String`.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s),
            _ => None,
        }
    }

    /// Return the value as a slice of `JsonValue` if it is an `Array`.
    pub fn as_array(&self) -> Option<&[JsonValue]> {
        match self {
            Self::Array(a) => Some(a),
            _ => None,
        }
    }

    /// Return the value as a `BTreeMap` reference if it is an `Object`.
    pub fn as_object(&self) -> Option<&BTreeMap<String, JsonValue>> {
        match self {
            Self::Object(m) => Some(m),
            _ => None,
        }
    }

    /// Return the value as `f64` if it is a `Number`.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Number(n) => Some(*n),
            _ => None,
        }
    }

    /// Returns `true` if this value is `Null`.
    pub fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }

    // -- Serialization ------------------------------------------------------

    /// Serialize to a pretty-printed JSON string (2-space indent).
    ///
    /// The output ends with a trailing newline.
    pub fn to_string_pretty(&self) -> String {
        let mut out = String::new();
        write_pretty(&mut out, self, 0);
        out.push('\n');
        out
    }

    /// Serialize to a compact (minified) JSON string.
    pub fn to_string_compact(&self) -> String {
        let mut out = String::new();
        write_compact(&mut out, self);
        out
    }

    // -- Deserialization ----------------------------------------------------

    /// Parse a JSON string into a `JsonValue`.
    ///
    /// # Errors
    ///
    /// Returns [`JsonError`] on malformed input.
    pub fn parse(input: &str) -> Result<Self, JsonError> {
        let mut parser = JsonParser::new(input);
        let value = parser.parse_value()?;
        parser.skip_whitespace();
        if parser.pos < parser.input.len() {
            return Err(parser.error("trailing characters after JSON value"));
        }
        Ok(value)
    }
}

impl fmt::Display for JsonValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_string_compact())
    }
}

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

/// An error encountered while parsing JSON.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonError {
    /// Human-readable description.
    pub message: String,
    /// Byte offset in the input.
    pub offset: usize,
}

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "JSON error at byte {}: {}", self.offset, self.message)
    }
}

impl std::error::Error for JsonError {}

// ---------------------------------------------------------------------------
// Compact serializer
// ---------------------------------------------------------------------------

fn write_compact(out: &mut String, value: &JsonValue) {
    match value {
        JsonValue::Null => out.push_str("null"),
        JsonValue::Bool(true) => out.push_str("true"),
        JsonValue::Bool(false) => out.push_str("false"),
        JsonValue::Number(n) => write_number(out, *n),
        JsonValue::String(s) => write_json_string(out, s),
        JsonValue::Array(arr) => {
            out.push('[');
            for (i, v) in arr.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_compact(out, v);
            }
            out.push(']');
        }
        JsonValue::Object(map) => {
            out.push('{');
            for (i, (k, v)) in map.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_json_string(out, k);
                out.push(':');
                write_compact(out, v);
            }
            out.push('}');
        }
    }
}

// ---------------------------------------------------------------------------
// Pretty serializer
// ---------------------------------------------------------------------------

fn write_pretty(out: &mut String, value: &JsonValue, depth: usize) {
    match value {
        JsonValue::Null => out.push_str("null"),
        JsonValue::Bool(true) => out.push_str("true"),
        JsonValue::Bool(false) => out.push_str("false"),
        JsonValue::Number(n) => write_number(out, *n),
        JsonValue::String(s) => write_json_string(out, s),
        JsonValue::Array(arr) => {
            if arr.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push_str("[\n");
            for (i, v) in arr.iter().enumerate() {
                indent(out, depth + 1);
                write_pretty(out, v, depth + 1);
                if i + 1 < arr.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            indent(out, depth);
            out.push(']');
        }
        JsonValue::Object(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push_str("{\n");
            let len = map.len();
            for (i, (k, v)) in map.iter().enumerate() {
                indent(out, depth + 1);
                write_json_string(out, k);
                out.push_str(": ");
                write_pretty(out, v, depth + 1);
                if i + 1 < len {
                    out.push(',');
                }
                out.push('\n');
            }
            indent(out, depth);
            out.push('}');
        }
    }
}

fn indent(out: &mut String, depth: usize) {
    for _ in 0..depth {
        out.push_str("  ");
    }
}

// ---------------------------------------------------------------------------
// Number formatting
// ---------------------------------------------------------------------------

/// Write a JSON number. If the value is a whole number that fits in i64, write
/// without a decimal point. Otherwise use Rust's default float formatting.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn write_number(out: &mut String, n: f64) {
    if n.is_finite() && n.fract() == 0.0 && n.abs() < (i64::MAX as f64) {
        let i = n as i64;
        out.push_str(&i.to_string());
    } else if n.is_finite() {
        use std::fmt::Write as _;
        let _ = write!(out, "{n}");
    } else {
        // JSON has no NaN/Infinity — emit null
        out.push_str("null");
    }
}

// ---------------------------------------------------------------------------
// String escaping
// ---------------------------------------------------------------------------

fn write_json_string(out: &mut String, s: &str) {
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
            c if c < '\u{20}' => {
                // Other control characters: use \u00XX
                use std::fmt::Write as _;
                let code = c as u32;
                let _ = write!(out, "\\u{code:04x}");
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

// ===========================================================================
// JSON Parser (recursive descent)
// ===========================================================================

struct JsonParser<'a> {
    input: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            input: input.as_bytes(),
            pos: 0,
        }
    }

    fn error(&self, msg: &str) -> JsonError {
        JsonError {
            message: msg.to_string(),
            offset: self.pos,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.input.get(self.pos).copied()
    }

    fn advance(&mut self) -> Option<u8> {
        let b = self.input.get(self.pos).copied()?;
        self.pos += 1;
        Some(b)
    }

    fn expect(&mut self, expected: u8) -> Result<(), JsonError> {
        match self.advance() {
            Some(b) if b == expected => Ok(()),
            Some(b) => Err(self.error(&format!(
                "expected '{}', found '{}'",
                expected as char, b as char
            ))),
            None => Err(self.error(&format!(
                "expected '{}', found end of input",
                expected as char
            ))),
        }
    }

    fn skip_whitespace(&mut self) {
        while self.pos < self.input.len() {
            match self.input[self.pos] {
                b' ' | b'\t' | b'\n' | b'\r' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn parse_value(&mut self) -> Result<JsonValue, JsonError> {
        self.skip_whitespace();
        match self.peek() {
            Some(b'"') => self.parse_string().map(JsonValue::String),
            Some(b'{') => self.parse_object(),
            Some(b'[') => self.parse_array(),
            Some(b't') => self.parse_literal(b"true", JsonValue::Bool(true)),
            Some(b'f') => self.parse_literal(b"false", JsonValue::Bool(false)),
            Some(b'n') => self.parse_literal(b"null", JsonValue::Null),
            Some(b) if b == b'-' || b.is_ascii_digit() => self.parse_number(),
            Some(b) => Err(self.error(&format!("unexpected character '{}'", b as char))),
            None => Err(self.error("unexpected end of input")),
        }
    }

    fn parse_literal(
        &mut self,
        expected: &[u8],
        value: JsonValue,
    ) -> Result<JsonValue, JsonError> {
        for &b in expected {
            match self.advance() {
                Some(actual) if actual == b => {}
                _ => {
                    return Err(self.error(&format!(
                        "invalid literal, expected '{}'",
                        std::str::from_utf8(expected).unwrap_or("???")
                    )));
                }
            }
        }
        Ok(value)
    }

    fn parse_string(&mut self) -> Result<String, JsonError> {
        self.expect(b'"')?;
        let mut s = String::new();
        loop {
            match self.advance() {
                Some(b'"') => return Ok(s),
                Some(b'\\') => {
                    let escaped = self.parse_escape()?;
                    s.push(escaped);
                }
                Some(b) if b < 0x20 => {
                    return Err(self.error("unescaped control character in string"));
                }
                Some(b) => {
                    // Handle multi-byte UTF-8
                    if b < 0x80 {
                        s.push(b as char);
                    } else {
                        // Rewind and parse as UTF-8
                        self.pos -= 1;
                        let start = self.pos;
                        match std::str::from_utf8(&self.input[start..]) {
                            Ok(rest) => {
                                let ch = rest.chars().next().unwrap();
                                self.pos += ch.len_utf8();
                                s.push(ch);
                            }
                            Err(_) => return Err(self.error("invalid UTF-8 in string")),
                        }
                    }
                }
                None => return Err(self.error("unterminated string")),
            }
        }
    }

    fn parse_escape(&mut self) -> Result<char, JsonError> {
        match self.advance() {
            Some(b'"') => Ok('"'),
            Some(b'\\') => Ok('\\'),
            Some(b'/') => Ok('/'),
            Some(b'b') => Ok('\u{08}'),
            Some(b'f') => Ok('\u{0C}'),
            Some(b'n') => Ok('\n'),
            Some(b'r') => Ok('\r'),
            Some(b't') => Ok('\t'),
            Some(b'u') => self.parse_unicode_escape(),
            Some(b) => Err(self.error(&format!("invalid escape character '{}'", b as char))),
            None => Err(self.error("unterminated escape sequence")),
        }
    }

    fn parse_unicode_escape(&mut self) -> Result<char, JsonError> {
        let code_point = self.parse_hex4()?;
        // Handle surrogate pairs
        if (0xD800..=0xDBFF).contains(&code_point) {
            // High surrogate — expect \uDCxx low surrogate
            match (self.advance(), self.advance()) {
                (Some(b'\\'), Some(b'u')) => {}
                _ => return Err(self.error("expected low surrogate after high surrogate")),
            }
            let low = self.parse_hex4()?;
            if !(0xDC00..=0xDFFF).contains(&low) {
                return Err(self.error("invalid low surrogate"));
            }
            let combined =
                0x10000 + ((u32::from(code_point) - 0xD800) << 10) + (u32::from(low) - 0xDC00);
            char::from_u32(combined)
                .ok_or_else(|| self.error("invalid surrogate pair codepoint"))
        } else {
            char::from_u32(u32::from(code_point))
                .ok_or_else(|| self.error("invalid unicode codepoint"))
        }
    }

    fn parse_hex4(&mut self) -> Result<u16, JsonError> {
        let mut value: u16 = 0;
        for _ in 0..4 {
            let b = self
                .advance()
                .ok_or_else(|| self.error("unterminated unicode escape"))?;
            let digit = match b {
                b'0'..=b'9' => b - b'0',
                b'a'..=b'f' => b - b'a' + 10,
                b'A'..=b'F' => b - b'A' + 10,
                _ => return Err(self.error("invalid hex digit in unicode escape")),
            };
            value = value * 16 + u16::from(digit);
        }
        Ok(value)
    }

    fn parse_number(&mut self) -> Result<JsonValue, JsonError> {
        let start = self.pos;

        // Optional minus
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }

        // Integer part
        match self.peek() {
            Some(b'0') => {
                self.pos += 1;
            }
            Some(b) if b.is_ascii_digit() => {
                while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                    self.pos += 1;
                }
            }
            _ => return Err(self.error("expected digit in number")),
        }

        // Fractional part
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !self.peek().is_some_and(|c| c.is_ascii_digit()) {
                return Err(self.error("expected digit after decimal point"));
            }
            while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                self.pos += 1;
            }
        }

        // Exponent part
        if self.peek() == Some(b'e') || self.peek() == Some(b'E') {
            self.pos += 1;
            if self.peek() == Some(b'+') || self.peek() == Some(b'-') {
                self.pos += 1;
            }
            if !self.peek().is_some_and(|c| c.is_ascii_digit()) {
                return Err(self.error("expected digit in exponent"));
            }
            while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                self.pos += 1;
            }
        }

        let num_str = std::str::from_utf8(&self.input[start..self.pos])
            .map_err(|_| self.error("invalid UTF-8 in number"))?;
        let n: f64 = num_str
            .parse()
            .map_err(|_| self.error(&format!("invalid number: {num_str}")))?;
        Ok(JsonValue::Number(n))
    }

    fn parse_array(&mut self) -> Result<JsonValue, JsonError> {
        self.expect(b'[')?;
        self.skip_whitespace();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            let val = self.parse_value()?;
            items.push(val);
            self.skip_whitespace();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonValue::Array(items));
                }
                _ => return Err(self.error("expected ',' or ']' in array")),
            }
        }
    }

    fn parse_object(&mut self) -> Result<JsonValue, JsonError> {
        self.expect(b'{')?;
        self.skip_whitespace();
        let mut map = BTreeMap::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(map));
        }
        loop {
            self.skip_whitespace();
            if self.peek() != Some(b'"') {
                return Err(self.error("expected string key in object"));
            }
            let key = self.parse_string()?;
            self.skip_whitespace();
            self.expect(b':')?;
            let val = self.parse_value()?;
            map.insert(key, val);
            self.skip_whitespace();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonValue::Object(map));
                }
                _ => return Err(self.error("expected ',' or '}' in object")),
            }
        }
    }
}

// ===========================================================================
// Tests
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;

    // -- Parse tests --------------------------------------------------------

    #[test]
    fn parse_null() {
        assert_eq!(JsonValue::parse("null").unwrap(), JsonValue::Null);
    }

    #[test]
    fn parse_bool_true() {
        assert_eq!(JsonValue::parse("true").unwrap(), JsonValue::Bool(true));
    }

    #[test]
    fn parse_bool_false() {
        assert_eq!(JsonValue::parse("false").unwrap(), JsonValue::Bool(false));
    }

    #[test]
    fn parse_positive_integer() {
        assert_eq!(JsonValue::parse("42").unwrap(), JsonValue::Number(42.0));
    }

    #[test]
    fn parse_negative_integer() {
        assert_eq!(JsonValue::parse("-7").unwrap(), JsonValue::Number(-7.0));
    }

    #[test]
    fn parse_float() {
        assert_eq!(JsonValue::parse("3.125").unwrap(), JsonValue::Number(3.125));
    }

    #[test]
    fn parse_scientific_notation() {
        assert_eq!(JsonValue::parse("1e10").unwrap(), JsonValue::Number(1e10));
        assert_eq!(
            JsonValue::parse("-2.5E-3").unwrap(),
            JsonValue::Number(-2.5e-3)
        );
    }

    #[test]
    fn parse_zero() {
        assert_eq!(JsonValue::parse("0").unwrap(), JsonValue::Number(0.0));
    }

    #[test]
    fn parse_simple_string() {
        assert_eq!(
            JsonValue::parse(r#""hello""#).unwrap(),
            JsonValue::String("hello".to_string())
        );
    }

    #[test]
    fn parse_string_with_escapes() {
        let input = r#""line1\nline2\ttab\\slash\"quote\/forward""#;
        let val = JsonValue::parse(input).unwrap();
        assert_eq!(
            val,
            JsonValue::String("line1\nline2\ttab\\slash\"quote/forward".to_string())
        );
    }

    #[test]
    fn parse_string_with_unicode_escape() {
        let val = JsonValue::parse(r#""\u0041\u0042\u0043""#).unwrap();
        assert_eq!(val, JsonValue::String("ABC".to_string()));
    }

    #[test]
    fn parse_string_with_surrogate_pair() {
        // U+1F600 = D83D DE00 in surrogate pairs
        let val = JsonValue::parse(r#""\uD83D\uDE00""#).unwrap();
        assert_eq!(val, JsonValue::String("\u{1F600}".to_string()));
    }

    #[test]
    fn parse_string_with_backspace_and_formfeed() {
        let val = JsonValue::parse(r#""\b\f""#).unwrap();
        assert_eq!(val, JsonValue::String("\u{08}\u{0C}".to_string()));
    }

    #[test]
    fn parse_empty_array() {
        assert_eq!(JsonValue::parse("[]").unwrap(), JsonValue::Array(vec![]));
    }

    #[test]
    fn parse_array_of_numbers() {
        assert_eq!(
            JsonValue::parse("[1, 2, 3]").unwrap(),
            JsonValue::Array(vec![
                JsonValue::Number(1.0),
                JsonValue::Number(2.0),
                JsonValue::Number(3.0),
            ])
        );
    }

    #[test]
    fn parse_nested_array() {
        let val = JsonValue::parse("[[1, 2], [3, 4]]").unwrap();
        assert_eq!(
            val,
            JsonValue::Array(vec![
                JsonValue::Array(vec![JsonValue::Number(1.0), JsonValue::Number(2.0)]),
                JsonValue::Array(vec![JsonValue::Number(3.0), JsonValue::Number(4.0)]),
            ])
        );
    }

    #[test]
    fn parse_empty_object() {
        assert_eq!(
            JsonValue::parse("{}").unwrap(),
            JsonValue::Object(BTreeMap::new())
        );
    }

    #[test]
    fn parse_simple_object() {
        let val = JsonValue::parse(r#"{"a": 1, "b": "two", "c": true}"#).unwrap();
        let obj = val.as_object().unwrap();
        assert_eq!(obj.get("a"), Some(&JsonValue::Number(1.0)));
        assert_eq!(
            obj.get("b"),
            Some(&JsonValue::String("two".to_string()))
        );
        assert_eq!(obj.get("c"), Some(&JsonValue::Bool(true)));
    }

    #[test]
    fn parse_nested_object() {
        let input = r#"{"outer": {"inner": 42}}"#;
        let val = JsonValue::parse(input).unwrap();
        let outer = val.as_object().unwrap();
        let inner = outer.get("outer").unwrap().as_object().unwrap();
        assert_eq!(inner.get("inner"), Some(&JsonValue::Number(42.0)));
    }

    #[test]
    fn parse_mixed_nested() {
        let input = r#"{"arr": [1, null, {"k": "v"}], "flag": false}"#;
        let val = JsonValue::parse(input).unwrap();
        let obj = val.as_object().unwrap();
        let arr = obj.get("arr").unwrap().as_array().unwrap();
        assert_eq!(arr.len(), 3);
        assert_eq!(arr[1], JsonValue::Null);
        let nested = arr[2].as_object().unwrap();
        assert_eq!(nested.get("k"), Some(&JsonValue::String("v".to_string())));
    }

    #[test]
    fn parse_with_whitespace() {
        let input = "  {  \"a\"  :  1  }  ";
        let val = JsonValue::parse(input).unwrap();
        let obj = val.as_object().unwrap();
        assert_eq!(obj.get("a"), Some(&JsonValue::Number(1.0)));
    }

    // -- Error cases --------------------------------------------------------

    #[test]
    fn parse_error_trailing_chars() {
        assert!(JsonValue::parse("123abc").is_err());
    }

    #[test]
    fn parse_error_unterminated_string() {
        assert!(JsonValue::parse(r#""hello"#).is_err());
    }

    #[test]
    fn parse_error_unterminated_array() {
        assert!(JsonValue::parse("[1, 2").is_err());
    }

    #[test]
    fn parse_error_empty_input() {
        assert!(JsonValue::parse("").is_err());
    }

    #[test]
    fn parse_error_invalid_literal() {
        assert!(JsonValue::parse("treu").is_err());
    }

    // -- Serialization tests ------------------------------------------------

    #[test]
    fn compact_null() {
        assert_eq!(JsonValue::Null.to_string_compact(), "null");
    }

    #[test]
    fn compact_bool() {
        assert_eq!(JsonValue::Bool(true).to_string_compact(), "true");
        assert_eq!(JsonValue::Bool(false).to_string_compact(), "false");
    }

    #[test]
    fn compact_integer_number() {
        assert_eq!(JsonValue::Number(42.0).to_string_compact(), "42");
    }

    #[test]
    fn compact_float_number() {
        assert_eq!(JsonValue::Number(3.125).to_string_compact(), "3.125");
    }

    #[test]
    fn compact_string_with_escapes() {
        let val = JsonValue::String("a\"b\\c\nd".to_string());
        assert_eq!(val.to_string_compact(), r#""a\"b\\c\nd""#);
    }

    #[test]
    fn compact_array() {
        let val = JsonValue::Array(vec![
            JsonValue::Number(1.0),
            JsonValue::String("two".to_string()),
        ]);
        assert_eq!(val.to_string_compact(), r#"[1,"two"]"#);
    }

    #[test]
    fn compact_object_sorted_keys() {
        let mut map = BTreeMap::new();
        map.insert("b".to_string(), JsonValue::Number(2.0));
        map.insert("a".to_string(), JsonValue::Number(1.0));
        let val = JsonValue::Object(map);
        // BTreeMap keys are sorted
        assert_eq!(val.to_string_compact(), r#"{"a":1,"b":2}"#);
    }

    #[test]
    fn pretty_object() {
        let mut map = BTreeMap::new();
        map.insert("x".to_string(), JsonValue::Number(1.0));
        map.insert(
            "y".to_string(),
            JsonValue::Array(vec![JsonValue::Number(2.0), JsonValue::Number(3.0)]),
        );
        let val = JsonValue::Object(map);
        let pretty = val.to_string_pretty();
        assert!(pretty.contains("  \"x\": 1"));
        assert!(pretty.contains("  \"y\": [\n"));
        assert!(pretty.contains("    2,\n"));
    }

    #[test]
    fn pretty_empty_collections() {
        assert_eq!(JsonValue::Array(vec![]).to_string_pretty(), "[]\n");
        assert_eq!(
            JsonValue::Object(BTreeMap::new()).to_string_pretty(),
            "{}\n"
        );
    }

    // -- Round-trip parse -> serialize -> parse ------------------------------

    #[test]
    fn round_trip_compact() {
        let input = r#"{"arr":[1,null,true,"hi"],"nested":{"k":"v"}}"#;
        let val = JsonValue::parse(input).unwrap();
        let output = val.to_string_compact();
        let val2 = JsonValue::parse(&output).unwrap();
        assert_eq!(val, val2);
    }

    #[test]
    fn round_trip_pretty() {
        let input = r#"{"a": 1, "b": [2, 3], "c": {"d": null}}"#;
        let val = JsonValue::parse(input).unwrap();
        let pretty = val.to_string_pretty();
        let val2 = JsonValue::parse(&pretty).unwrap();
        assert_eq!(val, val2);
    }

    // -- Accessor tests -----------------------------------------------------

    #[test]
    fn accessors() {
        let val = JsonValue::String("hi".to_string());
        assert_eq!(val.as_str(), Some("hi"));
        assert_eq!(val.as_f64(), None);
        assert!(!val.is_null());

        let val = JsonValue::Number(42.0);
        assert_eq!(val.as_f64(), Some(42.0));
        assert_eq!(val.as_str(), None);

        let val = JsonValue::Null;
        assert!(val.is_null());

        let val = JsonValue::Array(vec![]);
        assert!(val.as_array().unwrap().is_empty());
        assert_eq!(val.as_object(), None);

        let val = JsonValue::Object(BTreeMap::new());
        assert!(val.as_object().unwrap().is_empty());
        assert_eq!(val.as_array(), None);
    }

    // -- Display impl -------------------------------------------------------

    #[test]
    fn display_uses_compact() {
        let val = JsonValue::Number(5.0);
        assert_eq!(format!("{val}"), "5");
    }

    // -- Control character escaping -----------------------------------------

    #[test]
    fn escape_control_characters() {
        let val = JsonValue::String("\u{01}\u{02}\u{1F}".to_string());
        let compact = val.to_string_compact();
        assert_eq!(compact, r#""\u0001\u0002\u001f""#);
        // Round-trip
        let parsed = JsonValue::parse(&compact).unwrap();
        assert_eq!(parsed, val);
    }

    // -- JsonError display --------------------------------------------------

    #[test]
    fn json_error_display() {
        let err = JsonError {
            message: "bad thing".to_string(),
            offset: 5,
        };
        let s = format!("{err}");
        assert!(s.contains("byte 5"));
        assert!(s.contains("bad thing"));
    }

    // -- Determinism test ---------------------------------------------------

    #[test]
    fn deterministic_key_ordering() {
        // Insert keys in reverse order — BTreeMap should sort them
        let mut map = BTreeMap::new();
        map.insert("z".to_string(), JsonValue::Number(1.0));
        map.insert("a".to_string(), JsonValue::Number(2.0));
        map.insert("m".to_string(), JsonValue::Number(3.0));
        let val = JsonValue::Object(map);
        let s1 = val.to_string_compact();
        let s2 = val.to_string_compact();
        assert_eq!(s1, s2);
        // Verify alphabetical order
        assert_eq!(s1, r#"{"a":2,"m":3,"z":1}"#);
    }
}
