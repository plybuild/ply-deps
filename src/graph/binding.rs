use crate::facts::{Binding, BindingKind, File, NameUse};
use std::collections::{HashMap, HashSet};

pub(super) struct NameScope<'a> {
    pub imported: HashSet<&'a str>,
    pub uncertain_imports: HashSet<&'a str>,
    bindings: HashMap<&'a str, Vec<&'a Binding>>,
}
impl<'a> NameScope<'a> {
    pub fn new(f: &'a File) -> Self {
        let mut s = Self {
            imported: HashSet::new(),
            uncertain_imports: HashSet::new(),
            bindings: HashMap::new(),
        };
        for b in &f.parsed.bindings {
            s.bindings.entry(&b.name).or_default().push(b);
        }
        for imp in &f.parsed.imports {
            if imp.star {
                continue;
            }
            let name = imp.path.rsplit('.').next().unwrap_or("");
            if imp.r#static {
                s.uncertain_imports.insert(name);
            } else {
                s.imported.insert(name);
            }
        }
        s
    }

    pub fn binding_at(&self, usage: &NameUse) -> (bool, bool) {
        let (mut bound, mut uncertain) = (false, false);
        for b in self.bindings.get(usage.name.as_str()).into_iter().flatten() {
            if !usage.expression_head && b.kind != BindingKind::Type {
                continue;
            }
            if usage.position.offset < b.start || usage.position.offset >= b.end {
                uncertain |= b.member && usage.member_context;
            } else if b.uncertain {
                uncertain = true;
            } else {
                bound = true;
            }
        }
        (bound, uncertain)
    }
}
