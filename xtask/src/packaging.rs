//! `cargo xtask packaging`: every `.xml` and `.wxs` file of `packaging/` is well formed (#334), so that a mistake in the
//! WiX source of the MSI or in a configuration of SignPath is seen by `lint`, not by a run of the workflow `release`. The
//! scripts of PowerShell there are parsed by the job `lint` of the workflow `checks`, which has PowerShell
//! (`docs/architecture.md`, sections 7 and 8).

use std::path::Path;

/// The extensions of the files read as XML, in any case.
const EXTENSIONS: [&str; 2] = ["xml", "wxs"];

/// The files of `packaging/` that git tracks or would add (`clean_room::repository_files`), so that the local gate sees a
/// file before its commit. None found is an error: the check would check nothing.
pub fn check(root: &Path) -> Result<(), String> {
    let files: Vec<String> = crate::clean_room::repository_files(root, "packaging")?
        .into_iter()
        .filter(|path| path.starts_with("packaging/") && is_xml(path) && root.join(path).is_file())
        .collect();
    if files.is_empty() {
        return Err("packaging: no .xml or .wxs file in packaging/, so nothing was checked".to_owned());
    }
    let violations: Vec<String> = files
        .iter()
        .filter_map(|file| match std::fs::read_to_string(root.join(file)) {
            Ok(text) => malformed(&text).map(|error| format!("{file} is not well-formed XML: {error}")),
            Err(error) => Some(format!("{file}: {error}")),
        })
        .collect();
    crate::report("packaging", files.len(), "XML files", violations)
}

fn is_xml(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, extension)| EXTENSIONS.iter().any(|known| known.eq_ignore_ascii_case(extension)))
}

/// Why `text` is not well-formed XML, or `None`. A DTD is allowed: well formed is all that is asked.
fn malformed(text: &str) -> Option<String> {
    let options = roxmltree::ParsingOptions { allow_dtd: true, ..roxmltree::ParsingOptions::default() };
    roxmltree::Document::parse_with_options(text, options).err().map(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::{is_xml, malformed};

    // The cases are written by hand from XML 1.0 (well-formedness constraints), not from the output of `malformed`.
    #[test]
    fn well_formed_files_pass() {
        for text in [
            "<a/>",
            "\u{feff}<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- a comment -->\n<a x=\"1\"><b>text</b><?wix pi?></a>\n",
            "<!DOCTYPE a [<!ENTITY e \"x\">]><a>&e;</a>",
            "<Wix xmlns=\"http://wixtoolset.org/schemas/v4/wxs\"><Package Version=\"$(Version)\" /></Wix>",
        ] {
            assert_eq!(malformed(text), None, "{text}");
        }
    }

    #[test]
    fn malformed_files_fail() {
        for text in ["", "<a>", "<a></b>", "<a><b></a></b>", "<a x=\"1\" x=\"2\"/>", "<a x=1/>", "<a/><b/>", "<a>&undefined;</a>", "<a>&</a>"] {
            assert!(malformed(text).is_some(), "{text}");
        }
    }

    #[test]
    fn only_xml_and_wxs_files_are_read() {
        for path in ["packaging/windows/labcraft.wxs", "packaging/windows/signpath/msi.xml", "packaging/A.XML"] {
            assert!(is_xml(path), "{path}");
        }
        for path in ["packaging/windows/try-msi.ps1", "packaging/xml", "packaging/a.xml.md", "packaging/a.wxsx"] {
            assert!(!is_xml(path), "{path}");
        }
    }
}
