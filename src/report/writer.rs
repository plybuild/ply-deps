use std::cmp::Ordering;
use std::fmt;

use crate::reach::Ratio;

/// The calls to a `Writer` do not nest into one JSON value. The command line
/// reports it as internal_error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotCanonical(String);

impl fmt::Display for NotCanonical {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "not a canonical document: {}", self.0)
    }
}

impl std::error::Error for NotCanonical {}

/// A display rule of a fraction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Display {
    /// ⌊10·x⌋ with one decimal.
    Score,
    /// ⌊1000·x + 1/2⌋ with one decimal.
    Percent,
    /// ⌊100·x + 1/2⌋ with two decimals.
    Points,
}

/// Builds one canonical document in memory: UTF-8 without a byte order mark,
/// on one line, with no white space outside strings and one line feed at the
/// end. Fields come in the order they are written. A field without a value
/// is null, and an empty list is `[]`. The only numbers are non-negative
/// integers; a fraction is an object of two strings.
///
/// `Writer::default()` is ready. A wrong call is remembered and returned by
/// `finish`; the calls after it do nothing.
#[derive(Debug, Default)]
pub struct Writer {
    buf: Vec<u8>,
    levels: Vec<Level>,
    done: bool,
    error: Option<NotCanonical>,
}

/// One open object or list.
#[derive(Debug)]
struct Level {
    object: bool,
    /// The number of fields or elements written so far.
    count: usize,
    /// An object has a field name whose value is due.
    named: bool,
}

impl Writer {
    /// Opens an object. Each value in it follows a call to `field`.
    pub fn begin_object(&mut self) {
        self.open(true, b'{');
    }

    /// Closes the object.
    pub fn end_object(&mut self) {
        self.close(true, b'}');
    }

    /// Opens a list.
    pub fn begin_list(&mut self) {
        self.open(false, b'[');
    }

    /// Closes the list.
    pub fn end_list(&mut self) {
        self.close(false, b']');
    }

    /// Writes the name of the next value of the open object.
    pub fn field(&mut self, name: &str) {
        if self.error.is_some() {
            return;
        }
        match self.levels.last_mut() {
            Some(top) if top.object && !top.named => {
                if top.count > 0 {
                    self.buf.push(b',');
                }
                top.count += 1;
                top.named = true;
                self.text(name);
                self.buf.push(b':');
            }
            _ => self.fail(format!("field {name:?} is not at the start of a field of an object")),
        }
    }

    /// Writes a string as in RFC 8785 section 3.2.2.2.
    pub fn string(&mut self, s: &str) {
        if self.value(false) {
            self.text(s);
        }
    }

    /// Writes a non-negative integer as decimal digits.
    pub fn int(&mut self, n: u64) {
        if self.value(false) {
            self.buf.extend_from_slice(n.to_string().as_bytes());
        }
    }

    /// Writes true or false.
    pub fn bool(&mut self, b: bool) {
        if self.value(false) {
            self.buf.extend_from_slice(if b { b"true" } else { b"false" });
        }
    }

    /// Writes null: a field without a value.
    pub fn null(&mut self) {
        if self.value(false) {
            self.buf.extend_from_slice(b"null");
        }
    }

    /// Writes a fraction: exact, and display by the given rule.
    pub fn ratio(&mut self, r: Ratio, display: Display) {
        let text = match display {
            Display::Score => r.score(),
            Display::Percent => r.percent(),
            Display::Points => r.points(),
        };
        self.begin_object();
        self.field("exact");
        self.string(&r.exact());
        self.field("display");
        self.string(&text);
        self.end_object();
    }

    /// The document, ending in its line feed.
    pub fn finish(self) -> Result<Vec<u8>, NotCanonical> {
        match self.error {
            Some(error) => Err(error),
            None if !self.done => Err(NotCanonical("the document is not complete".to_string())),
            None => Ok(self.buf),
        }
    }

    fn fail(&mut self, what: String) {
        self.error = Some(NotCanonical(what));
    }

    /// Prepares for one value where one may stand: on the top level once, and
    /// only an object or a list, after a field name in an object, or as the
    /// next element of a list.
    fn value(&mut self, container: bool) -> bool {
        if self.error.is_some() {
            return false;
        }
        match self.levels.last_mut() {
            None if self.done || !container => {
                self.fail("the top level is one object or one list".to_string());
                return false;
            }
            None => {}
            Some(top) if top.object && !top.named => {
                self.fail("a value in an object has no field name".to_string());
                return false;
            }
            Some(top) if top.object => top.named = false,
            Some(top) => {
                if top.count > 0 {
                    self.buf.push(b',');
                }
                top.count += 1;
            }
        }
        true
    }

    fn open(&mut self, object: bool, bracket: u8) {
        if self.value(true) {
            self.buf.push(bracket);
            self.levels.push(Level { object, count: 0, named: false });
        }
    }

    fn close(&mut self, object: bool, bracket: u8) {
        if self.error.is_some() {
            return;
        }
        match self.levels.last() {
            Some(top) if top.object == object && !top.named => {
                self.buf.push(bracket);
                self.levels.pop();
                if self.levels.is_empty() {
                    self.done = true;
                    self.buf.push(b'\n');
                }
            }
            _ => self.fail(format!("{:?} does not close the open value", char::from(bracket))),
        }
    }

    /// Writes a string or a field name. Everything from U+0020 up is written
    /// as it is, except the quotation mark and the backslash.
    fn text(&mut self, s: &str) {
        const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";
        self.buf.push(b'"');
        for &c in s.as_bytes() {
            match c {
                b'"' | b'\\' => self.buf.extend_from_slice(&[b'\\', c]),
                0x08 => self.buf.extend_from_slice(b"\\b"),
                0x09 => self.buf.extend_from_slice(b"\\t"),
                0x0A => self.buf.extend_from_slice(b"\\n"),
                0x0C => self.buf.extend_from_slice(b"\\f"),
                0x0D => self.buf.extend_from_slice(b"\\r"),
                0x00..0x20 => {
                    let hex = [HEX_DIGITS[usize::from(c >> 4)], HEX_DIGITS[usize::from(c & 0xf)]];
                    self.buf.extend_from_slice(b"\\u00");
                    self.buf.extend_from_slice(&hex);
                }
                _ => self.buf.push(c),
            }
        }
        self.buf.push(b'"');
    }
}

/// Orders two strings as the documents do: byte by byte in UTF-8, as unsigned
/// bytes.
pub fn compare(a: &str, b: &str) -> Ordering {
    a.as_bytes().cmp(b.as_bytes())
}

/// `compare` where null sorts as the empty string.
pub fn compare_nullable(a: Option<&str>, b: Option<&str>) -> Ordering {
    compare(a.unwrap_or(""), b.unwrap_or(""))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bytes of one top-level value.
    fn document(write: impl Fn(&mut Writer)) -> String {
        let mut w = Writer::default();
        write(&mut w);
        String::from_utf8(w.finish().unwrap()).unwrap()
    }

    /// Writes {"v":<value>} and returns the bytes of the value.
    fn value(write: impl Fn(&mut Writer)) -> String {
        let out = document(|w| {
            w.begin_object();
            w.field("v");
            write(w);
            w.end_object();
        });
        out.strip_prefix(r#"{"v":"#).unwrap().strip_suffix("}\n").unwrap().to_string()
    }

    // One object on one line, then exactly one line feed, and no other white
    // space outside strings. No byte order mark.
    #[test]
    fn document_is_one_line_with_one_line_feed() {
        let got = document(|w| {
            w.begin_object();
            w.field("list");
            w.begin_list();
            w.int(1);
            w.begin_object();
            w.field("inner");
            w.null();
            w.end_object();
            w.bool(true);
            w.bool(false);
            w.end_list();
            w.field("text");
            w.string("a b\tc");
            w.end_object();
        });
        assert_eq!(got, "{\"list\":[1,{\"inner\":null},true,false],\"text\":\"a b\\tc\"}\n");
    }

    // The fields come in the order they are written, not sorted.
    #[test]
    fn fields_keep_the_order_they_are_written_in() {
        let got = document(|w| {
            w.begin_object();
            for name in ["schema", "model", "b", "a", "R", "c"] {
                w.field(name);
                w.int(0);
            }
            w.end_object();
        });
        assert_eq!(got, "{\"schema\":0,\"model\":0,\"b\":0,\"a\":0,\"R\":0,\"c\":0}\n");
    }

    // A field without a value is null, and an empty list is [].
    #[test]
    fn missing_value_is_null_and_empty_list_is_brackets() {
        let got = document(|w| {
            w.begin_object();
            w.field("value");
            w.null();
            w.field("items");
            w.begin_list();
            w.end_list();
            w.field("object");
            w.begin_object();
            w.end_object();
            w.end_object();
        });
        assert_eq!(got, "{\"value\":null,\"items\":[],\"object\":{}}\n");
    }

    // Strings as in RFC 8785 section 3.2.2.2.
    #[test]
    fn strings_are_escaped_as_rfc_8785() {
        for c in 0..0x20u8 {
            let want = match c {
                0x08 => r"\b".to_string(),
                0x09 => r"\t".to_string(),
                0x0A => r"\n".to_string(),
                0x0C => r"\f".to_string(),
                0x0D => r"\r".to_string(),
                _ => format!(r"\u00{c:02x}"),
            };
            let got = value(|w| w.string(&format!("a{}b", char::from(c))));
            assert_eq!(got, format!("\"a{want}b\""), "U+{c:04X}");
        }
        for (text, want) in [
            ("", r#""""#),
            (r#"say "hi""#, r#""say \"hi\"""#),
            (r"a\b", r#""a\\b""#),
            ("\x1f", r#""\u001f""#),
            ("\x1b[0m", r#""\u001b[0m""#),
            ("<a href='x'>&</a>", r#""<a href='x'>&</a>""#),
            ("a/b", r#""a/b""#),
            ("\x7f", "\"\x7f\""),
            ("\u{2028}\u{2029}", "\"\u{2028}\u{2029}\""),
            ("blåbærsyltetøy", r#""blåbærsyltetøy""#),
            ("日本語 \u{1F600}", "\"日本語 \u{1F600}\""),
            ("\u{a0}\u{feff}\u{fffd}", "\"\u{a0}\u{feff}\u{fffd}\""),
        ] {
            assert_eq!(value(|w| w.string(text)), want, "{text:?}");
        }
        let got = document(|w| {
            w.begin_object();
            w.field("a\"b\\c\nd<é");
            w.null();
            w.end_object();
        });
        assert_eq!(got, "{\"a\\\"b\\\\c\\nd<é\":null}\n");
    }

    // Non-negative integers as decimal digits. A negative number is not a u64.
    #[test]
    fn integers_are_decimal_digits() {
        for (n, want) in [
            (0, "0"),
            (7, "7"),
            (10000, "10000"),
            (2147483647, "2147483647"),
            (9223372036854775807, "9223372036854775807"),
            (u64::MAX, "18446744073709551615"),
        ] {
            assert_eq!(value(|w| w.int(n)), want);
        }
    }

    // A fraction is exact and display, by the field's rule.
    #[test]
    fn ratio_is_exact_and_display() {
        for (ratio, display, want) in [
            (Ratio::new(697, 121), Display::Score, r#"{"exact":"697/121","display":"5.7"}"#),
            (Ratio::new(10, 1), Display::Score, r#"{"exact":"10/1","display":"10.0"}"#),
            (Ratio::new(67, 121), Display::Percent, r#"{"exact":"67/121","display":"55.4"}"#),
            (Ratio::new(512, 121), Display::Points, r#"{"exact":"512/121","display":"4.23"}"#),
            (Ratio::new(0, 1), Display::Percent, r#"{"exact":"0/1","display":"0.0"}"#),
            (Ratio::default(), Display::Points, r#"{"exact":"0/1","display":"0.00"}"#),
            (Ratio::new(20, 6), Display::Points, r#"{"exact":"10/3","display":"3.33"}"#),
            (
                Ratio::new(368901069643, 48914974443),
                Display::Score,
                r#"{"exact":"368901069643/48914974443","display":"7.5"}"#,
            ),
        ] {
            assert_eq!(value(|w| w.ratio(ratio, display)), want);
        }
    }

    // Strings compare byte by byte in UTF-8, as unsigned bytes, and null sorts
    // as the empty string.
    #[test]
    fn strings_compare_by_unsigned_bytes() {
        for (a, b) in [
            ("a", "b"),
            ("", "a"),
            ("a", "ab"),
            ("B", "a"),                  // upper case before lower case
            ("a.B", "a/b"),              // "." before "/"
            ("z", "é"),                  // 0x7A before 0xC3: bytes are unsigned
            ("\x7f", "\u{80}"),          // 0x7F before 0xC2 0x80
            ("\u{ff5e}", "\u{10000}"),   // by UTF-8 bytes; UTF-16 code units give the opposite
            ("1:.:core", "3:dao:org.x"), // node IDs
            ("10:a", "2:b"),             // as text, not as numbers
        ] {
            assert_eq!(compare(a, b), Ordering::Less, "{a:?} and {b:?}");
            assert_eq!(compare(b, a), Ordering::Greater, "{b:?} and {a:?}");
            assert_eq!(compare(a, a), Ordering::Equal, "{a:?}");
        }
        for (a, b, want) in [
            (None, None, Ordering::Equal),
            (None, Some(""), Ordering::Equal),
            (Some(""), None, Ordering::Equal),
            (None, Some("a"), Ordering::Less),
            (Some("a"), None, Ordering::Greater),
            (Some(""), Some("a"), Ordering::Less),
            (Some("a"), Some("a"), Ordering::Equal),
        ] {
            assert_eq!(compare_nullable(a, b), want, "{a:?} and {b:?}");
        }
    }

    // The bytes follow from the values alone.
    #[test]
    fn same_values_give_same_bytes() {
        let write = |w: &mut Writer| {
            w.begin_object();
            w.field("paths");
            w.begin_list();
            for p in ["src/main/java/a/A.java", "æ/ø.java"] {
                w.string(p);
            }
            w.end_list();
            w.field("R");
            w.ratio(Ratio::new(67, 121), Display::Percent);
            w.end_object();
        };
        let first = document(write);
        assert_eq!(
            first,
            "{\"paths\":[\"src/main/java/a/A.java\",\"æ/ø.java\"],\"R\":{\"exact\":\"67/121\",\"display\":\"55.4\"}}\n"
        );
        for _ in 0..3 {
            assert_eq!(document(write), first);
        }
    }

    // The index of the golden cases is a list on the top level.
    #[test]
    fn top_level_list_is_written() {
        let got = document(|w| {
            w.begin_list();
            w.begin_object();
            w.field("case");
            w.string("01-reach-hand");
            w.end_object();
            w.end_list();
        });
        assert_eq!(got, "[{\"case\":\"01-reach-hand\"}]\n");
    }

    // A sequence of calls that is not one JSON value gives an error, never bytes.
    #[test]
    fn incomplete_or_misplaced_values_are_rejected() {
        type Calls = fn(&mut Writer);
        let cases: [(&str, Calls); 17] = [
            ("nothing", |_| {}),
            ("an open object", |w| w.begin_object()),
            ("an open list", |w| {
                w.begin_object();
                w.field("a");
                w.begin_list();
                w.end_object();
            }),
            ("a value without a field name", |w| {
                w.begin_object();
                w.int(1);
                w.end_object();
            }),
            ("an object without a field name", |w| {
                w.begin_object();
                w.begin_object();
                w.end_object();
                w.end_object();
            }),
            ("a field name without a value", |w| {
                w.begin_object();
                w.field("a");
                w.end_object();
            }),
            ("two field names", |w| {
                w.begin_object();
                w.field("a");
                w.field("b");
                w.null();
                w.end_object();
            }),
            ("a field name in a list", |w| {
                w.begin_list();
                w.field("a");
                w.null();
                w.end_list();
            }),
            ("a field name on the top level", |w| {
                w.field("a");
                w.begin_object();
                w.end_object();
            }),
            ("a list closed as an object", |w| {
                w.begin_list();
                w.end_object();
            }),
            ("an object closed as a list", |w| {
                w.begin_object();
                w.end_list();
            }),
            ("a close without an open", |w| w.end_object()),
            ("a second value on the top level", |w| {
                w.begin_object();
                w.end_object();
                w.begin_object();
                w.end_object();
            }),
            ("a value after the document", |w| {
                w.begin_list();
                w.end_list();
                w.null();
            }),
            ("a string on the top level", |w| w.string("a")),
            ("a number on the top level", |w| w.int(1)),
            ("null on the top level", |w| w.null()),
        ];
        for (name, write) in cases {
            let mut w = Writer::default();
            write(&mut w);
            assert!(w.finish().is_err(), "{name}");
        }
    }

    // The first error stands; later calls neither hide nor replace it.
    #[test]
    fn first_error_is_kept() {
        let mut w = Writer::default();
        w.begin_object();
        w.field("a");
        w.field("b");
        w.end_list();
        w.int(5);
        w.end_object();
        let error = w.finish().unwrap_err().to_string();
        assert!(error.contains("field \"b\""), "error = {error}, want the second field name");
    }
}
