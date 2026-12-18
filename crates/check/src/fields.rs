//! The fields of a value of a struct, as a path reads them (spec 5.1, "A path can be an argument"): what a wire of a struct
//! offers where its struct does not fit (visual notation 2.7, "A field of a struct"; commands.md 9.11), asked by `edit`
//! and by the drawing, so that both list the same fields of the same types.

use std::collections::HashSet;

use labcraft_types::{LibraryId, Name, Ty, TyId};

use crate::Checked;

/// How deep the fields of a struct in a struct are listed: `.source.limit` is two levels, three at most (notation 2.7).
pub const FIELD_DEPTH: usize = 3;

/// The fields listed at most, whatever the depth *(proposed)*: a struct can have a million fields.
pub const MOST_FIELDS: usize = 1_000;

/// A field of a value, by its path from the value (`source`, `limit` for `.source.limit`), and its type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub path: Vec<Name>,
    pub ty: TyId,
}

impl Checked {
    /// What `ty` stands for: a declared type followed through its aliases to its definition. [`TyId::ERROR`] for a name
    /// that no library of the check declares.
    pub fn definition_of(&self, ty: TyId) -> TyId {
        self.declared_definition(ty).0
    }

    /// [`Checked::definition_of`], and the last declared type met on the way, by its library and its name: the one whose
    /// declaration is the definition (`Verdict` for its `enum`). None for a type that is no name.
    pub fn declared_definition(&self, ty: TyId) -> (TyId, Option<(LibraryId, Name)>) {
        let mut current = ty;
        let mut named = None;
        // An alias of an alias: a chain is at most as long as the types declared, counted once a name is met.
        let mut most: Option<usize> = None;
        let mut steps = 0;
        loop {
            let Ty::Named { library, name } = self.types.get(current) else { return (current, named) };
            let most = *most.get_or_insert_with(|| self.libraries.iter().map(|library| library.types.len()).sum());
            if steps > most {
                return (TyId::ERROR, named);
            }
            steps += 1;
            let declared = self.libraries.iter().find(|found| found.id == *library).and_then(|found| found.types.get(name));
            named = Some((*library, *name));
            match declared {
                Some(declared) if declared.definition == current => return (current, named),
                Some(declared) => current = declared.definition,
                None => return (TyId::ERROR, named),
            }
        }
    }

    /// The fields that a path can read from a value of type `ty`, in the order of their declaration, each followed by its own
    /// fields when it is a struct, [`FIELD_DEPTH`] levels down at most: `name`, `source`, `source.limit`, `voltage`. Empty for
    /// a type that is no struct. Of two fields of one name (`LC2013`), the first, as a path reads it.
    pub fn fields_of(&self, ty: TyId) -> Vec<Field> {
        let mut found = Vec::new();
        self.fields_into(ty, &mut Vec::new(), &mut found);
        found
    }

    fn fields_into(&self, ty: TyId, prefix: &mut Vec<Name>, found: &mut Vec<Field>) {
        let Ty::Struct(fields) = self.types.get(self.definition_of(ty)) else { return };
        let mut seen: HashSet<Name> = HashSet::new();
        for &(name, field) in fields {
            if !seen.insert(name) {
                continue;
            }
            if found.len() >= MOST_FIELDS {
                return;
            }
            prefix.push(name);
            found.push(Field { path: prefix.clone(), ty: field });
            if prefix.len() < FIELD_DEPTH {
                self.fields_into(field, prefix, found);
            }
            prefix.pop();
        }
    }
}
