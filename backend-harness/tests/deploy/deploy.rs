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

use std::collections::BTreeSet;
use std::fs;
use std::thread::sleep;
use std::time::Duration;

use tempfile::TempDir;

use crate::stack::*;
use crate::{assert_success, deploy, local_paths, remote_files, write_tree};

#[test]
fn deploy_mirrors_tree() {
    let site = seed_site(SeedOptions::default());
    let root = TempDir::new().unwrap();
    write_tree(
        root.path(),
        &[
            ("index.html", b"<p>home</p>"),
            ("style.css", b"p { color: red }"),
            ("sub/page.html", b"<p>page</p>"),
        ],
    );
    assert_success(&deploy(&site, root.path()));

    let remote = remote_paths(&site.client());
    assert_eq!(remote, local_paths(root.path()));
    for gone in ["neocities.png", "not_found.html", "robots.txt"] {
        assert!(!remote.contains(gone), "{gone} still on the server");
    }
}

#[test]
fn redeploy_unchanged_writes_nothing() {
    let site = seed_site(SeedOptions::default());
    let root = TempDir::new().unwrap();
    write_tree(
        root.path(),
        &[
            ("index.html", b"<p>home</p>"),
            ("sub/page.html", b"<p>page</p>"),
        ],
    );
    assert_success(&deploy(&site, root.path()));
    let before = remote_files(&site, |e| e.updated_at.clone());

    // `updated_at` has one-second resolution.
    sleep(Duration::from_millis(1100));
    assert_success(&deploy(&site, root.path()));

    assert_eq!(remote_files(&site, |e| e.updated_at.clone()), before);
}

#[test]
fn redeploy_syncs_changes() {
    let site = seed_site(SeedOptions::default());
    let root = TempDir::new().unwrap();
    let r = root.path();
    write_tree(
        r,
        &[
            ("index.html", b"<p>home</p>"),
            ("a.html", b"<p>a v1</p>"),
            ("b.html", b"<p>b</p>"),
            ("old/x.html", b"<p>x</p>"),
        ],
    );
    assert_success(&deploy(&site, r));
    let sha_before = remote_files(&site, |e| e.sha1_hash.clone().unwrap_or_default());

    write_tree(
        r,
        &[("a.html", b"<p>a v2</p>"), ("new/deep/y.html", b"<p>y</p>")],
    );
    fs::remove_file(r.join("b.html")).unwrap();
    fs::remove_dir_all(r.join("old")).unwrap();
    assert_success(&deploy(&site, r));

    let remote = remote_paths(&site.client());
    assert_eq!(remote, local_paths(r));
    assert!(
        !remote.contains("old") && !remote.contains("old/x.html"),
        "{remote:?}"
    );
    let sha_after = remote_files(&site, |e| e.sha1_hash.clone().unwrap_or_default());
    assert_ne!(sha_before["a.html"], sha_after["a.html"]);
}

#[test]
fn free_site_rejected_type_is_skipped() {
    let site = seed_site(SeedOptions::default());
    let root = TempDir::new().unwrap();
    write_tree(
        root.path(),
        &[
            ("index.html", b"<p>home</p>"),
            ("style.css", b"p { color: red }"),
            NOT_HOSTABLE_ON_FREE,
        ],
    );
    let out = deploy(&site, root.path());
    assert_success(&out);

    let expected: BTreeSet<String> = ["index.html", "style.css"].map(String::from).into();
    assert_eq!(remote_paths(&site.client()), expected);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("tool.exe"), "{stderr}");
}

#[test]
fn supporter_site_hosts_that_type() {
    let site = seed_site(SeedOptions {
        supporter: true,
        ..Default::default()
    });
    let root = TempDir::new().unwrap();
    write_tree(
        root.path(),
        &[
            ("index.html", b"<p>home</p>"),
            ("style.css", b"p { color: red }"),
            NOT_HOSTABLE_ON_FREE,
        ],
    );
    assert_success(&deploy(&site, root.path()));

    let remote = remote_paths(&site.client());
    assert!(remote.contains("tool.exe"), "{remote:?}");
    assert_eq!(remote, local_paths(root.path()));
}
