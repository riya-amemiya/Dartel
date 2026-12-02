const DEEPEST: usize = 64;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Value>),
    Object(Vec<(String, Value)>),
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

pub fn parse(text: &str) -> Option<Value> {
    let mut reader = Reader {
        bytes: text.as_bytes(),
        at: 0,
    };
    let value = reader.value(0)?;
    reader.blank();
    (reader.at == reader.bytes.len()).then_some(value)
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn next(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.at += 1;
        Some(byte)
    }

    fn blank(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn eat(&mut self, byte: u8) -> bool {
        self.blank();
        let found = self.peek() == Some(byte);
        if found {
            self.at += 1;
        }
        found
    }

    fn word(&mut self, word: &[u8], value: Value) -> Option<Value> {
        let found = self.bytes[self.at..].starts_with(word);
        self.at += word.len();
        found.then_some(value)
    }

    fn value(&mut self, depth: usize) -> Option<Value> {
        if depth > DEEPEST {
            return None;
        }
        self.blank();
        match self.peek()? {
            b'{' => self.object(depth),
            b'[' => self.array(depth),
            b'"' => self.string().map(Value::String),
            b'n' => self.word(b"null", Value::Null),
            b't' => self.word(b"true", Value::Bool(true)),
            b'f' => self.word(b"false", Value::Bool(false)),
            _ => self.number(),
        }
    }

    fn array(&mut self, depth: usize) -> Option<Value> {
        self.at += 1;
        let mut items = Vec::new();
        if self.eat(b']') {
            return Some(Value::Array(items));
        }
        loop {
            items.push(self.value(depth + 1)?);
            if self.eat(b']') {
                return Some(Value::Array(items));
            }
            self.eat(b',').then_some(())?;
        }
    }

    fn object(&mut self, depth: usize) -> Option<Value> {
        self.at += 1;
        let mut entries = Vec::new();
        if self.eat(b'}') {
            return Some(Value::Object(entries));
        }
        loop {
            self.blank();
            (self.peek() == Some(b'"')).then_some(())?;
            let key = self.string()?;
            self.eat(b':').then_some(())?;
            entries.push((key, self.value(depth + 1)?));
            if self.eat(b'}') {
                return Some(Value::Object(entries));
            }
            self.eat(b',').then_some(())?;
        }
    }

    fn hex(&mut self) -> Option<u32> {
        let digits = self.bytes.get(self.at..self.at + 4)?;
        self.at += 4;
        u32::from_str_radix(str::from_utf8(digits).ok()?, 16)
            .ok()
            .filter(|_| digits.iter().all(u8::is_ascii_hexdigit))
    }

    fn escape(&mut self) -> Option<char> {
        Some(match self.next()? {
            b'"' => '"',
            b'\\' => '\\',
            b'/' => '/',
            b'b' => '\u{8}',
            b'f' => '\u{c}',
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            b'u' => {
                let first = self.hex()?;
                if (0xd800..0xdc00).contains(&first) {
                    (self.next()? == b'\\' && self.next()? == b'u').then_some(())?;
                    let second = self.hex().filter(|low| (0xdc00..0xe000).contains(low))?;
                    char::from_u32(0x10000 + ((first - 0xd800) << 10) + (second - 0xdc00))?
                } else {
                    char::from_u32(first)?
                }
            }
            _ => return None,
        })
    }

    fn string(&mut self) -> Option<String> {
        self.at += 1;
        let mut text = String::new();
        loop {
            let start = self.at;
            while matches!(self.peek(), Some(byte) if byte >= 0x20 && byte != b'"' && byte != b'\\')
            {
                self.at += 1;
            }
            text.push_str(str::from_utf8(&self.bytes[start..self.at]).ok()?);
            match self.next()? {
                b'"' => return Some(text),
                b'\\' => text.push(self.escape()?),
                _ => return None,
            }
        }
    }

    fn number(&mut self) -> Option<Value> {
        let start = self.at;
        if self.peek() == Some(b'-') {
            self.at += 1;
        }
        match self.next()? {
            b'0' => {}
            b'1'..=b'9' => self.digits(),
            _ => return None,
        }
        if self.peek() == Some(b'.') {
            self.at += 1;
            self.some_digits()?;
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.at += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.at += 1;
            }
            self.some_digits()?;
        }
        str::from_utf8(&self.bytes[start..self.at])
            .ok()?
            .parse()
            .ok()
            .map(Value::Number)
    }

    fn digits(&mut self) {
        while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
            self.at += 1;
        }
    }

    fn some_digits(&mut self) -> Option<()> {
        let start = self.at;
        self.digits();
        (self.at > start).then_some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> Value {
        Value::String(value.into())
    }

    #[test]
    fn null_is_read() {
        assert_eq!(parse("null"), Some(Value::Null));
    }

    #[test]
    fn true_is_read() {
        assert_eq!(parse("true"), Some(Value::Bool(true)));
    }

    #[test]
    fn false_is_read() {
        assert_eq!(parse("false"), Some(Value::Bool(false)));
    }

    #[test]
    fn misspelled_word_is_refused() {
        assert_eq!(parse("nul"), None);
    }

    #[test]
    fn integer_is_read() {
        assert_eq!(parse("42"), Some(Value::Number(42.0)));
    }

    #[test]
    fn zero_is_read() {
        assert_eq!(parse("0"), Some(Value::Number(0.0)));
    }

    #[test]
    fn negative_number_is_read() {
        assert_eq!(parse("-1.5"), Some(Value::Number(-1.5)));
    }

    #[test]
    fn fraction_is_read() {
        assert_eq!(parse("0.248848"), Some(Value::Number(0.248_848)));
    }

    #[test]
    fn exponent_is_read() {
        assert_eq!(parse("1e3"), Some(Value::Number(1000.0)));
    }

    #[test]
    fn exponent_with_a_sign_is_read() {
        assert_eq!(parse("25E-1"), Some(Value::Number(2.5)));
    }

    #[test]
    fn leading_zero_before_digits_is_refused() {
        assert_eq!(parse("01"), None);
    }

    #[test]
    fn point_without_digits_is_refused() {
        assert_eq!(parse("1."), None);
    }

    #[test]
    fn exponent_without_digits_is_refused() {
        assert_eq!(parse("1e"), None);
    }

    #[test]
    fn minus_without_digits_is_refused() {
        assert_eq!(parse("-"), None);
    }

    #[test]
    fn plus_sign_is_refused() {
        assert_eq!(parse("+1"), None);
    }

    #[test]
    fn string_is_read() {
        assert_eq!(parse("\"Hello\""), Some(text("Hello")));
    }

    #[test]
    fn non_ascii_string_is_read() {
        assert_eq!(parse("\"\u{3042}\""), Some(text("\u{3042}")));
    }

    #[test]
    fn short_escapes_are_read() {
        assert_eq!(
            parse(r#""\"\\\/\b\f\n\r\t""#),
            Some(text("\"\\/\u{8}\u{c}\n\r\t"))
        );
    }

    #[test]
    fn unicode_escape_is_read() {
        assert_eq!(parse(r#""\u001b[0m""#), Some(text("\u{1b}[0m")));
    }

    #[test]
    fn surrogate_pair_is_read() {
        assert_eq!(parse(r#""😀""#), Some(text("\u{1f600}")));
    }

    #[test]
    fn high_surrogate_without_a_low_one_is_refused() {
        assert_eq!(parse(r#""\ud83dx""#), None);
    }

    #[test]
    fn high_surrogate_followed_by_another_high_one_is_refused() {
        assert_eq!(parse(r#""\ud83d\ud83d""#), None);
    }

    #[test]
    fn lone_low_surrogate_is_refused() {
        assert_eq!(parse(r#""\ude00""#), None);
    }

    #[test]
    fn short_unicode_escape_is_refused() {
        assert_eq!(parse(r#""\u12""#), None);
    }

    #[test]
    fn unicode_escape_with_a_sign_is_refused() {
        assert_eq!(parse(r#""\u+12f""#), None);
    }

    #[test]
    fn unknown_escape_is_refused() {
        assert_eq!(parse(r#""\x41""#), None);
    }

    #[test]
    fn raw_control_character_in_a_string_is_refused() {
        assert_eq!(parse("\"a\nb\""), None);
    }

    #[test]
    fn unterminated_string_is_refused() {
        assert_eq!(parse("\"abc"), None);
    }

    #[test]
    fn empty_array_is_read() {
        assert_eq!(parse("[ ]"), Some(Value::Array(Vec::new())));
    }

    #[test]
    fn array_is_read() {
        assert_eq!(
            parse("[1.5, \"o\", \"hi\"]"),
            Some(Value::Array(vec![
                Value::Number(1.5),
                text("o"),
                text("hi")
            ]))
        );
    }

    #[test]
    fn array_without_a_comma_is_refused() {
        assert_eq!(parse("[1 2]"), None);
    }

    #[test]
    fn array_with_a_trailing_comma_is_refused() {
        assert_eq!(parse("[1,]"), None);
    }

    #[test]
    fn empty_object_is_read() {
        assert_eq!(parse("{}"), Some(Value::Object(Vec::new())));
    }

    #[test]
    fn object_is_read() {
        assert_eq!(
            parse("{\"a\": 1, \"b\": \"c\"}"),
            Some(Value::Object(vec![
                ("a".into(), Value::Number(1.0)),
                ("b".into(), text("c"))
            ]))
        );
    }

    #[test]
    fn object_key_that_is_not_a_string_is_refused() {
        assert_eq!(parse("{a: 1}"), None);
    }

    #[test]
    fn object_without_a_colon_is_refused() {
        assert_eq!(parse("{\"a\" 1}"), None);
    }

    #[test]
    fn object_without_a_comma_is_refused() {
        assert_eq!(parse("{\"a\": 1 \"b\": 2}"), None);
    }

    #[test]
    fn surrounding_blanks_are_skipped() {
        assert_eq!(parse(" \t42\r\n"), Some(Value::Number(42.0)));
    }

    #[test]
    fn text_after_the_value_is_refused() {
        assert_eq!(parse("1 2"), None);
    }

    #[test]
    fn empty_text_is_refused() {
        assert_eq!(parse(""), None);
    }

    #[test]
    fn nesting_up_to_the_limit_is_read() {
        let text = format!("{}{}", "[".repeat(DEEPEST + 1), "]".repeat(DEEPEST + 1));
        assert!(parse(&text).is_some());
    }

    #[test]
    fn nesting_past_the_limit_is_refused() {
        let text = format!("{}{}", "[".repeat(DEEPEST + 2), "]".repeat(DEEPEST + 2));
        assert_eq!(parse(&text), None);
    }
}
