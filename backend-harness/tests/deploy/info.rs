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
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::assert_success;
use crate::cli::{cli, write_config};

#[test]
fn info_json_reports_free_site() {
    let site = seed_site(SeedOptions::default());
    let dir = TempDir::new().unwrap();
    let config = write_config(dir.path(), &site.username, &site.api_key, dir.path());
    let out = cli(&config).args(["info", "--json"]).output().unwrap();
    assert_success(&out);

    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    let info = &json[&site.username];
    assert_eq!(info["sitename"], site.username.as_str());
    assert_eq!(info["supporter"], false);
    assert_eq!(info["domain"], Value::Null);
    assert_eq!(info["tags"], json!([]));
    assert!(
        info["created_at"].as_str().is_some_and(|s| !s.is_empty()),
        "{json}"
    );
}
