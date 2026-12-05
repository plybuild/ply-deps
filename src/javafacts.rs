//! Java facts from one reusable parser per worker; no file-system access.
mod extract;
mod names;
mod rewrites;

use crate::facts::Parsed;
use extract::Extraction;
use std::fmt;
use tree_sitter::{Node, Parser};

#[derive(Debug, Eq, PartialEq)]
pub enum Error {
    Parse,
    NoTree,
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Parse => "the Java grammar reported an error or a missing node",
            Self::NoTree => "the parser returned no tree",
        })
    }
}
impl std::error::Error for Error {}

/// Each worker owns its reader. Reading releases the tree and keeps no content.
pub struct Reader {
    parser: Parser,
}
impl Reader {
    pub fn new() -> Result<Self, tree_sitter::LanguageError> {
        let mut parser = Parser::new();
        parser.set_language(&tree_sitter_java::LANGUAGE.into())?;
        Ok(Self { parser })
    }

    pub fn read(&mut self, content: &[u8], names: bool) -> Result<Parsed, Error> {
        let mut tree = self.parser.parse(content, None).ok_or(Error::NoTree)?;
        let mut edits = Default::default();
        let mut positions = Default::default();
        if tree.root_node().has_error() {
            let tokens = rewrites::tokens(tree.root_node());
            let mut retry = content.to_vec();
            let record_edits = rewrites::record_patterns(&tokens, &mut retry);
            let constructor_edits = rewrites::constructors(&tokens, content, &mut retry);
            if !record_edits.is_empty() || !constructor_edits.is_empty() {
                let reparsed = self.parser.parse(&retry, None).ok_or(Error::NoTree)?;
                let root = reparsed.root_node();
                if rewrites::confirm_records(root, &record_edits)
                    && let Some(restored) = rewrites::confirm_constructors(root, &constructor_edits)
                {
                    edits = record_edits;
                    positions = restored;
                    tree = reparsed;
                }
            }
        }
        if tree.root_node().has_error() && has_error_node(tree.root_node()) {
            return Err(Error::Parse);
        }
        Ok(Extraction::new(content, names, edits, positions).read(tree.root_node()))
    }
}

fn child<'a>(n: Node<'a>, kind: &str) -> Option<Node<'a>> {
    (0..n.named_child_count()).filter_map(|i| n.named_child(i)).find(|c| c.kind() == kind)
}
fn has_error_node(root: Node<'_>) -> bool {
    let mut pending = vec![root];
    while let Some(n) = pending.pop() {
        if n.is_error() || n.is_missing() {
            return true;
        }
        if n.has_error() {
            pending.extend((0..n.child_count()).rev().map(|i| n.child(i).unwrap()));
        }
    }
    false
}

#[cfg(test)]
mod tests;
