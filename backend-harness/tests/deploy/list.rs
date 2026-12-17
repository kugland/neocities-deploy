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
use serde_json::Value;
use tempfile::TempDir;

use crate::cli::{cli, write_config};
use crate::{assert_success, deploy, write_tree};

#[test]
fn list_json_reports_dirs_sizes_and_sha1() {
    let site = seed_site(SeedOptions::default());
    let root = TempDir::new().unwrap();
    let content = b"<p>a page</p>";
    write_tree(
        root.path(),
        &[("index.html", b"<p>home</p>"), ("sub/page.html", content)],
    );
    assert_success(&deploy(&site, root.path()));

    let dir = TempDir::new().unwrap();
    let config = write_config(dir.path(), &site.username, &site.api_key, root.path());
    let out = cli(&config).args(["list", "--json"]).output().unwrap();
    assert_success(&out);

    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    let entries = json[&site.username].as_array().unwrap();
    let paths: Vec<_> = entries
        .iter()
        .map(|e| e["path"].as_str().unwrap().trim_start_matches('/'))
        .collect();
    assert_eq!(paths, ["index.html", "sub", "sub/page.html"], "{json}");

    // Sizes and hashes come from the server.
    assert_eq!(entries[0]["is_directory"], false);
    assert_eq!(entries[0]["size"], 11);
    assert_eq!(entries[1]["is_directory"], true);
    assert_eq!(entries[1]["size"], Value::Null);
    assert_eq!(entries[2]["is_directory"], false);
    assert_eq!(entries[2]["size"], content.len());
    assert_eq!(entries[2]["sha1_hash"], sha1_hex(content));
}
