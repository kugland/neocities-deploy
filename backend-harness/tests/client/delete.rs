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

use harness::*;
use neocities_client::ErrorKind;

use crate::api_kind;

#[test]
fn missing_file_is_missing_files() {
    let site = seed_site(SeedOptions::default());
    let r = site.client().delete(&["no-such-file.html"]);
    assert_eq!(api_kind(r), ErrorKind::MissingFiles);
}

#[test]
fn index_html_cannot_be_deleted() {
    let site = seed_site(SeedOptions::default());
    let client = site.client();
    assert_eq!(
        api_kind(client.delete(&["index.html"])),
        ErrorKind::CannotDeleteIndex
    );
    assert!(remote_paths(&client).contains("index.html"));
}

#[test]
fn directory_is_deleted_recursively() {
    let site = seed_site(SeedOptions::default());
    let client = site.client();
    client
        .upload(&[("dir/a.html", b"<p>a</p>"), ("dir/b/c.html", b"<p>c</p>")])
        .unwrap();
    client.delete(&["dir"]).unwrap();
    let left = remote_paths(&client);
    assert!(
        !left.iter().any(|p| p == "dir" || p.starts_with("dir/")),
        "{left:?}"
    );
}

#[test]
fn empty_list_is_missing_filenames() {
    let site = seed_site(SeedOptions::default());
    assert_eq!(
        api_kind(site.client().delete(&[])),
        ErrorKind::MissingFilenames
    );
}

#[test]
fn site_root_cannot_be_deleted() {
    let site = seed_site(SeedOptions::default());
    assert_eq!(
        api_kind(site.client().delete(&["/"])),
        ErrorKind::CannotDeleteSiteDirectory
    );
}

#[test]
fn parent_traversal_is_bad_filename() {
    let site = seed_site(SeedOptions::default());
    assert_eq!(
        api_kind(site.client().delete(&["../index.html"])),
        ErrorKind::BadFilename
    );
}
