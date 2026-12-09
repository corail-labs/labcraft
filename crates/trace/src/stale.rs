//! Whether a trace still matches the files it was made from (notation 6.1).

use sha2::{Digest, Sha256};

use crate::read::TraceHeader;

/// The SHA-256 of these bytes, in lowercase hexadecimal, as the first line of a trace gives it.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut text = String::with_capacity(64);
    for byte in digest {
        for nibble in [byte >> 4, byte & 15] {
            text.push(char::from_digit(u32::from(nibble), 16).unwrap_or('0'));
        }
    }
    text
}

/// The files that `diagram` resolved to draw the function that have changed since the run, or are gone (`None`), in
/// the order given. A file that the first line does not list is stale too: the run did not read it, or the line
/// dropped it, and either way the trace cannot be said to match it.
pub fn stale<'a>(header: &TraceHeader, files: &[(&'a str, Option<&[u8]>)]) -> Vec<&'a str> {
    let hashed: Vec<(&'a str, Option<String>)> = files.iter().map(|(name, bytes)| (*name, bytes.map(sha256_hex))).collect();
    let hashed: Vec<(&'a str, Option<&str>)> = hashed.iter().map(|(name, sha)| (*name, sha.as_deref())).collect();
    stale_hashed(header, &hashed)
}

/// [`stale`], from the SHA-256 of each file, in lowercase or uppercase hexadecimal, rather than its bytes.
pub fn stale_hashed<'a>(header: &TraceHeader, files: &[(&'a str, Option<&str>)]) -> Vec<&'a str> {
    files
        .iter()
        .filter(|(name, sha)| {
            let recorded = header.files.iter().find(|(file, _)| file == name).map(|(_, recorded)| recorded.as_str());
            match (recorded, sha) {
                (Some(recorded), Some(sha)) => !recorded.eq_ignore_ascii_case(sha),
                _ => true,
            }
        })
        .map(|(name, _)| *name)
        .collect()
}

/// The first file that differs between a trace and the files a run reads now, compared by their contents alone, whatever
/// their names (`docs/cli.md`, 6.4): a file of the first line whose SHA-256 the files of the run have fewer times, named
/// as the trace names it, or else a file of the run whose SHA-256 the first line gives fewer times, named as `files` name
/// it. `None` when the two hold the same contents, as many times each. Hexadecimal in either case.
pub fn changed_by_content<'a>(header: &'a TraceHeader, files: &'a [(String, String)]) -> Option<&'a str> {
    let count = |list: &[(String, String)], sha: &str| list.iter().filter(|(_, other)| other.eq_ignore_ascii_case(sha)).count();
    // The file of `from` that holds its contents once more than `among` does, counted up to it.
    let first_absent = |from: &'a [(String, String)], among: &[(String, String)]| {
        from.iter().enumerate().find(|(at, (_, sha))| count(from.get(..=*at).unwrap_or_default(), sha) > count(among, sha)).map(|(_, file)| file)
    };
    first_absent(&header.files, files).or_else(|| first_absent(files, &header.files)).map(|(file, _)| file.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// FIPS 180-2, appendix B.1, and the digest of nothing.
    #[test]
    fn sha256_follows_the_standard() {
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    }

    #[test]
    fn a_file_that_changed_or_went_is_stale() {
        let header = TraceHeader {
            files: vec![
                ("a.lcf".into(), sha256_hex(b"one")),
                ("b.lct".into(), sha256_hex(b"two").to_uppercase()),
                ("c.lcf".into(), sha256_hex(b"three")),
            ],
            ..TraceHeader::default()
        };
        let files: [(&str, Option<&[u8]>); 4] = [("a.lcf", Some(b"one")), ("b.lct", Some(b"two")), ("c.lcf", None), ("d.lcf", Some(b"four"))];
        assert_eq!(stale(&header, &files), ["c.lcf", "d.lcf"]);
        let changed: [(&str, Option<&[u8]>); 1] = [("a.lcf", Some(b"one\n"))];
        assert_eq!(stale(&header, &changed), ["a.lcf"]);
    }

    /// By contents: the names differ, the files are the same; a file changed is named as the trace names it, a file the
    /// run reads now and its run did not, as the run names it.
    #[test]
    fn files_are_compared_by_their_contents() {
        let header = TraceHeader {
            files: vec![("a.lcf".into(), sha256_hex(b"one")), ("b.lct".into(), sha256_hex(b"two").to_uppercase())],
            ..TraceHeader::default()
        };
        let now = |files: &[(&str, &[u8])]| -> Vec<(String, String)> {
            files.iter().map(|(name, bytes)| ((*name).to_owned(), sha256_hex(bytes))).collect()
        };
        assert_eq!(changed_by_content(&header, &now(&[("x/b.lct", b"two"), ("x/a.lcf", b"one")])), None);
        assert_eq!(changed_by_content(&header, &now(&[("x/a.lcf", b"one!"), ("x/b.lct", b"two")])), Some("a.lcf"));
        let more = now(&[("x/a.lcf", b"one"), ("x/b.lct", b"two"), ("x/c.lcf", b"three")]);
        assert_eq!(changed_by_content(&header, &more), Some("x/c.lcf"));
        // Two files of the same contents are two: one of them gone is a change.
        let twice = now(&[("x/a.lcf", b"one"), ("x/b.lct", b"two"), ("x/c.lcf", b"one")]);
        assert_eq!(changed_by_content(&header, &twice), Some("x/c.lcf"));
        let header = TraceHeader { files: now(&[("a.lcf", b"one"), ("c.lcf", b"one")]), ..TraceHeader::default() };
        assert_eq!(changed_by_content(&header, &now(&[("a.lcf", b"one")])), Some("c.lcf"));
    }
}
