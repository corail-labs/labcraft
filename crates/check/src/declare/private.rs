//! What a library keeps for itself (spec 4.4): the list `private` of its manifest, against what the library declares and what its
//! public declarations write. The names written from another library are judged where each is resolved ([`Pass::kept_private`]).

use std::collections::{HashMap, HashSet};

use labcraft_graph::{Decl, Path, TypeExpr};
use labcraft_types::{Code, Diagnostic, Interner, Name, Related, Span, TyId, cut_text, normalize};

use super::{DeclaredLibrary, Pass, Scope, name_of_decl, path_text};
use crate::Origin;
use crate::load::Library;
use crate::uses::paths_of;

/// The list of each library, a name written twice at its first place. A name that no file writes is not there: nothing declares it.
pub(super) fn lists(loaded: &[Library], names: &Interner) -> Vec<HashMap<Name, Span>> {
    let list = |library: &Library| {
        let mut list = HashMap::new();
        for (text, span) in &library.manifest.private {
            if let Some(name) = names.find(&normalize(text)) {
                list.entry(name).or_insert(*span);
            }
        }
        list
    };
    loaded.iter().map(list).collect()
}

/// What follows the name, in the place of the list that `LC2027` gives.
const IN_THE_LIST: &str = "` is in the list `private` here";

/// The name that an `LC2027` is about, and the manifest that keeps it, as its message and its place in the list say them: none for
/// another code, and for a name too long for a report.
pub fn kept_by(diagnostic: &Diagnostic) -> Option<(&str, &str)> {
    let related = diagnostic.related.first().filter(|_| diagnostic.code() == Code::Lc2027)?;
    let name = related.message.strip_prefix('`')?.strip_suffix(IN_THE_LIST)?;
    (!labcraft_types::is_cut(name)).then_some((name, related.file.as_str()))
}

impl Pass<'_> {
    /// Why a file of another library cannot write `path`, which names `name` of `library`, with its place in the list.
    pub(super) fn kept_private(&self, library: usize, name: Name, from: &Scope<'_>, path: &Path) -> Option<(String, Vec<Related>)> {
        if library == from.library {
            return None;
        }
        let span = *self.private.get(library)?.get(&name)?;
        let source = self.loaded.get(library)?;
        let private = self.names.resolve(name);
        let message = format!(
            "`{}` is private: only the files directly in the folder of the library `{}` can name `{}` (4.4)",
            cut_text(&path_text(path, self.names)),
            cut_text(source.names_itself()),
            cut_text(private)
        );
        let related =
            Related { message: format!("`{}{IN_THE_LIST}", cut_text(private)), file: crate::manifest::shown(&source.shown), span: Some(span) };
        Some((message, vec![related]))
    }

    /// Whether writing the type `ty` in a file of the library `from` names one that another library keeps for itself.
    pub(super) fn names_private(&self, ty: TyId, from: usize) -> bool {
        self.ids.get(from).is_some_and(|from| self.table.private_in(ty, *from).is_some())
    }

    /// `LC0111` for a name of a list that its library does not have, and `LC2028` for a private type that a public function or a public
    /// type writes. A dependency says its errors, not its warnings (cli.md 3).
    pub(super) fn judge_private(&mut self, declared: &[DeclaredLibrary]) {
        let loaded = self.loaded;
        for (library, source) in loaded.iter().enumerate() {
            let shipped = source.origin == Origin::Shipped;
            if source.manifest.private.is_empty() || !(source.checked || shipped) {
                continue;
            }
            let Some(found) = declared.get(library) else { continue };
            let path = crate::manifest::shown(&source.shown);
            for (text, span) in &source.manifest.private {
                let wanted = normalize(text);
                let known = self
                    .names
                    .find(&wanted)
                    .is_some_and(|name| found.functions.contains_key(&name) || found.types.contains_key(&name) || self.is_refused(library, name));
                // A file that did not read has its own diagnostic, and may declare it.
                if known || found.broken_names.may_declare(&wanted) {
                    continue;
                }
                let message = format!("`private` names functions and types of this library, and `{}` is none (4.4)", cut_text(text));
                // All that the manifest of a shipped library says wrong is an error (cli.md 3).
                let code = if shipped { Code::Lc0105 } else { Code::Lc0111 };
                let mut diagnostic = Diagnostic::new(code, message, path.as_str());
                diagnostic.span = Some(*span);
                self.push(library, diagnostic);
            }
            if source.checked {
                self.judge_public(library);
            }
        }
    }

    /// `LC2028`, once for each private type of a public declaration, where it is first written.
    fn judge_public(&mut self, library: usize) {
        let loaded = self.loaded;
        let Some(source) = loaded.get(library) else { return };
        for file in &source.files {
            let Some(model) = &file.model else { continue };
            let (name, _, is_type) = name_of_decl(&model.file.decl);
            let Some(private) = self.private.get(library) else { return };
            if private.contains_key(&name) {
                continue;
            }
            let types: Vec<&TypeExpr> = match &model.file.decl {
                Decl::Function(function) => types_of(&function.signature),
                Decl::Extern(function) => types_of(&function.signature),
                Decl::Type(declared) => vec![&declared.ty],
            };
            let is_private = |name: Name| private.contains_key(&name) && self.index.get(library).is_some_and(|index| index.contains_key(&name));
            let (mut seen, mut found) = (HashSet::new(), Vec::new());
            // In the order of the text: `paths_of` gives a type before its arguments, the last first.
            for path in types.into_iter().flat_map(|ty| paths_of(ty).into_iter().rev()) {
                if path.rest.is_empty() && is_private(path.first) && seen.insert(path.first) {
                    found.push((path.first, path.id));
                }
            }
            let public = self.names.resolve(name);
            let function = (!is_type).then_some(public);
            let scope = Scope { library, file, model, generic: false, function };
            for (ty, id) in found {
                let kind = if is_type { "type" } else { "function" };
                let message = format!(
                    "the {kind} `{}` is public, and its type `{}` is private: what uses the library cannot name it (4.4)",
                    cut_text(public),
                    cut_text(self.names.resolve(ty))
                );
                self.error(&scope, Code::Lc2028, message, id);
            }
        }
    }
}

fn types_of(signature: &labcraft_graph::Signature) -> Vec<&TypeExpr> {
    signature.params.iter().map(|param| &param.ty).chain(signature.outputs.iter().map(|output| &output.ty)).collect()
}

#[cfg(test)]
mod tests;
