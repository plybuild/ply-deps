use super::child;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use tree_sitter::Node;

pub(super) struct RecordEdit {
    pub end: usize,
    pub parts: Vec<Range<usize>>,
}
pub(super) struct ConstructorEdit {
    keyword: Range<usize>,
    type_start: usize,
    qualified: bool,
}

pub(super) fn tokens(root: Node<'_>) -> Vec<Node<'_>> {
    let mut out = vec![];
    let mut pending = vec![root];
    while let Some(n) = pending.pop() {
        if n.kind().contains("comment") {
            continue;
        }
        if n.child_count() == 0 {
            if n.end_byte() > n.start_byte() {
                out.push(n);
            }
        } else {
            pending.extend((0..n.child_count()).rev().map(|i| n.child(i).unwrap()));
        }
    }
    out
}

pub(super) fn record_patterns(tokens: &[Node<'_>], retry: &mut [u8]) -> HashMap<usize, RecordEdit> {
    let mut edits = HashMap::new();
    let mut bodies = HashSet::new();
    let mut parens = vec![];
    let mut start = None;
    for (i, token) in tokens.iter().enumerate() {
        if start == Some(i)
            && let Some((end, open)) = record_head(tokens, i)
        {
            bodies.insert(open);
            if end > i + 1 && end == open {
                let (offset, edit) = rewrite_record_type(retry, &tokens[i..end]);
                edits.insert(offset, edit);
            }
        }
        match token.kind() {
            "case" => {
                if token.parent().is_none_or(|p| p.kind() != "switch_label" || p.has_error()) {
                    start = Some(i + 1);
                }
            }
            "instanceof" => {
                start = Some(if tokens.get(i + 1).is_some_and(|n| n.kind() == "final") {
                    i + 2
                } else {
                    i + 1
                });
            }
            "(" => {
                let pattern = bodies.contains(&i);
                parens.push(pattern);
                if pattern {
                    start = Some(i + 1);
                }
            }
            "," => {
                if parens.last() == Some(&true) {
                    start = Some(i + 1);
                }
            }
            ")" => {
                parens.pop();
            }
            _ => {}
        }
    }
    edits
}
fn record_head(tokens: &[Node<'_>], start: usize) -> Option<(usize, usize)> {
    let is_name = |n: Node<'_>| matches!(n.kind(), "identifier" | "type_identifier");
    if !is_name(tokens[start]) {
        return None;
    }
    let mut end = start + 1;
    while end + 1 < tokens.len() && tokens[end].kind() == "." && is_name(tokens[end + 1]) {
        end += 2;
    }
    let mut i = end;
    if i < tokens.len() && tokens[i].kind() == "<" {
        let mut depth = 1;
        i += 1;
        while i < tokens.len() && depth > 0 {
            match tokens[i].kind() {
                "<" => depth += 1,
                ">" => depth -= 1,
                "(" | ")" | ";" | "{" | "}" => return None,
                _ => {}
            }
            i += 1;
        }
    }
    (i < tokens.len() && tokens[i].kind() == "(").then_some((end, i))
}
fn rewrite_record_type(retry: &mut [u8], tokens: &[Node<'_>]) -> (usize, RecordEdit) {
    let mut edit = RecordEdit { end: tokens.last().unwrap().end_byte(), parts: vec![] };
    for token in tokens {
        if let Some(last) = edit.parts.last_mut()
            && last.end == token.start_byte()
        {
            last.end = token.end_byte();
        } else {
            edit.parts.push(token.byte_range());
        }
    }
    if edit.parts.len() == 1 {
        for i in (1..tokens.len()).step_by(2) {
            retry[tokens[i].start_byte()] = b'_';
        }
    } else {
        for token in &tokens[1..] {
            retry[token.byte_range()].fill(b' ');
        }
        edit.end = tokens[0].end_byte();
    }
    (edit.parts[0].start, edit)
}
pub(super) fn confirm_records(root: Node<'_>, edits: &HashMap<usize, RecordEdit>) -> bool {
    if root.has_error() {
        return false;
    }
    let mut confirmed = 0;
    let mut pending = vec![root];
    while let Some(n) = pending.pop() {
        if confirmed == edits.len() {
            break;
        }
        if n.kind() == "record_pattern"
            && let Some(name) = n.named_child(0)
            && edits
                .get(&name.start_byte())
                .is_some_and(|e| name.end_byte() == e.end && name.kind() == "identifier")
        {
            confirmed += 1;
        }
        pending.extend((0..n.named_child_count()).rev().map(|i| n.named_child(i).unwrap()));
    }
    confirmed == edits.len()
}

pub(super) fn constructors(
    tokens: &[Node<'_>],
    original: &[u8],
    retry: &mut [u8],
) -> HashMap<usize, ConstructorEdit> {
    let mut edits = HashMap::new();
    for i in 1..tokens.len().saturating_sub(1) {
        let n = tokens[i];
        if tokens[i + 1].kind() != "("
            || !matches!(n.kind(), "this" | "super" | "identifier" | "type_identifier")
        {
            continue;
        }
        let keyword = &original[n.byte_range()];
        if keyword != b"this" && keyword != b"super" {
            continue;
        }
        let mut prefix = Some(i - 1);
        let mut types = None;
        if tokens[i - 1].kind() == ">" {
            let mut parent = tokens[i - 1].parent();
            while let Some(p) = parent {
                if p.end_byte() != tokens[i - 1].end_byte() {
                    break;
                }
                if p.kind() == "type_arguments" {
                    types = Some(p);
                }
                parent = p.parent();
            }
            if let Some(types) = types {
                while let Some(p) = prefix {
                    if tokens[p].start_byte() < types.start_byte() {
                        break;
                    }
                    prefix = p.checked_sub(1);
                }
            }
        }
        let Some(prefix) = prefix else {
            continue;
        };
        if tokens[prefix].kind() == "{"
            || first_explicit_call(n)
            || enclosing_constructor(n).is_none()
        {
            continue;
        }
        let qualified = tokens[prefix].kind() == ".";
        if qualified && keyword == b"this" {
            continue;
        }
        let mut start = n.start_byte();
        let end = n.end_byte();
        let mut edit = ConstructorEdit { keyword: start..end, type_start: 0, qualified };
        if let Some(types) = types
            && !qualified
        {
            edit.type_start = types.start_byte();
            retry.copy_within(edit.type_start..start, edit.type_start + 2);
            retry[edit.type_start..edit.type_start + 2].copy_from_slice(b"x.");
            start += 2;
        }
        retry[start..end].fill(b'x');
        edits.insert(start, edit);
    }
    edits
}
fn first_explicit_call(keyword: Node<'_>) -> bool {
    let Some(call) = keyword.parent().filter(|n| n.kind() == "explicit_constructor_invocation")
    else {
        return false;
    };
    call.parent().is_some_and(|n| n.kind() == "constructor_body")
        && call.child_by_field_name("constructor") == Some(keyword)
        && !has_earlier_statement(call)
}
fn enclosing_constructor(n: Node<'_>) -> Option<Node<'_>> {
    let mut parent = n.parent();
    while let Some(p) = parent {
        match p.kind() {
            "constructor_body" => return Some(p),
            "method_declaration"
            | "compact_constructor_declaration"
            | "lambda_expression"
            | "class_body"
            | "enum_body"
            | "interface_body"
            | "annotation_type_body" => return None,
            _ => {}
        }
        parent = p.parent();
    }
    None
}
fn late_constructor_body(call: Node<'_>) -> Option<Node<'_>> {
    let statement = call.parent().filter(|n| n.kind() == "expression_statement")?;
    statement
        .parent()
        .filter(|n| n.kind() == "constructor_body" && has_earlier_statement(statement))
}
fn has_earlier_statement(n: Node<'_>) -> bool {
    let mut prev = n.prev_sibling();
    while let Some(p) = prev {
        if p.kind() != "{" && (!p.is_extra() || p.is_error()) {
            return true;
        }
        prev = p.prev_sibling();
    }
    false
}
pub(super) fn confirm_constructors(
    root: Node<'_>,
    edits: &HashMap<usize, ConstructorEdit>,
) -> Option<HashMap<usize, Range<usize>>> {
    let mut positions = HashMap::new();
    if edits.is_empty() {
        return Some(positions);
    }
    let mut calls = 0;
    let mut bodies = HashSet::new();
    let mut pending = vec![root];
    while let Some(n) = pending.pop() {
        if n.kind() == "method_invocation" {
            let name = n.child_by_field_name("name")?;
            if let Some(edit) = edits.get(&name.start_byte()) {
                let body = late_constructor_body(n)?;
                let receiver = n.child_by_field_name("object");
                let synthetic = edit.type_start != 0;
                if bodies.contains(&body.id())
                    || child(body, "explicit_constructor_invocation").is_some()
                    || receiver.is_some() != (edit.qualified || synthetic)
                    || name.end_byte() != edit.keyword.end
                    || child(n, "super").is_some()
                {
                    return None;
                }
                if synthetic {
                    let types = n.child_by_field_name("type_arguments")?;
                    let receiver = receiver?;
                    if types.start_byte() != edit.type_start + 2
                        || receiver.start_byte() != edit.type_start
                        || receiver.end_byte() != edit.type_start + 1
                    {
                        return None;
                    }
                    positions.insert(receiver.id(), edit.type_start..edit.type_start);
                    positions
                        .insert(receiver.next_sibling()?.id(), edit.type_start..edit.type_start);
                    restore_types(types, &mut positions);
                    positions.insert(name.id(), edit.keyword.clone());
                }
                bodies.insert(body.id());
                calls += 1;
            }
        }
        pending.extend((0..n.named_child_count()).rev().map(|i| n.named_child(i).unwrap()));
    }
    (calls == edits.len()).then_some(positions)
}
fn restore_types(root: Node<'_>, positions: &mut HashMap<usize, Range<usize>>) {
    let mut pending = vec![root];
    while let Some(n) = pending.pop() {
        positions.insert(n.id(), n.start_byte() - 2..n.end_byte() - 2);
        pending.extend((0..n.child_count()).rev().map(|i| n.child(i).unwrap()));
    }
}
