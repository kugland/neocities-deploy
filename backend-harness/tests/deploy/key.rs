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

use std::fs;

use harness::*;
use serde_json::Value;
use tempfile::TempDir;

use crate::assert_success;
use crate::cli::{cli, write_config};

#[test]
fn key_swaps_password_for_api_key() {
    let site = seed_site(SeedOptions::default());
    let dir = TempDir::new().unwrap();
    let credentials = format!("{}:{}", site.username, site.password);
    let config = write_config(dir.path(), &site.username, &credentials, dir.path());

    assert_success(&cli(&config).arg("key").output().unwrap());
    let saved = fs::read_to_string(&config).unwrap();
    assert!(!saved.contains(&site.password), "{saved}");
    let parsed: toml::Table = toml::from_str(&saved).unwrap();
    assert_eq!(
        parsed["site"][&site.username]["auth"].as_str(),
        Some(site.api_key.as_str()),
        "{saved}"
    );

    let list = cli(&config).args(["list", "--json"]).output().unwrap();
    assert_success(&list);
    let json: Value = serde_json::from_slice(&list.stdout).unwrap();
    let listed = json[&site.username]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["path"].as_str().unwrap().trim_start_matches('/') == "index.html");
    assert!(listed, "{json}");
}

#[test]
fn key_on_stale_site_leaves_config() {
    // A stale site refuses password auth without counting a failed password.
    let site = seed_site(SeedOptions {
        stale: true,
        ..Default::default()
    });
    let dir = TempDir::new().unwrap();
    let credentials = format!("{}:{}", site.username, site.password);
    let config = write_config(dir.path(), &site.username, &credentials, dir.path());
    let before = fs::read(&config).unwrap();

    let out = cli(&config).arg("key").output().unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("invalid_auth"), "{stderr}");
    assert_eq!(fs::read(&config).unwrap(), before);
}
