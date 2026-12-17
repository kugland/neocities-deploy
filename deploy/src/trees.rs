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
use itertools::Itertools;
use neocities_client::response::ListEntry;
use sha1::{Digest, Sha1};
use std::ffi::OsStr;
use std::fmt::Write;
use std::fs;
use std::path::{MAIN_SEPARATOR, Path, PathBuf};

const NEOCITIES_IGNORE: &str = ".neocitiesignore";

/// Check whether an entry is a default ignore: one that is not uploaded, as if
/// it were listed in every `.neocitiesignore`, unless default ignores are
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

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// Path of the entry, relative to the root of the tree.
    pub path: String,
    /// Information about the file, if it is a file.
    pub info: Option<FileInfo>,
    /// Full path to the file on the local file system, if it is local.
    pub local_path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FileInfo {
    /// Size of the file in bytes.
    pub size: u64,
    /// SHA-1 hash of the file.
    pub sha1_sum: String,
}

impl Entry {
    /// Test whether the entry is a file.
    pub fn is_file(&self) -> bool {
        self.info.is_some()
    }

    /// Check whether two entries have the same content.
    pub fn is_same(&self, other: &Self) -> bool {
        self.info == other.info
    }

    /// Create a new `Entry` from the local file system.
    fn local(root: &Path, entry: &ignore::DirEntry) -> Result<Self> {
        let local_path = entry.path();
        // `{:?}` shows the bytes that aren't UTF-8; `display()` would hide
        // them.
        #[allow(clippy::unnecessary_debug_formatting)]
        let path = local_path
            .strip_prefix(root)
            .unwrap_or_else(|_| entry.path())
            .to_str()
            .ok_or(anyhow!("Non-UTF-8 path: {:?}", entry.path()))?
            .to_owned();
        let path = if MAIN_SEPARATOR == '/' {
            path
        } else {
            // Replace Windows path separators with Unix ones.
            path.replace(MAIN_SEPARATOR, "/")
        };
        let local_path = Some(local_path.canonicalize()?);
        let metadata = entry.metadata()?;
        let info = if metadata.is_dir() {
            None
        } else {
            let size = metadata.len();
            let sha1_sum = {
                let contents = fs::read(entry.path())?;
                Sha1::digest(contents)
                    .iter()
                    .fold(String::new(), |mut hex, b| {
                        let _ = write!(hex, "{b:02x}");
                        hex
                    })
            };
            Some(FileInfo { size, sha1_sum })
        };
        Ok(Self {
            path,
            info,
            local_path,
        })
    }
}

// Conversion of API’s `ListEntry` to `Entry`.
//
// This is fallible rather than an `expect`-ing `From` impl:
// `size`/`sha1_hash` come straight off the network, and the API's own
// contract only promises they're present for non-directory entries (see
// `ListEntry`'s docs), so a malformed or unexpected response must surface as
// an error instead of panicking the whole process.
impl TryFrom<&ListEntry> for Entry {
    type Error = anyhow::Error;

    fn try_from(entry: &ListEntry) -> Result<Self> {
        let info = if entry.is_directory {
            None
        } else {
            Some(FileInfo {
                size: entry
                    .size
                    .ok_or_else(|| anyhow!("Remote file {:?} has no size", entry.path))?,
                sha1_sum: entry
                    .sha1_hash
                    .clone()
                    .ok_or_else(|| anyhow!("Remote file {:?} has no SHA-1 hash", entry.path))?,
            })
        };
        Ok(Self {
            path: entry.path.clone(),
            info,
            local_path: None,
        })
    }
}

/// Create a tree from a list of [`ListEntry`] from the API.
pub fn remote_tree(list: &[ListEntry]) -> Result<Vec<Entry>> {
    let mut res: Vec<_> = list.iter().map(Entry::try_from).try_collect()?;
    res.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(res)
}

/// Create a local file tree from a path.
///
/// Unless `default_ignores` is false, entries for which
/// [`is_default_ignore`] holds are left out.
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
            !default_ignores || e.depth() == 0 || !is_default_ignore(e.file_name(), is_dir)
        })
        .build();

    let mut tree: Vec<_> = walk
        .into_iter()
        .map(|e| Entry::local(&root, &e?))
        .filter_ok(|e| !e.path.is_empty())
        .filter_ok(|e| !e.local_path.as_ref().unwrap().ends_with(NEOCITIES_IGNORE))
        .try_collect()?;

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
        assert_equal(
            tree.iter().map(|e| e.info.as_ref().map(|i| i.size)),
            [None, Some(13), Some(13), None, Some(15)],
        );
        assert_equal(
            tree.iter()
                .map(|e| e.info.as_ref().map(|i| i.sha1_sum.as_str())),
            [
                None,
                Some(HELLO_SHA1),
                Some(HELLO_SHA1),
                None,
                Some(GOODBYE_SHA1),
            ],
        );
        assert_equal(
            tree.iter().map(|e| e.local_path.clone().unwrap()),
            ["empty", "hello", "hello.txt", "subdir", "subdir/goodbye"]
                .iter()
                .map(|e| root.path().canonicalize().unwrap().join(e)),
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
    fn entry_from_list_entry_file() {
        let le = list_file("a.txt", 42, "deadbeef");
        let e = Entry::try_from(&le).unwrap();
        assert_eq!(e.path, "a.txt");
        assert_eq!(e.local_path, None);
        let info = e.info.unwrap();
        assert_eq!(info.size, 42);
        assert_eq!(info.sha1_sum, "deadbeef");
    }

    #[test]
    fn entry_from_list_entry_dir() {
        let le = list_dir("subdir");
        let e = Entry::try_from(&le).unwrap();
        assert_eq!(e.path, "subdir");
        assert!(e.info.is_none());
        assert_eq!(e.local_path, None);
    }

    #[test]
    fn entry_from_list_entry_file_missing_size_errors() {
        let mut le = list_file("a.txt", 42, "deadbeef");
        le.size = None;
        assert!(Entry::try_from(&le).is_err());
    }

    #[test]
    fn entry_from_list_entry_file_missing_sha1_errors() {
        let mut le = list_file("a.txt", 42, "deadbeef");
        le.sha1_hash = None;
        assert!(Entry::try_from(&le).is_err());
    }

    #[test]
    fn entry_is_same() {
        let a = Entry::try_from(&list_file("a", 1, "hash")).unwrap();
        let b = Entry::try_from(&list_file("a", 1, "hash")).unwrap();
        let c = Entry::try_from(&list_file("a", 1, "other")).unwrap();
        let d1 = Entry::try_from(&list_dir("d")).unwrap();
        let d2 = Entry::try_from(&list_dir("d")).unwrap();
        assert!(a.is_same(&b));
        assert!(!a.is_same(&c));
        assert!(d1.is_same(&d2)); // dir vs dir: both info==None
        assert!(!a.is_same(&d1)); // file vs dir
    }

    #[test]
    fn remote_tree_sorts_by_path() {
        let unsorted = vec![
            list_file("z.txt", 1, "h1"),
            list_dir("dir"),
            list_file("a.txt", 2, "h2"),
            list_file("dir/inside", 3, "h3"),
        ];
        let tree = remote_tree(&unsorted).unwrap();
        let paths: Vec<_> = tree.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(paths, vec!["a.txt", "dir", "dir/inside", "z.txt"]);
    }
}
