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

use crate::cli::SiteConfig;

#[test]
fn key_swaps_password_for_api_key() {
    let site = seed_site(SeedOptions::default());
    let config = SiteConfig::password(&site);

    crate::assert_success(&config.run(&["key"]));
    let saved = fs::read_to_string(config.path()).unwrap();
    assert!(!saved.contains(&site.password), "{saved}");
    let parsed: toml::Table = toml::from_str(&saved).unwrap();
    assert_eq!(
        parsed["site"][&site.username]["auth"].as_str(),
        Some(site.api_key.as_str()),
        "{saved}"
    );

    // The saved key works.
    let json = config.run_json(&["list", "--json"]);
    let listed = json[&site.username].as_array().unwrap();
    assert!(listed.iter().any(|e| e["path"] == "index.html"), "{json}");
}

#[test]
fn key_on_stale_site_leaves_config() {
    // A stale site refuses password auth without counting a failed password.
    let site = seed_site(SeedOptions {
        stale: true,
        ..Default::default()
    });
    let config = SiteConfig::password(&site);
    let before = fs::read(config.path()).unwrap();

    let out = config.run(&["key"]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("invalid_auth"), "{stderr}");
    assert_eq!(fs::read(config.path()).unwrap(), before);
}
