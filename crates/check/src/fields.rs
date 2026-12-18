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
    /// a type that is no struct. Of two fields of one name (`LC2013`), the first, as a path reads it. The list is cut at
    /// [`MOST_FIELDS`]; [`Fields::complete`] says whether it holds every field, at every depth.
    pub fn fields_of(&self, ty: TyId) -> Fields {
        let mut found = Fields { list: Vec::new(), complete: true };
        self.fields_into(ty, &mut Vec::new(), &mut found);
        found
    }

    fn fields_into(&self, ty: TyId, prefix: &mut Vec<Name>, found: &mut Fields) {
        let Ty::Struct(fields) = self.types.get(self.definition_of(ty)) else { return };
        // A struct deeper than the list goes is not listed: the list is not complete.
        if prefix.len() >= FIELD_DEPTH {
            found.complete = fields.is_empty() && found.complete;
            return;
        }
        let mut seen: HashSet<Name> = HashSet::new();
        for &(name, field) in fields {
            if !seen.insert(name) {
                continue;
            }
            if found.list.len() >= MOST_FIELDS {
                found.complete = false;
                return;
            }
            prefix.push(name);
            found.list.push(Field { path: prefix.clone(), ty: field });
            self.fields_into(field, prefix, found);
            prefix.pop();
        }
    }
}

/// The fields of a type, as [`Checked::fields_of`] lists them, and whether the list holds them all: a struct deeper than
/// [`FIELD_DEPTH`], or past [`MOST_FIELDS`], has fields that it does not list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fields {
    pub list: Vec<Field>,
    pub complete: bool,
}

#[cfg(test)]
mod tests {
    //! What each list holds is worked out by hand from the types written here, in the order of their declaration, depth
    //! first, three levels down (notation 2.7, "A field of a struct").

    use std::borrow::Cow;

    use labcraft_graph::Decl;
    use labcraft_types::{Interner, Limits};

    use crate::{Content, Found, Libraries, LibrarySource, Origin, SourceFile, check};

    struct Nothing;

    impl Libraries for Nothing {
        fn find(&self, _: &str, _: Origin) -> Found {
            Found::NotFound
        }
    }

    /// The fields of the type of the input `x` of `main`, beside the types `types`, each file `labcraft 1` then its text;
    /// and whether the list is complete.
    fn fields_of_x(ty: &str, types: &[(&str, &str)]) -> (Vec<String>, bool) {
        let main = format!("fn main(x: {ty}) -> () {{}}");
        let files = std::iter::once(("main.lcf", main.as_str()))
            .chain(types.iter().copied())
            .map(|(shown, text)| SourceFile {
                shown: shown.to_owned(),
                content: Content::Bytes(Cow::Owned(format!("labcraft 1\n\n{text}\n").into_bytes())),
            })
            .collect();
        let mut names = Interner::new();
        let root = LibrarySource { files, ..LibrarySource::new(String::new(), String::new(), Origin::Project) };
        let checked = check(root, &Nothing, &mut names, &Limits::default());
        let file = checked.files.iter().find(|file| file.shown == "main.lcf").expect("main.lcf is checked");
        let Decl::Function(function) = &file.file.decl else { panic!("main.lcf declares a function") };
        let ty = file.resolved.ty(function.signature.params.first().expect("an input").id);
        let fields = checked.fields_of(ty);
        let paths = fields.list.iter().map(|field| field.path.iter().map(|name| names.resolve(*name)).collect::<Vec<_>>().join(".")).collect();
        (paths, fields.complete)
    }

    #[test]
    fn a_struct_in_a_struct_is_listed_in_full_after_its_field() {
        let types = [("A.lct", "type A = struct { s: S, v: f64 }"), ("S.lct", "type S = struct { limit: f64, low: f64 }")];
        assert_eq!(fields_of_x("A", &types), (vec!["s".to_owned(), "s.limit".to_owned(), "s.low".to_owned(), "v".to_owned()], true));
        // An alias lists the fields of the type it names; a type that is no struct has none.
        let alias = [types[0], types[1], ("P.lct", "type P = A")];
        assert_eq!(fields_of_x("P", &alias).0.len(), 4);
        assert_eq!(fields_of_x("f64", &[]), (Vec::new(), true));
    }

    #[test]
    fn three_levels_are_listed_and_a_struct_below_them_makes_the_list_incomplete() {
        let chain = |last: &str| {
            [
                ("A.lct", "type A = struct { b: B }".to_owned()),
                ("B.lct", "type B = struct { c: C }".to_owned()),
                ("C.lct", format!("type C = struct {{ d: {last} }}")),
                ("D.lct", "type D = struct { e: f64 }".to_owned()),
            ]
        };
        let deep = chain("D");
        let deep: Vec<(&str, &str)> = deep.iter().map(|(shown, text)| (*shown, text.as_str())).collect();
        assert_eq!(fields_of_x("A", &deep), (vec!["b".to_owned(), "b.c".to_owned(), "b.c.d".to_owned()], false));
        let flat = chain("f64");
        let flat: Vec<(&str, &str)> = flat.iter().map(|(shown, text)| (*shown, text.as_str())).collect();
        assert_eq!(fields_of_x("A", &flat), (vec!["b".to_owned(), "b.c".to_owned(), "b.c.d".to_owned()], true));
    }

    /// A struct that writes a field twice has an error (`LC2013`): its values have no type, and it lists no field.
    #[test]
    fn a_struct_that_writes_a_field_twice_lists_none() {
        assert_eq!(fields_of_x("A", &[("A.lct", "type A = struct { a: f64, b: f64, a: string }")]), (Vec::new(), true));
    }

    /// 10 fields of 10 fields of 10 fields are 1,110: the list stops at 1,000, and says so.
    #[test]
    fn the_list_is_cut_at_its_bound() {
        let ten = |of: &str| (0..10).map(|at| format!("f{at}: {of}")).collect::<Vec<_>>().join(", ");
        let types = [
            format!("type A = struct {{ {} }}", ten("B")),
            format!("type B = struct {{ {} }}", ten("C")),
            format!("type C = struct {{ {} }}", ten("f64")),
        ];
        let files = [("A.lct", types[0].as_str()), ("B.lct", types[1].as_str()), ("C.lct", types[2].as_str())];
        let (paths, complete) = fields_of_x("A", &files);
        assert_eq!((paths.len(), complete), (super::MOST_FIELDS, false));
        assert_eq!(paths.get(..3), Some(&["f0".to_owned(), "f0.f0".to_owned(), "f0.f0.f0".to_owned()][..]));
    }
}
