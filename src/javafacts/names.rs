use super::{
    child,
    extract::{Extraction, State},
};
use crate::facts::{Binding, BindingKind, NameUse};
use tree_sitter::Node;

impl<'tree> Extraction<'_, 'tree> {
    pub(super) fn name_facts(&mut self, n: Node<'tree>, at: usize, mut s: State) -> State {
        match n.kind() {
            "import_declaration" | "string_literal" | "character_literal" => {
                s.names = false;
                return s;
            }
            "package_declaration" => {
                s.in_package = true;
                return s;
            }
            _ => {}
        }
        if !s.in_package {
            self.declare(n, at);
        }
        if matches!(n.kind(), "class_body" | "interface_body" | "enum_body") {
            let owner = self.stack[at - 1].node;
            s.member_context |= owner.kind() == "object_creation_expression"
                || owner.child_by_field_name("superclass").is_some()
                || child(owner, "super_interfaces").is_some()
                || child(owner, "extends_interfaces").is_some();
        }
        if !self.declared.contains(&n.id()) && self.name_use(n.kind(), at) {
            let mut name = self.text(Some(n));
            if self.edits.contains_key(&n.start_byte())
                && let Some(dot) = name.find('.')
            {
                name.truncate(dot);
            }
            if !name.is_empty() {
                let start = self.offsets(n).start;
                self.out.uses.push(NameUse {
                    position: self.position_at(start, start + name.len()),
                    name,
                    expression_head: self.expression_head(n.kind(), at),
                    member_context: s.member_context,
                });
            }
        }
        s
    }
    fn declare(&mut self, n: Node<'tree>, at: usize) {
        match n.kind() {
            "class_declaration"
            | "interface_declaration"
            | "enum_declaration"
            | "record_declaration"
            | "annotation_type_declaration" => {
                let name = n.child_by_field_name("name");
                if at == 1 {
                    if let Some(name) = name {
                        self.declared.insert(name.id());
                    }
                } else {
                    self.bind(name, at, BindingKind::Type);
                }
            }
            "type_parameter" => self.bind(child(n, "type_identifier"), at, BindingKind::Type),
            "variable_declarator"
            | "formal_parameter"
            | "catch_formal_parameter"
            | "resource"
            | "enhanced_for_statement"
            | "enum_constant"
            | "instanceof_expression" => {
                self.bind(n.child_by_field_name("name"), at, BindingKind::Variable)
            }
            "type_pattern" | "record_pattern_component" => {
                if let Some(last) =
                    n.named_child_count().checked_sub(1).and_then(|i| n.named_child(i))
                    && last.kind() == "identifier"
                {
                    self.bind(Some(last), at, BindingKind::Variable);
                }
            }
            "lambda_expression" => {
                if let Some(p) = n.child_by_field_name("parameters")
                    && p.kind() == "identifier"
                {
                    self.bind(Some(p), at, BindingKind::Variable);
                }
            }
            "inferred_parameters" => {
                for i in 0..n.named_child_count() {
                    let c = n.named_child(i).unwrap();
                    if c.kind() == "identifier" {
                        self.bind(Some(c), at, BindingKind::Variable);
                    }
                }
            }
            _ => {}
        }
    }
    fn bind(&mut self, name: Option<Node<'tree>>, declaration: usize, kind: BindingKind) {
        if let Some(name) = name {
            self.declared.insert(name.id());
            self.out.bindings.push(self.binding(name, declaration, kind));
        }
    }
    fn above(&self, end: usize, kinds: &[&str]) -> Option<Node<'tree>> {
        self.stack[..end].iter().rev().find(|f| kinds.contains(&f.node.kind())).map(|f| f.node)
    }
    fn binding(&self, name: Node<'tree>, declaration: usize, kind: BindingKind) -> Binding {
        let mut declaration = declaration;
        'declaration: loop {
            let mut b = Binding {
                name: self.text(Some(name)),
                kind,
                start: 0,
                end: 0,
                uncertain: false,
                member: false,
            };
            let set = |mut b: Binding, scope: Node<'_>, after: bool| {
                b.start = if after { name.start_byte() } else { scope.start_byte() };
                b.end = scope.end_byte();
                b
            };
            match self.stack[declaration].node.kind() {
                "type_parameter" => {
                    if let Some(p) = self.above(
                        declaration,
                        &[
                            "method_declaration",
                            "constructor_declaration",
                            "class_declaration",
                            "interface_declaration",
                            "record_declaration",
                        ],
                    ) {
                        return set(b, p, false);
                    }
                }
                "enhanced_for_statement" => {
                    return set(
                        b,
                        self.stack[declaration].node.child_by_field_name("body").unwrap(),
                        false,
                    );
                }
                "resource" => {
                    if let Some(p) = self.above(declaration, &["try_with_resources_statement"]) {
                        b = set(b, p, true);
                        b.end = p.child_by_field_name("body").unwrap().end_byte();
                        return b;
                    }
                }
                "formal_parameter"
                | "catch_formal_parameter"
                | "spread_parameter"
                | "inferred_parameters"
                | "lambda_expression" => {
                    if let Some(p) = self.above(
                        declaration + 1,
                        &[
                            "method_declaration",
                            "constructor_declaration",
                            "lambda_expression",
                            "catch_clause",
                            "record_declaration",
                        ],
                    ) {
                        return set(b, p, false);
                    }
                }
                "instanceof_expression" | "type_pattern" | "record_pattern_component" => {
                    b.uncertain = true;
                    if let Some(p) = self.above(
                        declaration,
                        &["method_declaration", "constructor_declaration", "lambda_expression"],
                    ) {
                        return set(b, p, false);
                    }
                }
                _ => {}
            }
            for i in (0..declaration).rev() {
                let node = self.stack[i].node;
                match node.kind() {
                    "class_body" | "interface_body" | "enum_body" | "annotation_type_body" => {
                        b.member = true;
                        return set(b, node, false);
                    }
                    "block" | "constructor_body" | "switch_block" | "for_statement" => {
                        return set(b, node, true);
                    }
                    "spread_parameter" => {
                        declaration = i;
                        continue 'declaration;
                    }
                    _ => {}
                }
            }
            b.uncertain = true;
            return set(b, self.stack[0].node, false);
        }
    }
    fn name_use(&self, kind: &str, at: usize) -> bool {
        if at == 0 {
            return false;
        }
        let n = self.stack[at];
        let p = self.stack[at - 1].node;
        if kind == "type_identifier" {
            if self.constructed_member_type(at) {
                return false;
            }
            return p.kind() != "scoped_type_identifier" || n.first;
        }
        if kind != "identifier" {
            return false;
        }
        match p.kind() {
            "field_access" | "method_invocation" | "explicit_constructor_invocation" => {
                p.child_by_field_name("object") == Some(n.node)
            }
            "annotation" | "marker_annotation" => p.child_by_field_name("name") == Some(n.node),
            "scoped_identifier" => {
                if !n.first {
                    return false;
                }
                self.stack[..at]
                    .iter()
                    .rev()
                    .find(|f| f.node.kind() != "scoped_identifier")
                    .is_some_and(|f| matches!(f.node.kind(), "annotation" | "marker_annotation"))
            }
            "method_reference" | "record_pattern" | "object_creation_expression" => n.first,
            _ => false,
        }
    }
    fn constructed_member_type(&self, at: usize) -> bool {
        let mut n = at;
        if n > 0 && self.stack[n - 1].node.kind() == "generic_type" && self.stack[n].first {
            n -= 1;
        }
        if n == 0 {
            return false;
        }
        let creation = self.stack[n - 1].node;
        if creation.kind() != "object_creation_expression"
            || creation.child_by_field_name("type") != Some(self.stack[n].node)
        {
            return false;
        }
        for i in 0..creation.child_count() {
            match creation.child(i).unwrap().kind() {
                "." => return true,
                "new" => return false,
                _ => {}
            }
        }
        false
    }
    fn expression_head(&self, kind: &str, at: usize) -> bool {
        if kind == "type_identifier" || at == 0 {
            return false;
        }
        let p = self.stack[at - 1].node;
        match p.kind() {
            "field_access" => !p
                .child_by_field_name("field")
                .is_some_and(|f| matches!(f.kind(), "this" | "super")),
            "method_reference" => {
                !(0..p.child_count()).any(|i| p.child(i).unwrap().kind() == "new")
            }
            "method_invocation"
            | "explicit_constructor_invocation"
            | "object_creation_expression" => true,
            _ => false,
        }
    }
}
