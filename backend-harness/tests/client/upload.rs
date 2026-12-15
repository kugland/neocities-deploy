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
fn mixed_batch_is_rejected_whole() {
    let site = seed_site(SeedOptions::default());
    let client = site.client();
    let r = client.upload(&[("ok.html", b"<p>ok</p>"), NOT_HOSTABLE_ON_FREE]);
    assert_eq!(api_kind(r), ErrorKind::InvalidFileType);
    assert_eq!(remote_paths(&client), default_files());
}

#[test]
fn empty_batch_is_missing_files() {
    let site = seed_site(SeedOptions::default());
    assert_eq!(api_kind(site.client().upload(&[])), ErrorKind::MissingFiles);
}

#[test]
fn path_with_double_quote_round_trips() {
    let site = seed_site(SeedOptions::default());
    let client = site.client();
    client.upload(&[(r#"say "hi".txt"#, b"hi")]).unwrap();
    assert!(remote_paths(&client).contains(r#"say "hi".txt"#));
}

#[test]
fn parent_traversal_is_invalid_filename() {
    let site = seed_site(SeedOptions::default());
    let r = site.client().upload(&[("../escape.html", b"<p>x</p>")]);
    assert_eq!(api_kind(r), ErrorKind::InvalidFilename);
}

#[test]
fn file_over_directory_is_directory_exists() {
    let site = seed_site(SeedOptions::default());
    let client = site.client();
    client.upload(&[("d/x.html", b"<p>x</p>")]).unwrap();
    assert_eq!(
        api_kind(client.upload(&[("d", b"text")])),
        ErrorKind::DirectoryExists
    );
}

/// Upstream's `SiteFile::FILE_PATH_CHARACTER_LIMIT` is 1200.
#[test]
fn overlong_path_is_file_path_too_long() {
    let site = seed_site(SeedOptions::default());
    let path = format!("{}/x.txt", ["d"; 600].join("/"));
    assert_eq!(
        api_kind(site.client().upload(&[(&path, b"x")])),
        ErrorKind::FilePathTooLong
    );
}

/// Upstream's `SiteFile::FILE_NAME_CHARACTER_LIMIT` is 200.
#[test]
fn overlong_name_is_file_name_too_long() {
    let site = seed_site(SeedOptions::default());
    let name = format!("{}.txt", "n".repeat(200));
    assert_eq!(
        api_kind(site.client().upload(&[(&name, b"x")])),
        ErrorKind::FileNameTooLong
    );
}

#[test]
fn supporter_site_hosts_types_free_sites_cannot() {
    let site = seed_site(SeedOptions {
        supporter: true,
        ..Default::default()
    });
    let client = site.client();
    client.upload(&[NOT_HOSTABLE_ON_FREE]).unwrap();
    assert!(remote_paths(&client).contains(NOT_HOSTABLE_ON_FREE.0));
}
