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
use tempfile::TempDir;

use crate::cli::{cli, write_config};
use crate::{assert_success, deploy, write_tree};

#[test]
fn list_shows_dirs_and_sizes() {
    let site = seed_site(SeedOptions::default());
    let root = TempDir::new().unwrap();
    write_tree(
        root.path(),
        &[
            ("index.html", b"<p>home</p>"),
            ("sub/page.html", b"<p>a page</p>"),
        ],
    );
    assert_success(&deploy(&site, root.path()));

    let dir = TempDir::new().unwrap();
    let config = write_config(dir.path(), &site.username, &site.api_key, root.path());
    let out = cli(&config).arg("list").output().unwrap();
    assert_success(&out);

    let stdout = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    // Sizes come from the server: 11 and 13 bytes.
    let expected = [
        format!("Listing site {}", site.username),
        format!("{:>10}  index.html", "11 B"),
        format!("{:>10}  sub/", ""),
        format!("{:>10}  sub/page.html", "13 B"),
    ];
    assert_eq!(lines, expected, "{stdout}");
}
