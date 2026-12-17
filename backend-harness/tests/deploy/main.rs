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

//! Deploy tests: the built `neocities-deploy` binary against the live
//! backend. See backend-harness/README.md.

mod cli;
mod deploy;
mod info;
mod key;
mod list;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::Output;

use harness::SeedSite;
use neocities_client::response::ListEntry;
use tempfile::TempDir;

/// Writes `files` under `root`, creating parent directories.
fn write_tree(root: &Path, files: &[(&str, &[u8])]) {
    for (path, content) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
}

/// Every file and directory under `root`, relative and `/`-separated: the
/// same shape as `remote_paths`.
fn local_paths(root: &Path) -> BTreeSet<String> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeSet<String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let rel = path.strip_prefix(root).unwrap();
            out.insert(rel.to_string_lossy().replace('\\', "/"));
            if entry.file_type().unwrap().is_dir() {
                walk(root, &path, out);
            }
        }
    }
    let mut out = BTreeSet::new();
    walk(root, root, &mut out);
    out
}

/// Runs `deploy` for `site` with `root` as the local tree.
fn deploy(site: &SeedSite, root: &Path) -> Output {
    let dir = TempDir::new().unwrap();
    let config = cli::write_config(dir.path(), &site.username, &site.api_key, root);
    cli::cli(&config)
        .arg("deploy")
        .output()
        .expect("running the CLI")
}

fn assert_success(out: &Output) {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// `path → field` for every remote file.
fn remote_files<T>(site: &SeedSite, field: impl Fn(&ListEntry) -> T) -> BTreeMap<String, T> {
    let entries = site.client().list().expect("listing the site");
    entries
        .iter()
        .filter(|e| !e.is_directory)
        .map(|e| (e.path.trim_start_matches('/').to_owned(), field(e)))
        .collect()
}
