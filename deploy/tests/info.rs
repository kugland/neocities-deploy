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

use common::{Api, Config, Reply, TIMESTAMP, two_sites};
use predicates::str::contains;
use serde_json::{Value, json};

mod common;

/// The info of a supporter site that has every optional field filled in.
fn full_info(sitename: &str) -> Value {
    json!({
        "sitename": sitename,
        "views": 1234,
        "hits": 5678,
        "created_at": TIMESTAMP,
        "last_updated": null,
        "domain": "example.com",
        "supporter": true,
        "tags": ["art", "music"]
    })
}

/// The info of a free site that has every optional field empty.
fn bare_info(sitename: &str) -> Value {
    json!({
        "sitename": sitename,
        "views": 0,
        "hits": 0,
        "created_at": TIMESTAMP,
        "last_updated": "Sun, 14 Feb 2016 03:04:00 -0000",
        "domain": null,
        "supporter": false,
        "tags": []
    })
}

/// An `/info` response with `info`.
fn info_body(info: &Value) -> Value {
    json!({ "result": "success", "info": info })
}

#[test]
fn test_info() {
    let mut api = Api::new();
    let alpha = api
        .mock("GET", "/info")
        .match_header("Authorization", "Bearer k1")
        .json(&info_body(&full_info("alpha")))
        .create();
    let beta = api
        .mock("GET", "/info")
        .match_header("Authorization", "Bearer k2")
        .json(&info_body(&bare_info("beta")))
        .create();

    api.run(two_sites(), &["info"]).success().stdout(
        "Info for site alpha.com\n\
         \x20 Site name:    alpha\n\
         \x20 Views:        1234\n\
         \x20 Hits:         5678\n\
         \x20 Created:      Sat, 13 Feb 2016 03:04:00 -0000\n\
         \x20 Last updated: none\n\
         \x20 Domain:       example.com\n\
         \x20 Supporter:    yes\n\
         \x20 Tags:         art, music\n\
         Info for site beta.com\n\
         \x20 Site name:    beta\n\
         \x20 Views:        0\n\
         \x20 Hits:         0\n\
         \x20 Created:      Sat, 13 Feb 2016 03:04:00 -0000\n\
         \x20 Last updated: Sun, 14 Feb 2016 03:04:00 -0000\n\
         \x20 Domain:       none\n\
         \x20 Supporter:    no\n\
         \x20 Tags:         none\n",
    );

    alpha.assert();
    beta.assert();
}

#[test]
fn test_info_json_api_error_propagates() {
    // Without --ignore-errors a failure aborts the command, and no partial
    // JSON reaches stdout.
    let mut api = Api::new();
    let mock = api
        .mock("GET", "/info")
        .api_error("invalid_auth", "bad credentials")
        .create();

    let config = Config::new()
        .site("lorem.com", "k1", "/path/to/lorem")
        .write();
    api.run(&config, &["info", "--json"])
        .failure()
        .stdout("")
        .stderr(contains("bad credentials"));

    mock.assert();
}

#[test]
fn test_info_json_skips_failed_site_with_ignore_errors() {
    // stdout must stay one valid JSON object even when a site fails, so
    // it can be piped into jq.
    let mut api = Api::new();
    let alpha = api
        .mock("GET", "/info")
        .match_header("Authorization", "Bearer k1")
        .json(&info_body(&full_info("alpha")))
        .create();
    let beta = api
        .mock("GET", "/info")
        .match_header("Authorization", "Bearer k2")
        .api_error("invalid_auth", "bad credentials")
        .create();

    let out = api
        .run(two_sites(), &["--ignore-errors", "info", "--json"])
        .success()
        .stderr(contains("bad credentials"));

    let stdout: Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    assert_eq!(stdout, json!({ "alpha.com": full_info("alpha") }));

    alpha.assert();
    beta.assert();
}

#[test]
fn test_info_no_sites() {
    let f = tempfile::NamedTempFile::new().unwrap();
    let mut cmd = common::command();
    cmd.arg("info").arg("--config").arg(f.path());
    cmd.assert()
        .success()
        .stdout("")
        .stderr(contains("No sites to show information about."));
}
