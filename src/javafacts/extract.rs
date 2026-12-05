use super::{child, rewrites::RecordEdit};
use crate::facts::{Import, Parsed, Position};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use tree_sitter::Node;

pub(super) struct Extraction<'a, 'tree> {
    pub content: &'a [u8],
    names: bool,
    pub edits: HashMap<usize, RecordEdit>,
    positions: HashMap<usize, Range<usize>>,
    line_starts: Vec<usize>,
    pub stack: Vec<Frame<'tree>>,
    pub declared: HashSet<usize>,
    has_function: bool,
    code: CodeLines,
    pub out: Parsed,
}
#[derive(Clone, Copy)]
pub(super) struct Frame<'a> {
    pub node: Node<'a>,
    pub first: bool,
}
#[derive(Clone, Copy, Default)]
pub(super) struct State {
    pub names: bool,
    pub in_package: bool,
    pub member_context: bool,
    pub first: bool,
}

impl<'a, 'tree> Extraction<'a, 'tree> {
    pub fn new(
        content: &'a [u8],
        names: bool,
        edits: HashMap<usize, RecordEdit>,
        positions: HashMap<usize, Range<usize>>,
    ) -> Self {
        let mut line_starts = vec![0];
        line_starts
            .extend(content.iter().enumerate().filter(|(_, b)| **b == b'\n').map(|(i, _)| i + 1));
        Self {
            content,
            names,
            edits,
            positions,
            line_starts,
            stack: vec![],
            declared: HashSet::new(),
            has_function: false,
            code: CodeLines::default(),
            out: Parsed::default(),
        }
    }
    pub fn read(mut self, root: Node<'tree>) -> Parsed {
        self.walk(root, State { names: self.names, ..State::default() });
        self.out.code_lines = self.code.sum();
        self.out.no_declarations = self.out.top_level_types.is_empty() && !self.has_function;
        self.out
    }
    fn walk(&mut self, root: Node<'tree>, state: State) {
        let mut pending = vec![(root, state, 0)];
        while let Some((n, mut state, depth)) = pending.pop() {
            // Restore the ancestors before visiting a sibling. Keeping them on
            // the heap preserves lexical scope without consuming the call stack.
            self.stack.truncate(depth);
            if n.kind().contains("comment") {
                continue;
            }
            self.stack.push(Frame { node: n, first: state.first });
            self.file_facts(n, depth);
            if state.names && n.is_named() {
                state = self.name_facts(n, depth, state);
            } else {
                state.names = false;
            }
            if n.child_count() == 0 {
                self.token(n);
            }
            let start = pending.len();
            let mut seen_named = false;
            let mut cursor = n.walk();
            for next in n.children(&mut cursor) {
                let mut below = state;
                below.first = next.is_named() && !seen_named;
                seen_named |= next.is_named();
                pending.push((next, below, depth + 1));
            }
            // A LIFO work list visits the first child first when pushed last.
            pending[start..].reverse();
        }
        self.stack.clear();
    }
    fn file_facts(&mut self, n: Node<'tree>, at: usize) {
        match n.kind() {
            "package_declaration" => {
                for i in 0..n.named_child_count() {
                    let c = n.named_child(i).unwrap();
                    if matches!(c.kind(), "identifier" | "scoped_identifier") {
                        self.out.package = self.import_fact(c).path;
                    }
                }
            }
            "import_declaration" if self.import_is_read(at) => {
                self.out.imports.push(self.import_fact(n))
            }
            "class_declaration"
            | "interface_declaration"
            | "enum_declaration"
            | "record_declaration"
            | "annotation_type_declaration"
                if at == 1 =>
            {
                let mut name = self.text(n.child_by_field_name("name"));
                if name.is_empty() {
                    name = self.text(child(n, "identifier"));
                }
                self.out.top_level_types.push(name);
            }
            _ => {}
        }
        if !self.has_function {
            self.has_function = self.is_function(n, at);
        }
    }
    fn is_function(&self, n: Node<'_>, at: usize) -> bool {
        match n.kind() {
            "method_declaration"
            | "constructor_declaration"
            | "compact_constructor_declaration"
            | "lambda_expression" => n.child_by_field_name("body").is_some(),
            "static_initializer" => child(n, "block").is_some(),
            "block" => {
                at > 0
                    && matches!(
                        self.stack[at - 1].node.kind(),
                        "class_body" | "enum_body_declarations"
                    )
            }
            _ => false,
        }
    }
    fn declaration_kind(&self, at: usize) -> &str {
        match self.stack[at].node.kind() {
            "class_declaration"
            | "interface_declaration"
            | "enum_declaration"
            | "record_declaration"
            | "annotation_type_declaration" => "class",
            "method_declaration"
            | "constructor_declaration"
            | "compact_constructor_declaration" => "method",
            "field_declaration" | "constant_declaration" => "field",
            "static_initializer" => "initializer",
            "block"
                if at > 0
                    && matches!(
                        self.stack[at - 1].node.kind(),
                        "class_body" | "enum_body_declarations"
                    ) =>
            {
                "initializer"
            }
            _ => "",
        }
    }
    fn import_is_read(&self, at: usize) -> bool {
        let mut i = 0;
        while i < at {
            if !self.stack[i].node.is_named() {
                return false;
            }
            match self.declaration_kind(i) {
                "" => {}
                "class" => {
                    let body = self.stack[i].node.child_by_field_name("body");
                    if i + 2 > at || body != Some(self.stack[i + 1].node) {
                        return false;
                    }
                    i += 1;
                }
                _ => return false,
            }
            i += 1;
        }
        true
    }
    fn import_fact(&self, n: Node<'_>) -> Import {
        let mut out = Import { position: self.position(n), ..Import::default() };
        self.import_tokens(n, &mut out);
        out
    }
    fn import_tokens(&self, root: Node<'_>, out: &mut Import) {
        let mut pending = vec![root];
        while let Some(n) = pending.pop() {
            if n.is_extra() || n.kind().contains("comment") {
                continue;
            }
            if n.child_count() > 0 {
                pending.extend((0..n.child_count()).rev().map(|i| n.child(i).unwrap()));
            } else {
                match n.kind() {
                    "import" | ";" => {}
                    "static" => out.r#static = true,
                    "*" => {
                        out.star = true;
                        out.path.push('*');
                    }
                    _ => out.path.push_str(&self.text(Some(n))),
                }
            }
        }
    }
    fn token(&mut self, n: Node<'_>) {
        if let Some(edit) = self.edits.get(&n.start_byte()) {
            for part in &edit.parts {
                self.code.add(self.line(part.start), self.line(part.end - 1));
            }
        } else {
            let r = self.offsets(n);
            if r.end > r.start {
                self.code.add(self.line(r.start), self.line(r.end - 1));
            }
        }
    }
    pub fn offsets(&self, n: Node<'_>) -> Range<usize> {
        self.positions.get(&n.id()).cloned().unwrap_or(n.byte_range())
    }
    pub fn text(&self, n: Option<Node<'_>>) -> String {
        n.map(|n| String::from_utf8_lossy(&self.content[self.offsets(n)]).into_owned())
            .unwrap_or_default()
    }
    fn position(&self, n: Node<'_>) -> Position {
        let r = self.offsets(n);
        self.position_at(r.start, r.end)
    }
    pub fn position_at(&self, start: usize, end: usize) -> Position {
        let line = self.line(start);
        Position {
            line,
            column: start - self.line_starts[line - 1] + 1,
            offset: start,
            end_offset: end,
        }
    }
    fn line(&self, offset: usize) -> usize {
        self.line_starts.partition_point(|&start| start <= offset)
    }
}

#[derive(Default)]
struct CodeLines {
    start: usize,
    end: usize,
    total: usize,
    open: bool,
}
impl CodeLines {
    fn add(&mut self, first: usize, last: usize) {
        if self.open && first <= self.end + 1 {
            self.end = self.end.max(last);
            return;
        }
        self.total = self.sum();
        self.start = first;
        self.end = last;
        self.open = true;
    }
    fn sum(&self) -> usize {
        self.total + if self.open { self.end - self.start + 1 } else { 0 }
    }
}
