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

use mockito::Server;
use predicates::str::contains;
use serde_json::{Value, json};

mod common;

fn info_body(sitename: &str) -> String {
    json!({
        "result": "success",
        "info": {
            "sitename": sitename,
            "views": 1234,
            "hits": 5678,
            "created_at": "Sat, 13 Feb 2016 03:04:00 -0000",
            "last_updated": null,
            "domain": "example.com",
            "supporter": true,
            "tags": ["art", "music"]
        }
    })
    .to_string()
}

#[test]
fn test_info() {
    let mut server = Server::new();
    let mock = server
        .mock("GET", "/info")
        .match_header("Authorization", "Bearer k1")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(info_body("lorem"))
        .create();

    let config = common::config_file("k1", "/path/to/lorem");
    let mut cmd = common::command();
    cmd.arg("--api-url")
        .arg(server.url())
        .arg("info")
        .arg("--config")
        .arg(config.path());
    cmd.assert().success().stdout(
        "Info for site lorem.com\n\
         \x20 Site name:    lorem\n\
         \x20 Views:        1234\n\
         \x20 Hits:         5678\n\
         \x20 Created:      Sat, 13 Feb 2016 03:04:00 -0000\n\
         \x20 Last updated: none\n\
         \x20 Domain:       example.com\n\
         \x20 Supporter:    yes\n\
         \x20 Tags:         art, music\n",
    );

    mock.assert();
}

#[test]
fn test_info_json_skips_failed_site_with_ignore_errors() {
    // stdout must stay one valid JSON object even when a site fails, so
    // it can be piped into jq.
    let mut server = Server::new();
    let alpha = server
        .mock("GET", "/info")
        .match_header("Authorization", "Bearer k1")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(info_body("alpha"))
        .create();
    let beta = server
        .mock("GET", "/info")
        .match_header("Authorization", "Bearer k2")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(
            json!({
                "result": "error",
                "error_type": "invalid_auth",
                "message": "bad credentials"
            })
            .to_string(),
        )
        .create();

    let p = std::path::Path::new("/path/to/site");
    let config = common::config_file_multi(&[("alpha.com", "k1", p), ("beta.com", "k2", p)]);
    let mut cmd = common::command();
    cmd.arg("--api-url")
        .arg(server.url())
        .arg("--ignore-errors")
        .arg("info")
        .arg("--json")
        .arg("--config")
        .arg(config.path());
    let out = cmd.assert().success().stderr(contains("bad credentials"));

    let stdout: Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    assert_eq!(
        stdout,
        json!({
            "alpha.com": {
                "sitename": "alpha",
                "views": 1234,
                "hits": 5678,
                "created_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                "last_updated": null,
                "domain": "example.com",
                "supporter": true,
                "tags": ["art", "music"]
            }
        })
    );

    alpha.assert();
    beta.assert();
}
