//! Package only the host-provided source snapshot. Do not walk the release
//! directory or include its private directives and diagram metadata.
use super::files::{Export, ExportKind};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Cursor, Write},
};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

const MAX_FILES: usize = 256;
const MAX_BYTES: usize = 512 * 1024;

// Apply the host's source path syntax to ZIP members on every platform.
// Also reject Windows device aliases even when they have an extension.
fn safe_path(path: &str) -> bool {
    path.len() <= 240
        && path.split('/').count() <= 16
        && path.split('/').all(|part| {
            let stem = part.split('.').next().unwrap_or_default();
            !part.is_empty()
                && !part.starts_with(['.', '-'])
                && !part.ends_with('.')
                && part != "directives"
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-+@.[]()".contains(&b))
                && !matches!(
                    stem.as_bytes(),
                    b"con"
                        | b"aux"
                        | b"nul"
                        | b"prn"
                        | [b'c', b'o', b'm', b'0'..=b'9']
                        | [b'l', b'p', b't', b'0'..=b'9']
                )
        })
}

pub(super) fn archive(name: &str, source: BTreeMap<String, String>) -> Result<Export, String> {
    if !(1..=MAX_FILES).contains(&source.len()) {
        return Err("Expected 1–256 source files".into());
    }
    let mut remaining = MAX_BYTES;
    let mut paths = BTreeSet::new();
    for (path, body) in &source {
        remaining = remaining
            .checked_sub(body.len())
            .ok_or("Source exceeds 512 KiB")?;
        if body.contains('\0') {
            return Err("Expected UTF-8 source text".into());
        }
        let path = path.to_ascii_lowercase();
        if !safe_path(&path) || !paths.insert(path) {
            return Err("Unsafe or duplicate source path".into());
        }
    }
    // A file may not also be a parent directory on extraction.
    for path in &paths {
        if path
            .match_indices('/')
            .any(|(i, _)| paths.contains(&path[..i]))
        {
            return Err("A source file conflicts with a directory".into());
        }
    }

    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .unix_permissions(0o600);
    for (path, body) in source {
        writer
            .start_file(path, options)
            .map_err(|_| "Cannot add a source file to the ZIP")?;
        writer
            .write_all(body.as_bytes())
            .map_err(|_| "Cannot write the source ZIP")?;
    }
    let bytes = writer
        .finish()
        .map_err(|_| "Cannot finish the source ZIP")?
        .into_inner();
    Ok(Export::new(ExportKind::Source, name, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn archive_has_only_the_supplied_regular_files_with_private_write_access() {
        let source = BTreeMap::from([
            ("index.html".into(), "<p>Orbital station</p>\n".into()),
            (
                "src/Main.js".into(),
                "console.log('こんにちは 🌐');\r\n".into(),
            ),
            ("src/empty.txt".into(), String::new()),
        ]);
        let export = archive("../../Fleet:App", source.clone()).unwrap();
        assert_eq!(export.name, "Fleet-App.zip");
        let mut zip = zip::ZipArchive::new(Cursor::new(export.bytes)).unwrap();
        assert_eq!(zip.len(), source.len());
        for (path, body) in source {
            let mut member = zip.by_name(&path).unwrap();
            assert!(member.is_file() && !member.is_symlink());
            assert_eq!(member.unix_mode().unwrap() & 0o7777, 0o600);
            assert_eq!(member.compression(), CompressionMethod::Stored);
            let mut text = String::new();
            member.read_to_string(&mut text).unwrap();
            assert_eq!(text, body);
        }
    }

    #[test]
    fn unsafe_members_or_conflicts_reject_the_whole_download() {
        for path in [
            "",
            "/abs",
            "./x",
            "a/../x",
            r"C:\x",
            r"src\..\x",
            "a//b",
            "a/",
            "file:stream",
            "x\0",
            ".env",
            "a/.git/config",
            "DIRECTIVES/run/a.md",
            "a/Aux.txt",
            "a/COM1",
            "a.",
            "src",
            "SRC/main.JS",
        ] {
            let source = BTreeMap::from([
                ("src/Main.js".into(), "hello".into()),
                (path.into(), String::new()),
            ]);
            assert!(archive("a", source).is_err(), "{path:?}");
        }
    }

    #[test]
    fn source_budget_applies_to_the_whole_snapshot() {
        assert!(archive("a", BTreeMap::new()).is_err());
        let mut source = BTreeMap::new();
        for i in 0..MAX_FILES {
            source.insert(format!("{i}.txt"), "x".repeat(MAX_BYTES / MAX_FILES));
        }
        assert!(archive("a", source.clone()).is_ok());
        source.get_mut("0.txt").unwrap().push('x');
        assert!(archive("a", source.clone()).is_err());
        source.insert("0.txt".into(), String::new());
        source.insert("other.txt".into(), String::new());
        assert!(archive("a", source).is_err());
    }
}
