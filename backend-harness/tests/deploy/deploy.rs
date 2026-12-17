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

use harness::*;
use tempfile::TempDir;

use crate::cli::{cli, write_config};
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
    // Equality also means upstream's default files were deleted.
    assert_eq!(remote, local_paths(root.path()));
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

    write_tree(
        r,
        &[("a.html", b"<p>a v2</p>"), ("new/deep/y.html", b"<p>y</p>")],
    );
    fs::remove_file(r.join("b.html")).unwrap();
    fs::remove_dir_all(r.join("old")).unwrap();
    assert_success(&deploy(&site, r));

    let remote = remote_paths(&site.client());
    assert_eq!(remote, local_paths(r));
    let sha = remote_files(&site, |e| e.sha1_hash.clone());
    assert_eq!(sha["a.html"], Some(sha1_hex(b"<p>a v2</p>")));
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
    // `Action: upload tool.exe` is logged either way; only this line shows
    // the server refused it.
    assert!(stderr.contains(r#"Server rejected "tool.exe""#), "{stderr}");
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

#[test]
fn deploy_without_index_keeps_remote_index() {
    let site = seed_site(SeedOptions::default());
    let root = TempDir::new().unwrap();
    write_tree(root.path(), &[("page.html", b"<p>page</p>")]);
    let out = deploy(&site, root.path());
    assert_success(&out);

    // The default files that sort after `index.html` are gone too, so
    // keeping it didn't stop the deploy.
    let expected: BTreeSet<String> = ["index.html", "page.html"].map(String::from).into();
    assert_eq!(remote_paths(&site.client()), expected);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Not deleting \"index.html\""), "{stderr}");
}

#[test]
fn local_file_replaces_remote_dir() {
    let site = seed_site(SeedOptions::default());
    let root = TempDir::new().unwrap();
    let r = root.path();
    write_tree(
        r,
        &[("index.html", b"<p>home</p>"), ("x/a.html", b"<p>a</p>")],
    );
    assert_success(&deploy(&site, r));

    fs::remove_dir_all(r.join("x")).unwrap();
    write_tree(r, &[("x", b"now a file")]);
    assert_success(&deploy(&site, r));

    assert_eq!(remote_paths(&site.client()), local_paths(r));
    let sha = remote_files(&site, |e| e.sha1_hash.clone());
    assert_eq!(sha["x"], Some(sha1_hex(b"now a file")));
}

#[test]
fn local_dir_replaces_remote_file() {
    let site = seed_site(SeedOptions::default());
    let root = TempDir::new().unwrap();
    let r = root.path();
    write_tree(r, &[("index.html", b"<p>home</p>"), ("x", b"a file")]);
    assert_success(&deploy(&site, r));

    fs::remove_file(r.join("x")).unwrap();
    write_tree(r, &[("x/a.html", b"<p>a</p>")]);
    assert_success(&deploy(&site, r));

    assert_eq!(remote_paths(&site.client()), local_paths(r));
}

#[test]
fn deleting_dir_skips_children_sorted_after_siblings() {
    let site = seed_site(SeedOptions::default());
    let root = TempDir::new().unwrap();
    let r = root.path();
    // `-` and `.` sort before `/`, so `a-b.html` and `a.d/…` come between
    // `a` and `a/…` in the listing.
    write_tree(
        r,
        &[
            ("index.html", b"<p>home</p>"),
            ("a/c.html", b"<p>c</p>"),
            ("a/d/e.html", b"<p>e</p>"),
            ("a-b.html", b"<p>b</p>"),
            ("a.d/x.html", b"<p>x</p>"),
        ],
    );
    assert_success(&deploy(&site, r));

    for gone in ["a", "a-b.html", "a.d"] {
        let path = r.join(gone);
        if path.is_dir() {
            fs::remove_dir_all(path).unwrap();
        } else {
            fs::remove_file(path).unwrap();
        }
    }
    assert_success(&deploy(&site, r));

    let expected: BTreeSet<String> = ["index.html"].map(String::from).into();
    assert_eq!(remote_paths(&site.client()), expected);
}

#[test]
fn awkward_names_round_trip() {
    let site = seed_site(SeedOptions::default());
    let root = TempDir::new().unwrap();
    let r = root.path();
    write_tree(
        r,
        &[
            ("index.html", b"<p>home</p>"),
            ("sub dir/na\u{ef}ve file.html", b"<p>spaces</p>"),
            ("q\"uote.html", b"<p>quote</p>"),
        ],
    );
    assert_success(&deploy(&site, r));
    assert_eq!(remote_paths(&site.client()), local_paths(r));
    let before = remote_files(&site, |e| e.updated_at.clone());

    // `updated_at` has one-second resolution.
    sleep(Duration::from_millis(1100));
    assert_success(&deploy(&site, r));

    assert_eq!(remote_files(&site, |e| e.updated_at.clone()), before);
}

#[test]
fn ignored_paths_are_not_uploaded() {
    let site = seed_site(SeedOptions::default());
    let root = TempDir::new().unwrap();
    write_tree(
        root.path(),
        &[
            ("index.html", b"<p>home</p>"),
            (".git/config", b"[core]"),
            (".env", b"SECRET=1"),
            (".env.local", b"SECRET=2"),
            (".neocitiesignore", b"notes.txt\n"),
            ("notes.txt", b"private"),
        ],
    );
    let out = deploy(&site, root.path());
    assert_success(&out);

    let expected: BTreeSet<String> = ["index.html"].map(String::from).into();
    assert_eq!(remote_paths(&site.client()), expected);
    // Absent because they were never sent, not because the server refused.
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!stderr.contains("Server rejected"), "{stderr}");
}

#[test]
fn deploy_with_bad_api_key_fails() {
    let site = seed_site(SeedOptions::default());
    let root = TempDir::new().unwrap();
    write_tree(root.path(), &[("index.html", b"<p>home</p>")]);
    let dir = TempDir::new().unwrap();
    let config = write_config(dir.path(), &site.username, "not-a-real-key", root.path());

    let out = cli(&config).arg("deploy").output().unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("invalid_auth"), "{stderr}");
    assert_eq!(remote_paths(&site.client()), default_files());
}
