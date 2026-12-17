//  This file is part of the source code for neocities-deploy, a command-  //
//  line tool for deploying your Neocities site.                           //
//                                                                         //
//  Copyright © 2024–2026 André Kugland                                    //
//                                                                         //
//  This program is free software: you can redistribute it and/or modify   //
//  it under the terms of the GNU General Public License as published by   //
//  the Free Software Foundation, either version 3 of the License, or      //
//  (at your option) any later version.                                    //
//                                                                         //
//  This program is distributed in the hope that it will be useful,        //
//  but WITHOUT ANY WARRANTY; without even the implied warranty of         //
//  MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the           //
//  GNU General Public License for more details.                           //
//                                                                         //
//  You should have received a copy of the GNU General Public License      //
//  along with this program. If not, see https://www.gnu.org/licenses/.    //

use anyhow::{Result, anyhow};
use neocities_client::response::ListEntry;
use sha1::{Digest, Sha1};
use std::ffi::OsStr;
use std::fmt::Write;
use std::fs;
use std::path::{MAIN_SEPARATOR, Path, PathBuf};

const NEOCITIES_IGNORE: &str = ".neocitiesignore";

/// Check whether an entry is a default ignore: one that is not uploaded, as
/// if it were listed in every `.neocitiesignore`, unless default ignores are
/// turned off.
///
/// These are `.git` (a repository or a submodule's link to one), and `.env`
/// and `.env.*` files (environment files, which often hold secrets).
/// Directories with those names are not, as they aren't environment files.
/// The server would accept most of them, since it hosts any text file, and
/// publish them.
fn is_default_ignore(name: &OsStr, is_dir: bool) -> bool {
    let name = name.as_encoded_bytes();
    name == b".git" || (!is_dir && (name == b".env" || name.starts_with(b".env.")))
}

/// A file or directory, local or on the site.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// Path of the entry, relative to the root of the tree and
    /// `/`-separated.
    pub path: String,
    /// Whether the entry is a file (with its size and hash) or a directory.
    pub kind: EntryKind,
}

/// Whether an [`Entry`] is a file or a directory.
#[derive(Debug, Clone, PartialEq)]
pub enum EntryKind {
    /// A directory.
    Directory,
    /// A file.
    File {
        /// Size of the file in bytes.
        size: u64,
        /// SHA-1 hash of the file, in lowercase hex.
        sha1_hash: String,
    },
}

impl Entry {
    /// Test whether the entry is a file.
    pub fn is_file(&self) -> bool {
        matches!(self.kind, EntryKind::File { .. })
    }

    /// Create a new `Entry` from the local file system.
    fn local(root: &Path, entry: &ignore::DirEntry) -> Result<Self> {
        // `{:?}` shows the bytes that aren't UTF-8; `display()` would hide
        // them.
        #[allow(clippy::unnecessary_debug_formatting)]
        let path = entry
            .path()
            .strip_prefix(root)
            .expect("the walk only yields paths under its root")
            .to_str()
            .ok_or_else(|| anyhow!("Non-UTF-8 path: {:?}", entry.path()))?
            .replace(MAIN_SEPARATOR, "/");
        let metadata = entry.metadata()?;
        let kind = if metadata.is_dir() {
            EntryKind::Directory
        } else {
            let contents = fs::read(entry.path())?;
            EntryKind::File {
                size: metadata.len(),
                sha1_hash: Sha1::digest(contents)
                    .iter()
                    .fold(String::new(), |mut hex, b| {
                        let _ = write!(hex, "{b:02x}");
                        hex
                    }),
            }
        };
        Ok(Self { path, kind })
    }
}

// Conversion of the API's `ListEntry` to `Entry`.
//
// The API only promises `size` and `sha1_hash` for files (see `ListEntry`'s
// docs), and they come straight off the network, so a file without them is
// an error rather than a panic.
impl TryFrom<ListEntry> for Entry {
    type Error = anyhow::Error;

    fn try_from(entry: ListEntry) -> Result<Self> {
        let kind = match entry {
            ListEntry {
                is_directory: true, ..
            } => EntryKind::Directory,
            ListEntry {
                size: Some(size),
                sha1_hash: Some(sha1_hash),
                ..
            } => EntryKind::File { size, sha1_hash },
            ListEntry { ref path, .. } => {
                return Err(anyhow!("Remote file {path:?} has no size or no SHA-1 hash"));
            }
        };
        Ok(Self {
            path: entry.path,
            kind,
        })
    }
}

/// Create a tree from the site's [`ListEntry`]s.
pub fn remote_tree(list: Vec<ListEntry>) -> Result<Vec<Entry>> {
    let mut tree = list
        .into_iter()
        .map(Entry::try_from)
        .collect::<Result<Vec<_>>>()?;
    tree.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(tree)
}

/// Create a local file tree from a path.
///
/// `.neocitiesignore` files and the entries they list are left out, as are,
/// unless `default_ignores` is false, entries for which
/// [`is_default_ignore`] holds.
pub fn local_tree(root: impl Into<PathBuf>, default_ignores: bool) -> Result<Vec<Entry>> {
    let root = root.into().canonicalize()?;

    let walk = ignore::WalkBuilder::new(&root)
        .follow_links(true)
        .same_file_system(false)
        .hidden(false)
        .git_global(false)
        .git_ignore(false)
        .add_custom_ignore_filename(NEOCITIES_IGNORE)
        .filter_entry(move |e| {
            let is_dir = e.file_type().is_some_and(|t| t.is_dir());
            e.file_name() != NEOCITIES_IGNORE
                && !(default_ignores && is_default_ignore(e.file_name(), is_dir))
        })
        .build();

    let mut tree = walk
        // The walk starts with the root itself, which is not in the tree.
        // (`min_depth(1)` would leave it out, but also its ignore file.)
        .filter(|e| !matches!(e, Ok(e) if e.depth() == 0))
        .map(|e| Entry::local(&root, &e?))
        .collect::<Result<Vec<_>>>()?;

    tree.sort_by(|a, b| a.path.cmp(&b.path));

    Ok(tree)
}

#[cfg(test)]
mod tests {
    use super::*;
    use itertools::assert_equal;

    const HELLO_SHA1: &str = "943a702d06f34599aee1f8da8ef9f7296031d699";
    const GOODBYE_SHA1: &str = "fcb7246c878762b3f752a6e1fc8573f154fffdec";

    fn create_local_tree() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();

        fs::write(root.path().join(NEOCITIES_IGNORE), "ignored").unwrap();
        fs::write(root.path().join("hello"), "Hello, world!").unwrap();
        fs::write(root.path().join("hello.txt"), "Hello, world!").unwrap();

        let subdir = root.path().join("subdir");
        fs::create_dir(&subdir).unwrap();
        fs::write(subdir.join("goodbye"), "Goodbye, world!").unwrap();
        fs::write(subdir.join("ignored"), "Ignored").unwrap();

        let empty = root.path().join("empty");
        fs::create_dir(empty).unwrap();

        // Never uploaded.
        let git = root.path().join(".git");
        fs::create_dir(&git).unwrap();
        fs::write(git.join("config"), "[remote]").unwrap();
        fs::write(subdir.join(".git"), "gitdir: ../.git/modules/subdir").unwrap();
        fs::write(root.path().join(".env"), "SECRET=1").unwrap();
        fs::write(subdir.join(".env.local"), "SECRET=2").unwrap();

        root
    }

    #[test]
    fn test_local_tree() {
        let root = create_local_tree();
        let tree = local_tree(root.path(), true).unwrap();
        assert_equal(
            tree.iter().map(|e| &e.path),
            ["empty", "hello", "hello.txt", "subdir", "subdir/goodbye"],
        );
        let file = |sha1_hash: &str, size| EntryKind::File {
            size,
            sha1_hash: sha1_hash.to_owned(),
        };
        assert_equal(
            tree.iter().map(|e| &e.kind),
            &[
                EntryKind::Directory,
                file(HELLO_SHA1, 13),
                file(HELLO_SHA1, 13),
                EntryKind::Directory,
                file(GOODBYE_SHA1, 15),
            ],
        );
        root.close().unwrap();
    }

    #[test]
    fn test_local_tree_keeps_other_dotfiles() {
        let root = tempfile::tempdir().unwrap();
        let well_known = root.path().join(".well-known");
        fs::create_dir(&well_known).unwrap();
        fs::write(well_known.join("atproto-did"), "did:plc:x").unwrap();
        fs::write(root.path().join(".gitignore"), "x").unwrap();
        fs::write(root.path().join(".environment"), "x").unwrap();
        fs::write(root.path().join(".envrc"), "x").unwrap();
        let tree = local_tree(root.path(), true).unwrap();
        assert_equal(
            tree.iter().map(|e| &e.path),
            [
                ".environment",
                ".envrc",
                ".gitignore",
                ".well-known",
                ".well-known/atproto-did",
            ],
        );
        root.close().unwrap();
    }

    #[test]
    fn test_local_tree_without_default_ignores() {
        let root = create_local_tree();
        let tree = local_tree(root.path(), false).unwrap();
        assert_equal(
            tree.iter().map(|e| &e.path),
            [
                ".env",
                ".git",
                ".git/config",
                "empty",
                "hello",
                "hello.txt",
                "subdir",
                "subdir/.env.local",
                "subdir/.git",
                "subdir/goodbye",
            ],
        );
        root.close().unwrap();
    }

    #[test]
    fn test_local_tree_ignores_env_files_but_not_env_directories() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join(".env"), "SECRET=1").unwrap();
        let env_dir = root.path().join(".env.d");
        fs::create_dir(&env_dir).unwrap();
        fs::write(env_dir.join("page.html"), "x").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            // Links are followed, so what counts is what they point to.
            symlink(".env", root.path().join(".env.link")).unwrap();
            symlink(".env.d", root.path().join(".env.dirlink")).unwrap();
        }
        let tree = local_tree(root.path(), true).unwrap();
        let mut expected = vec![".env.d", ".env.d/page.html"];
        if cfg!(unix) {
            expected.extend([".env.dirlink", ".env.dirlink/page.html"]);
        }
        assert_equal(tree.iter().map(|e| e.path.as_str()), expected);
        root.close().unwrap();
    }

    #[test]
    fn default_ignore_names() {
        for name in [".git", ".env", ".env.local", ".env.production"] {
            assert!(is_default_ignore(OsStr::new(name), false), "{name}");
        }
        assert!(is_default_ignore(OsStr::new(".git"), true));
        for name in [".env", ".env.d"] {
            assert!(!is_default_ignore(OsStr::new(name), true), "{name}");
        }
        for name in [
            ".gitignore",
            ".github",
            "git",
            "env",
            "a.env",
            ".envrc",
            ".environment",
            ".well-known",
        ] {
            assert!(!is_default_ignore(OsStr::new(name), false), "{name}");
        }
    }

    fn list_file(path: &str, size: u64, sha: &str) -> ListEntry {
        ListEntry {
            path: path.to_owned(),
            is_directory: false,
            created_at: "Sat, 13 Feb 2016 03:04:00 -0000".to_owned(),
            updated_at: "Sat, 13 Feb 2016 03:04:00 -0000".to_owned(),
            size: Some(size),
            sha1_hash: Some(sha.to_owned()),
        }
    }

    fn list_dir(path: &str) -> ListEntry {
        ListEntry {
            path: path.to_owned(),
            is_directory: true,
            created_at: "Sat, 13 Feb 2016 03:04:00 -0000".to_owned(),
            updated_at: "Sat, 13 Feb 2016 03:04:00 -0000".to_owned(),
            size: None,
            sha1_hash: None,
        }
    }

    #[test]
    fn entry_from_list_entry() {
        let file = Entry::try_from(list_file("a.txt", 42, "deadbeef")).unwrap();
        assert_eq!(file.path, "a.txt");
        assert_eq!(
            file.kind,
            EntryKind::File {
                size: 42,
                sha1_hash: "deadbeef".to_owned()
            }
        );
        let dir = Entry::try_from(list_dir("subdir")).unwrap();
        assert_eq!(dir.path, "subdir");
        assert_eq!(dir.kind, EntryKind::Directory);
    }

    #[test]
    fn remote_file_without_size_or_hash_is_an_error() {
        let no_size = ListEntry {
            size: None,
            ..list_file("a.txt", 42, "deadbeef")
        };
        let no_hash = ListEntry {
            sha1_hash: None,
            ..list_file("a.txt", 42, "deadbeef")
        };
        for entry in [no_size, no_hash] {
            let err = Entry::try_from(entry).unwrap_err();
            assert!(err.to_string().contains(r#""a.txt""#), "{err}");
        }
    }

    #[test]
    fn remote_tree_sorts_by_path() {
        let unsorted = vec![
            list_file("z.txt", 1, "h1"),
            list_dir("dir"),
            list_file("a.txt", 2, "h2"),
            list_file("dir/inside", 3, "h3"),
        ];
        let tree = remote_tree(unsorted).unwrap();
        let paths: Vec<_> = tree.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(paths, vec!["a.txt", "dir", "dir/inside", "z.txt"]);
    }
}
