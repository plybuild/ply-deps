//! Conservative byte scanners for generated markers and plain package headers.
fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}
fn identifier(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$' || b >= 128
}
pub(super) fn generated(text: &[u8]) -> bool {
    let (mut depth, mut parens) = (0i32, 0i32);
    let (mut declared, mut annotation) = (false, false);
    let mut i = 0;
    while i < text.len() {
        if text[i..].starts_with(b"//") || text[i..].starts_with(b"/*") {
            let start = i;
            let block = text[i + 1] == b'*';
            i += 2;
            if block {
                let mut nesting = 1;
                while i < text.len() && nesting > 0 {
                    if text[i..].starts_with(b"/*") {
                        nesting += 1;
                        i += 2;
                    } else if text[i..].starts_with(b"*/") {
                        nesting -= 1;
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
            } else {
                while i < text.len() && text[i] != b'\n' {
                    i += 1;
                }
            }
            let comment = &text[start..i];
            if !declared
                && let Some(a) = find(comment, b"Code generated ")
                && find(&comment[a..], b"DO NOT EDIT").is_some()
            {
                return true;
            }
            continue;
        }
        if matches!(text[i], b'"' | b'\'' | b'`') {
            i = skip_literal(text, i);
            continue;
        }
        if text[i] == b'@' && depth == 0 && parens == 0 {
            i += 1;
            let start = i;
            while i < text.len() && (identifier(text[i]) || text[i] == b'.') {
                i += 1;
            }
            if matches!(
                &text[start..i],
                b"Generated"
                    | b"javax.annotation.processing.Generated"
                    | b"javax.annotation.Generated"
            ) {
                annotation = true;
            }
            continue;
        }
        if identifier(text[i]) {
            let start = i;
            while i < text.len() && identifier(text[i]) {
                i += 1;
            }
            if depth == 0 && parens == 0 {
                match &text[start..i] {
                    b"class" | b"interface" | b"enum" | b"record" | b"object" | b"fun" | b"val"
                    | b"var" | b"typealias" => {
                        if annotation {
                            return true;
                        }
                        declared = true;
                    }
                    b"package" | b"import" => annotation = false,
                    _ => {}
                }
            }
            continue;
        }
        match text[i] {
            b'{' => depth += 1,
            b'}' => depth = (depth - 1).max(0),
            b'(' => parens += 1,
            b')' => parens -= 1,
            _ => {}
        }
        i += 1;
    }
    false
}
fn skip_literal(text: &[u8], mut i: usize) -> usize {
    let q = text[i];
    if q == b'"' && text[i..].starts_with(b"\"\"\"") {
        i += 3;
        while i < text.len() && !text[i..].starts_with(b"\"\"\"") {
            i += 1;
        }
        return text.len().min(i + 3);
    }
    i += 1;
    while i < text.len() {
        if text[i] == b'\\' && q != b'`' {
            i = text.len().min(i + 2);
            continue;
        }
        if text[i] == q {
            return i + 1;
        }
        i += 1;
    }
    i
}

pub(super) fn package_header(content: &[u8]) -> Option<String> {
    let mut s = Header { b: content, i: if content.starts_with(b"\xef\xbb\xbf") { 3 } else { 0 } };
    if !s.trivia() || !s.b[s.i..].starts_with(b"package ") {
        return None;
    }
    s.i += b"package ".len();
    let name = s.name()?;
    (s.peek() == b';').then_some(name)
}
struct Header<'a> {
    b: &'a [u8],
    i: usize,
}
impl Header<'_> {
    fn peek(&self) -> u8 {
        self.b.get(self.i).copied().unwrap_or(0)
    }
    fn newline(&mut self) -> bool {
        if self.peek() == b'\n' {
            self.i += 1;
        } else if self.b[self.i..].starts_with(b"\r\n") {
            self.i += 2;
        } else {
            return false;
        }
        true
    }
    fn trivia(&mut self) -> bool {
        while self.i < self.b.len() {
            if matches!(self.peek(), b' ' | b'\t') {
                self.i += 1;
            } else if self.newline() {
            } else if self.b[self.i..].starts_with(b"//") {
                if !self.line_comment() {
                    return false;
                }
            } else if self.b[self.i..].starts_with(b"/*") {
                if !self.block_comment() {
                    return false;
                }
            } else {
                return self.peek() != b'\r';
            }
        }
        true
    }
    fn line_comment(&mut self) -> bool {
        let rest = &self.b[self.i..];
        let end = rest.iter().position(|&b| b == b'\n').unwrap_or(rest.len());
        let text = rest[..end].strip_suffix(b"\r").unwrap_or(&rest[..end]);
        if text.contains(&b'\r') {
            return false;
        }
        self.i += text.len();
        true
    }
    fn block_comment(&mut self) -> bool {
        let Some(end) = find(&self.b[self.i + 2..], b"*/") else {
            return false;
        };
        let text = &self.b[self.i + 2..self.i + 2 + end];
        if find(text, b"/*").is_some()
            || text.iter().enumerate().any(|(i, &b)| b == b'\r' && text.get(i + 1) != Some(&b'\n'))
        {
            return false;
        }
        self.i += end + 4;
        true
    }
    fn name(&mut self) -> Option<String> {
        let start = self.i;
        loop {
            let first = self.i;
            while self.i < self.b.len()
                && (self.b[self.i].is_ascii_alphabetic()
                    || matches!(self.b[self.i], b'_' | b'$')
                    || self.i > first && self.b[self.i].is_ascii_digit())
            {
                self.i += 1;
            }
            if self.i == first || reserved(&self.b[first..self.i]) {
                return None;
            }
            if self.peek() != b'.' {
                return Some(String::from_utf8(self.b[start..self.i].to_vec()).unwrap());
            }
            self.i += 1;
        }
    }
}
fn reserved(word: &[u8]) -> bool {
    matches!(
        word,
        b"abstract"
            | b"assert"
            | b"boolean"
            | b"break"
            | b"byte"
            | b"case"
            | b"catch"
            | b"char"
            | b"class"
            | b"const"
            | b"continue"
            | b"default"
            | b"do"
            | b"double"
            | b"else"
            | b"enum"
            | b"extends"
            | b"final"
            | b"finally"
            | b"float"
            | b"for"
            | b"goto"
            | b"if"
            | b"implements"
            | b"import"
            | b"instanceof"
            | b"int"
            | b"interface"
            | b"long"
            | b"native"
            | b"new"
            | b"package"
            | b"private"
            | b"protected"
            | b"public"
            | b"return"
            | b"short"
            | b"static"
            | b"strictfp"
            | b"super"
            | b"switch"
            | b"synchronized"
            | b"this"
            | b"throw"
            | b"throws"
            | b"transient"
            | b"try"
            | b"void"
            | b"volatile"
            | b"while"
            | b"true"
            | b"false"
            | b"null"
            | b"_"
    )
}
