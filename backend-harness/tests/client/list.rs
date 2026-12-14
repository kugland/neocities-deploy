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

use std::fmt::Write as _;

use sha1::{Digest, Sha1};

use harness::*;

#[test]
fn fresh_site_lists_default_files() {
    let site = seed_site(SeedOptions::default());
    assert_eq!(remote_paths(&site.client()), default_files());
}

#[test]
fn entries_report_directories_sizes_and_sha1() {
    let site = seed_site(SeedOptions::default());
    let client = site.client();
    let content = b"hello live\n";
    client.upload(&[("d/x.txt", content)]).unwrap();

    let entries = client.list().unwrap();
    let find = |p: &str| {
        entries
            .iter()
            .find(|e| e.path.trim_start_matches('/') == p)
            .unwrap_or_else(|| panic!("{p} not listed: {entries:?}"))
    };
    let dir = find("d");
    assert!(dir.is_directory);
    assert_eq!(dir.size, None);
    let file = find("d/x.txt");
    let sha1 = Sha1::digest(content)
        .iter()
        .fold(String::new(), |mut hex, b| {
            write!(hex, "{b:02x}").unwrap();
            hex
        });
    assert_eq!(file.size, Some(u64::try_from(content.len()).unwrap()));
    assert_eq!(file.sha1_hash.as_deref(), Some(sha1.as_str()));
}
