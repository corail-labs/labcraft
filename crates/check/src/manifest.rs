//! The `labcraft.toml` of a library, read whole (spec 4.2): one type for the libraries shipped with LabCraft and those of
//! the user. What it cannot say is a problem on its line, and that key is then read as absent.

use labcraft_format::is_name;
use labcraft_types::{Code, Span, cut_text, normalize};
use toml::de::{DeTable, DeValue};

use crate::mask::{Lines, Mask};
use crate::primitives::PrimitiveLibrary;

/// The keys that a manifest can have and that nothing reads yet (spec 4.2).
const RESERVED: [&str; 6] = ["license", "authors", "repository", "labcraft", "build", "tool"];

/// The longest path of an entry of `dependencies`, in bytes *(proposed)*: each of its names is a folder to list.
const MAX_PATH: usize = 4096;

/// The most names in that path *(proposed)*.
const MAX_FOLDERS: usize = 64;

/// The entries of `dependencies` that one check reads, of all the manifests together *(proposed)*.
pub(crate) const MAX_ENTRIES: usize = 1024;

/// A key of the wrong kind is `None`, or an empty list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Manifest {
    pub name: Option<String>,
    /// Three numbers, `1.2.0`: shown and reported, never compared.
    pub version: Option<String>,
    pub description: Option<String>,
    /// The libraries of other folders (spec 4.3), in the order of the manifest: one more than `MAX_ENTRIES` at most, on which a
    /// check says that the rest is not read.
    pub dependencies: Vec<Dependency>,
    /// The functions and the types that only the library uses (spec 4.4), each with its place in the list.
    pub private: Vec<(String, Span)>,
    /// Native functions that run even when `err` holds an error (spec 7.2).
    pub always: Vec<String>,
    /// Functions written in LabCraft that hold the resources they receive for their whole body (spec 8.1, 0.5.0).
    pub atomic: Vec<String>,
    /// Opaque types that are resources (spec 8.1).
    pub resources: Vec<String>,
    /// Categories of errors (spec 7.1).
    pub categories: Vec<String>,
    /// Its `[mask]` (spec 11.3), read apart (`Mask::read`).
    pub mask: Mask,
    /// Why the manifest of a user library without a native function could not be read: `LC0105` or `LC0106` by whether
    /// it has a function written in LabCraft that receives a resource, which only the types can say (cli.md 3).
    pub(crate) lost: Option<String>,
    /// Its `atomic` is of the wrong kind (`atomic = "query"`): a run that reaches the library is refused (cli.md 3).
    pub(crate) atomic_wrong: bool,
}

/// An entry of `dependencies`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dependency {
    /// The name that a `use` gives to the library, normalized (R-20).
    pub name: String,
    /// Its path from the folder of the manifest, with `/`; or why it has none, in one line, for `LC0108`.
    pub path: Result<String, String>,
    /// Its name in the manifest.
    pub span: Option<Span>,
}

/// What a manifest says that it cannot. The place is that of the key, for the codes that came with the whole manifest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub code: Code,
    pub message: String,
    pub span: Option<Span>,
}

impl Manifest {
    /// What the text says, but for its `[mask]`, and what it cannot say, in its order. The error is a text that is not TOML, in one line.
    pub fn read(text: &str) -> Result<(Manifest, Vec<Problem>), String> {
        let root = DeTable::parse(text).map_err(|error| error.message().to_owned())?;
        let lines = Lines::of(text);
        let mut read = Manifest::default();
        let mut problems: Vec<(usize, Problem)> = Vec::new();
        for (key, value) in root.get_ref() {
            let (at, value) = (key.span(), value.get_ref());
            let mut say = |code: Code, message: String, span: Option<Span>| problems.push((at.start, Problem { code, message, span }));
            if key.get_ref().as_ref() == "private" {
                match placed_strings(value, "private", &lines) {
                    Ok(names) => read.private = names,
                    Err(why) => say(Code::Lc0105, format!("{why}: everything in this library is public (4.4)"), Some(lines.span(at.clone()))),
                }
                continue;
            }
            // Those of before the whole manifest are errors, and have no place.
            let mut wrong = |message: String| say(Code::Lc0105, message, None);
            match key.get_ref().as_ref() {
                "name" => match value.as_str() {
                    Some(name) => read.name = Some(name.to_owned()),
                    None => wrong(format!("`name` must be a string, and is {}", value.type_str())),
                },
                "always" => {
                    read.always = strings(value, "always").unwrap_or_else(|why| {
                        wrong(why);
                        Vec::new()
                    })
                }
                "atomic" => {
                    read.atomic = strings(value, "atomic").unwrap_or_else(|why| {
                        read.atomic_wrong = true;
                        wrong(why);
                        Vec::new()
                    });
                }
                "resources" => {
                    read.resources = strings(value, "resources").unwrap_or_else(|why| {
                        wrong(why);
                        Vec::new()
                    })
                }
                "mask" => {}
                field => {
                    let mut warn = |message: String| say(Code::Lc0110, message, Some(lines.span(at.clone())));
                    match field {
                        "version" => match value.as_str() {
                            Some(version) if three_numbers(version) => read.version = Some(version.to_owned()),
                            Some(version) => {
                                warn(format!("`version` is three numbers, as `\"1.2.0\"`, and is `{}`: it is not read", cut_text(version)));
                            }
                            None => {
                                warn(format!("`version` is three numbers in a string, as `\"1.2.0\"`, and is {}: it is not read", value.type_str()))
                            }
                        },
                        "description" => match value.as_str() {
                            Some(description) => read.description = Some(description.to_owned()),
                            None => warn(format!("`description` must be a string, and is {}: it is not read", value.type_str())),
                        },
                        "categories" => {
                            read.categories = strings(value, field).unwrap_or_else(|why| {
                                warn(format!("{why}: it is not read"));
                                Vec::new()
                            });
                        }
                        "copied_from" if value.as_table().is_none() => {
                            warn(format!("`copied_from` must be a table, and is {}: it is not read", value.type_str()));
                        }
                        "copied_from" => {}
                        "dependencies" => match value.as_table() {
                            Some(table) => {
                                let mut entries: Vec<_> = table.iter().collect();
                                entries.sort_by_key(|(name, _)| name.span().start);
                                for (name, entry) in entries.into_iter().take(MAX_ENTRIES + 1) {
                                    let span = Some(lines.span(name.span()));
                                    let (path, unread) = path_of(name.get_ref(), entry.get_ref());
                                    let library = normalize(name.get_ref()).into_owned();
                                    // Of an entry that is never used, what it says beside changes nothing.
                                    let unread = never_used(&library).or(unread);
                                    problems.extend(unread.map(|message| (name.span().start, Problem { code: Code::Lc0110, message, span })));
                                    read.dependencies.push(Dependency { name: library, path, span });
                                }
                            }
                            None => warn(format!(
                                "`dependencies` is a table of the libraries of other folders, `meas = {{ path = \"../bench_a/meas\" }}`, and is {}: it is \
                                 not read; a library shipped with LabCraft and a folder of the project need no entry (4.3)",
                                value.type_str()
                            )),
                        },
                        _ if RESERVED.contains(&field) => {}
                        _ => warn(format!("a manifest has no key `{}`: it is not read (4.2)", cut_text(field))),
                    }
                }
            }
        }
        // In the order of the manifest, whatever the order in which the table gives its keys.
        problems.sort_by_key(|(at, _)| *at);
        Ok((read, problems.into_iter().map(|(_, problem)| problem).collect()))
    }

    /// What a manifest says when its host read it and it is TOML, whatever is wrong in it: for what is looked up in it before, or
    /// without, saying so.
    pub(crate) fn if_it_reads(manifest: Option<&Result<String, Box<str>>>) -> Option<Manifest> {
        Manifest::read(manifest?.as_deref().ok()?).ok().map(|(manifest, _)| manifest)
    }

    /// The name that the manifest gives to its folder in its files (spec 4.2): `None` for one that no `use` can write.
    pub fn own_name(&self) -> Option<String> {
        self.name.as_deref().map(|name| normalize(name).into_owned()).filter(|name| is_name(name))
    }
}

fn strings(value: &DeValue<'_>, key: &str) -> Result<Vec<String>, String> {
    let Some(items) = value.as_array() else {
        return Err(format!("`{key}` must be an array of strings, and is {}", value.type_str()));
    };
    let texts: Option<Vec<String>> = items.iter().map(|item| item.get_ref().as_str().map(str::to_owned)).collect();
    texts.ok_or_else(|| format!("`{key}` must be an array of strings"))
}

/// As [`strings`], each with its place.
fn placed_strings(value: &DeValue<'_>, key: &str, lines: &Lines<'_>) -> Result<Vec<(String, Span)>, String> {
    let texts = strings(value, key)?;
    let places = value.as_array().into_iter().flatten().map(|item| lines.span(item.span()));
    Ok(texts.into_iter().zip(places).collect())
}

/// Whether a `version` is of the form that a manifest gives, `1.2.0` (spec 4.2).
pub fn three_numbers(version: &str) -> bool {
    let mut parts = version.split('.');
    let mut number = || parts.next().is_some_and(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()));
    number() && number() && number() && parts.next().is_none()
}

/// Why no `use` reads an entry that has the name of a library of the language that nothing replaces (spec 4.3).
fn never_used(name: &str) -> Option<String> {
    let kept = PrimitiveLibrary::from_name(name).is_some_and(|library| !library.gives_way());
    kept.then(|| format!("`{name}` is a library of the language, which nothing replaces: this entry is never used (4.3)"))
}

/// The path of an entry of `dependencies` (spec 4.3), or why it has none; and what the entry says beside, which is not read.
fn path_of(name: &str, entry: &DeValue<'_>) -> (Result<String, String>, Option<String>) {
    let refused = |message: String| (Err(message), None);
    let shown = cut_text(name);
    if !is_name(name) {
        return refused(format!("`{shown}` is not a name that a `use` can write: an entry of `dependencies` bears the name of its library (4.3)"));
    }
    let Some(table) = entry.as_table() else {
        return refused(format!("`{shown}` must be a table, `{shown} = {{ path = \"../bench_a/meas\" }}`, and is {} (4.3)", entry.type_str()));
    };
    let field = |wanted: &str| table.iter().find(|(key, _)| key.get_ref().as_ref() == wanted).map(|(_, value)| value.get_ref());
    let Some(path) = field("path") else {
        return refused(match ["git", "version"].into_iter().find(|key| field(key).is_some()) {
            Some(key) => format!("`{shown}` is taken by `{key}`, which needs a newer LabCraft: this one reads a library from a `path` alone (4.3)"),
            None => format!("`{shown}` has no `path`: say where the folder of the library is, `{shown} = {{ path = \"../bench_a/meas\" }}` (4.3)"),
        });
    };
    let Some(path) = path.as_str() else {
        return refused(format!("the `path` of `{shown}` must be a string, and is {} (4.3)", path.type_str()));
    };
    if let Some(why) = path_refused(path) {
        return refused(format!("the `path` of `{shown}`, `{}`, {why} (4.3)", cut_text(path)));
    }
    let unknown = table.iter().map(|(key, _)| key.get_ref().as_ref()).find(|key| *key != "path");
    let unread = unknown.map(|key| format!("the entry `{shown}` of `dependencies` has a `path`, and its key `{}` is not read (4.3)", cut_text(key)));
    (Ok(path.to_owned()), unread)
}

/// Why a path cannot be that of a library: it must lead to the same folder on every computer that has the project beside it.
fn path_refused(path: &str) -> Option<String> {
    let bytes = path.as_bytes();
    let relative = "write it from the folder of this manifest, with `/`, as `../bench_a/meas`";
    if path.is_empty() {
        Some("is empty".to_owned())
    } else if path.len() > MAX_PATH {
        Some(format!("has more than {MAX_PATH} bytes"))
    } else if path.split('/').count() > MAX_FOLDERS {
        Some(format!("goes through more than {MAX_FOLDERS} folders"))
    } else if path.contains('\\') {
        Some(format!("holds a `\\`, which only Windows reads as a separator: {relative}"))
    } else if path.starts_with("//") {
        Some(format!("names another machine: {relative}"))
    } else if path.starts_with('/') {
        Some(format!("is absolute, and the project would open on one computer alone: {relative}"))
    } else if bytes.first().is_some_and(u8::is_ascii_alphabetic) && bytes.get(1) == Some(&b':') {
        Some(format!("names a drive, and the project would open on one computer alone: {relative}"))
    } else {
        None
    }
}

/// Whether a file, as reports show it, is the manifest of a library.
pub fn is_one(file: &str) -> bool {
    file.rsplit('/').next() == Some("labcraft.toml")
}

/// The manifest of a library as reports show it, as a host shows a file of the folder: `labcraft.toml` alone in the
/// current folder.
pub fn shown(folder: &str) -> String {
    match folder.strip_prefix("./").unwrap_or(folder) {
        "" | "." => "labcraft.toml".to_owned(),
        folder => format!("{}/labcraft.toml", folder.trim_end_matches('/')),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The problems of a manifest, as (code, line); 0 without a place.
    fn problems(text: &str) -> Vec<(&'static str, u32)> {
        let (_, problems) = Manifest::read(text).unwrap();
        problems.iter().map(|problem| (problem.code.as_str(), problem.span.map_or(0, |span| span.start.line))).collect()
    }

    /// The lines of the entries of `dependencies` that have no path.
    fn refused(text: &str) -> Vec<u32> {
        let (manifest, _) = Manifest::read(text).unwrap();
        manifest.dependencies.iter().filter(|entry| entry.path.is_err()).map(|entry| entry.span.map_or(0, |span| span.start.line)).collect()
    }

    #[test]
    fn a_manifest_gives_its_fields() {
        let text = "name = \"a\"\nversion = \"1.20.3\"\ndescription = \"D\"\nprivate = [\"p\"]\nalways = [\"close\"]\natomic = [\"query\"]\n\
                    resources = [\"session\"]\ncategories = [\"a.b\"]\n\n[dependencies]\nz = { path = \"../z\" }\ndsp = { path = \"../../shared/dsp\" }\n";
        let (manifest, found) = Manifest::read(text).unwrap();
        assert_eq!(found, []);
        assert_eq!((manifest.name.as_deref(), manifest.version.as_deref(), manifest.description.as_deref()), (Some("a"), Some("1.20.3"), Some("D")));
        let private: Vec<_> = manifest.private.iter().map(|(name, span)| (name.as_str(), span.start.line, span.start.column)).collect();
        assert_eq!(private, [("p", 4, 12)], "with its place");
        assert_eq!((manifest.always, manifest.atomic), (vec!["close".to_owned()], vec!["query".to_owned()]));
        assert_eq!((manifest.resources, manifest.categories), (vec!["session".to_owned()], vec!["a.b".to_owned()]));
        let entries: Vec<_> = manifest.dependencies.iter().map(|entry| (entry.name.as_str(), entry.path.as_deref().ok())).collect();
        assert_eq!(entries, [("z", Some("../z")), ("dsp", Some("../../shared/dsp"))], "in the order of the manifest");
        assert_eq!(Manifest::read("").unwrap(), (Manifest::default(), Vec::new()));
    }

    #[test]
    fn the_reserved_keys_say_nothing_and_any_other_is_a_warning_on_its_line() {
        let reserved = "license = \"MIT\"\nauthors = [\"A\"]\nrepository = \"r\"\nlabcraft = \"0.10\"\ncopied_from = { version = \"1.2.0\" }\n\
                        [build]\ntarget = 1\n[tool.x]\ny = 1\n";
        assert_eq!(problems(reserved), []);
        assert_eq!(problems("name = \"a\"\nlisence = \"MIT\"\nversion = \"1.2\"\n"), [("LC0110", 2), ("LC0110", 3)]);
        for version in ["\"1\"", "\"1.2.0.0\"", "\"1..0\"", "\"1.2.x\"", "\"v1.2.0\"", "\"1.2.0-rc1\"", "\"\"", "1.2", "3"] {
            assert_eq!(problems(&format!("version = {version}\n")), [("LC0110", 1)], "{version}");
        }
        assert_eq!(problems("description = 1\ncategories = [1]\ncopied_from = 1\n").len(), 3);
        for private in ["\"p\"", "[\"p\", 1]", "{ p = true }", "true"] {
            assert_eq!(problems(&format!("version = \"1.0.0\"\nprivate = {private}\n")), [("LC0105", 2)], "{private}");
        }
        assert_eq!(problems("private = []\n"), []);
        assert_eq!(problems("dependencies = [\"visa\"]\n"), [("LC0110", 1)], "a list of before 0.10.0");
    }

    #[test]
    fn a_text_that_is_not_toml_is_refused_and_a_key_of_the_wrong_kind_is_wrong() {
        for text in ["name = ", "always = [\"close\"", "nonsense", "name = \"a\"\nname = \"b\"\n"] {
            assert!(Manifest::read(text).is_err(), "{text}");
        }
        let (read, problems) = Manifest::read("name = 1\nalways = \"close\"\natomic = \"query\"\nresources = [\"session\", 2]\n").unwrap();
        assert_eq!(read, Manifest { atomic_wrong: true, ..Manifest::default() });
        assert!(problems.iter().all(|problem| problem.code == Code::Lc0105 && problem.span.is_none()));
        assert_eq!(
            problems.iter().map(|problem| problem.message.as_str()).collect::<Vec<_>>(),
            [
                "`name` must be a string, and is integer",
                "`always` must be an array of strings, and is string",
                "`atomic` must be an array of strings, and is string",
                "`resources` must be an array of strings"
            ]
        );
    }

    #[test]
    fn an_entry_that_leads_nowhere_everywhere_is_refused() {
        for entry in [
            "\"../x\"",
            "{}",
            "{ path = 1 }",
            "{ path = \"\" }",
            "{ path = \"/abs/dsp\" }",
            "{ path = \"//server/share/dsp\" }",
            "{ path = 'C:\\dsp' }",
            "{ path = \"C:/dsp\" }",
            "{ path = \"c:dsp\" }",
            "{ path = '..\\dsp' }",
            "{ path = '\\\\server\\dsp' }",
            "{ git = \"https://example.org/dsp\" }",
            "{ version = \"1.2.0\" }",
        ] {
            let text = format!("[dependencies]\ndsp = {entry}\n");
            assert_eq!(refused(&text), [2], "{entry}");
            assert_eq!(problems(&text), [], "{entry}");
        }
        assert_eq!(refused(&format!("[dependencies]\ndsp = {{ path = \"{}\" }}\n", "../".repeat(2000))), [2]);
        assert_eq!(refused("[dependencies]\n\"a.b\" = { path = \"../x\" }\n\"my lib\" = { path = \"../x\" }\n"), [2, 3]);
        assert_eq!(problems("[dependencies]\ndsp = { path = \"../dsp\", version = \"1.2.0\" }\n"), [("LC0110", 2)], "never ignored without a word");
        let (git, _) = Manifest::read("[dependencies]\ndsp = { git = \"g\" }\n").unwrap();
        assert!(git.dependencies[0].path.as_ref().is_err_and(|why| why.contains("needs a newer LabCraft")));
    }

    #[test]
    fn only_a_name_that_a_use_can_write_names_the_folder() {
        let own = |name: &str| Manifest::read(&format!("name = \"{name}\"\n")).unwrap().0.own_name();
        assert_eq!(own("meas").as_deref(), Some("meas"));
        assert_eq!(own("cafe\u{301}").as_deref(), Some("caf\u{E9}"));
        assert_eq!((own("my bench"), own("a.b"), own("")), (None, None, None));
    }
}
