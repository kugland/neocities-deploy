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
use predicates::str::{contains, starts_with};
use serde_json::json;

mod common;

#[test]
fn test_list() {
    let mut server = Server::new();

    let mock = server
        .mock("GET", "/list")
        .match_header("Accept", "application/json")
        .match_header("Accept-Charset", "utf-8")
        .match_header("Authorization", "Basic dXNlcm5hbWU6cGFzc3dvcmQ=")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(
            json!({
                "result": "success",
                "files": [{
                    "path": "index.html",
                    "is_directory": false,
                    "size": 1023,
                    "created_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                    "updated_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                    "sha1_hash": "c8aac06f343c962a24a7eb111aad739ff48b7fb1"
                }, {
                    "path": "not_found.html",
                    "is_directory": false,
                    "size": 271,
                    "created_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                    "updated_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                    "sha1_hash": "cfdf0bda2557c322be78302da23c32fec72ffc0b"
                }, {
                    "path": "images",
                    "is_directory": true,
                    "created_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                    "updated_at": "Sat, 13 Feb 2016 03:04:00 -0000"
                }, {
                    "path": "images/cat.png",
                    "is_directory": false,
                    "size": 16793,
                    "created_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                    "updated_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                    "sha1_hash": "41fe08fc0dd44e79f799d03ece903e62be25dc7d"
                }]
            })
            .to_string(),
        )
        .create();

    let mut cmd = common::command();
    let config = common::config_file("username:password", "/path/to/lorem");

    cmd.arg("--api-url")
        .arg(server.url())
        .arg("-v")
        .arg("list")
        .arg("--config")
        .arg(config.path());
    cmd.assert()
        .success()
        .stdout(starts_with("Listing site lorem.com"))
        .stdout(contains("          images/"))
        .stdout(contains("16.4 KiB  images/cat.png"))
        .stdout(contains("  1023 B  index.html"))
        .stdout(contains("   271 B  not_found.html"));

    mock.assert();
}

#[test]
fn test_list_api_error_propagates() {
    let mut server = Server::new();
    let mock = server
        .mock("GET", "/list")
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

    let mut cmd = common::command();
    let config = common::config_file("username:password", "/path/to/lorem");

    cmd.arg("--api-url")
        .arg(server.url())
        .arg("list")
        .arg("--config")
        .arg(config.path());
    cmd.assert().failure().stderr(contains("bad credentials"));

    mock.assert();
}

#[test]
fn test_list_ignore_errors_succeeds() {
    let mut server = Server::new();
    let mock = server
        .mock("GET", "/list")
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

    let mut cmd = common::command();
    let config = common::config_file("username:password", "/path/to/lorem");

    cmd.arg("--api-url")
        .arg(server.url())
        .arg("--ignore-errors")
        .arg("list")
        .arg("--config")
        .arg(config.path());
    cmd.assert().success();

    mock.assert();
}

/// A `/list` response with a single file at `path`.
fn single_file_list(path: &str) -> String {
    json!({
        "result": "success",
        "files": [{
            "path": path,
            "is_directory": false,
            "size": 10,
            "created_at": "Sat, 13 Feb 2016 03:04:00 -0000",
            "updated_at": "Sat, 13 Feb 2016 03:04:00 -0000",
            "sha1_hash": "0000000000000000000000000000000000000000"
        }]
    })
    .to_string()
}

#[test]
fn test_list_multi_site_uses_each_sites_credentials() {
    // Each site must be listed with its own key; using another site's would
    // list (or, for deploy, overwrite) the wrong site.
    let mut server = Server::new();
    let alpha = server
        .mock("GET", "/list")
        .match_header("Authorization", "Bearer k1")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(single_file_list("alpha.html"))
        .expect(1)
        .create();
    let beta = server
        .mock("GET", "/list")
        .match_header("Authorization", "Bearer k2")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(single_file_list("beta.html"))
        .expect(1)
        .create();

    let mut cmd = common::command();
    let p1 = std::path::Path::new("/path/to/a");
    let p2 = std::path::Path::new("/path/to/b");
    let config = common::config_file_multi(&[("alpha.com", "k1", p1), ("beta.com", "k2", p2)]);

    cmd.arg("--api-url")
        .arg(server.url())
        .arg("list")
        .arg("--config")
        .arg(config.path());
    cmd.assert().success().stdout(
        "Listing site alpha.com\n      10 B  alpha.html\n\
         Listing site beta.com\n      10 B  beta.html\n",
    );

    alpha.assert();
    beta.assert();
}

#[test]
fn test_list_rejects_plain_http_api_url_off_loopback() {
    // Rejected while parsing arguments, before any request is made;
    // --ignore-errors can't bypass it.
    let config = common::config_file("apikey", "/path/to/lorem");
    let mut cmd = common::command();
    cmd.arg("--api-url")
        .arg("http://neocities.invalid/api")
        .arg("--ignore-errors")
        .arg("list")
        .arg("--config")
        .arg(config.path());
    cmd.assert().failure().stdout("").stderr(contains(
        "invalid value 'http://neocities.invalid/api' for '--api-url <URL>'",
    ));
}

#[test]
fn test_list_json_keys_entries_by_site() {
    let mut server = Server::new();
    let alpha = server
        .mock("GET", "/list")
        .match_header("Authorization", "Bearer k1")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(single_file_list("alpha.html"))
        .create();
    let beta = server
        .mock("GET", "/list")
        .match_header("Authorization", "Bearer k2")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(single_file_list("beta.html"))
        .create();

    let p = std::path::Path::new("/path/to/site");
    let config = common::config_file_multi(&[("alpha.com", "k1", p), ("beta.com", "k2", p)]);
    let mut cmd = common::command();
    cmd.arg("--api-url")
        .arg(server.url())
        .arg("list")
        .arg("--json")
        .arg("--config")
        .arg(config.path());
    let out = cmd.assert().success();

    let entry = |path: &str| {
        json!({
            "path": path,
            "is_directory": false,
            "created_at": "Sat, 13 Feb 2016 03:04:00 -0000",
            "updated_at": "Sat, 13 Feb 2016 03:04:00 -0000",
            "size": 10,
            "sha1_hash": "0000000000000000000000000000000000000000"
        })
    };
    let stdout: serde_json::Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    assert_eq!(
        stdout,
        json!({
            "alpha.com": [entry("alpha.html")],
            "beta.com": [entry("beta.html")]
        })
    );

    alpha.assert();
    beta.assert();
}

#[test]
fn test_list_json_skips_failed_site_with_ignore_errors() {
    // stdout must stay one valid JSON object even when a site fails.
    let mut server = Server::new();
    let alpha = server
        .mock("GET", "/list")
        .match_header("Authorization", "Bearer k1")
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
    let beta = server
        .mock("GET", "/list")
        .match_header("Authorization", "Bearer k2")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(single_file_list("beta.html"))
        .create();

    let p = std::path::Path::new("/path/to/site");
    let config = common::config_file_multi(&[("alpha.com", "k1", p), ("beta.com", "k2", p)]);
    let mut cmd = common::command();
    cmd.arg("--api-url")
        .arg(server.url())
        .arg("--ignore-errors")
        .arg("list")
        .arg("--json")
        .arg("--config")
        .arg(config.path());
    let out = cmd.assert().success().stderr(contains("bad credentials"));

    let stdout: serde_json::Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    let sites: Vec<_> = stdout.as_object().unwrap().keys().collect();
    assert_eq!(sites, ["beta.com"]);

    alpha.assert();
    beta.assert();
}

/// A config file whose first site, `bad.com`, has a proxy that can't be
/// used, and whose second, `good.com`, has none.
fn bad_proxy_config() -> tempfile::NamedTempFile {
    let config = common::config_file_multi(&[
        ("bad.com", "k1", std::path::Path::new("/path/to/bad")),
        ("good.com", "k2", std::path::Path::new("/path/to/good")),
    ]);
    let text = std::fs::read_to_string(config.path()).unwrap();
    let text = text.replacen(
        "path = \"/path/to/bad\"\n",
        "path = \"/path/to/bad\"\nproxy = \"not a valid proxy\"\n",
        1,
    );
    std::fs::write(config.path(), text).unwrap();
    config
}

#[test]
fn test_list_ignore_errors_skips_site_with_invalid_proxy() {
    // `-i` covers failures to build a site's client too.
    let mut server = Server::new();
    let good = server
        .mock("GET", "/list")
        .match_header("Authorization", "Bearer k2")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(single_file_list("good.html"))
        .create();

    let config = bad_proxy_config();
    let mut cmd = common::command();
    cmd.arg("--api-url")
        .arg(server.url())
        .arg("--ignore-errors")
        .arg("list")
        .arg("--config")
        .arg(config.path());
    cmd.assert()
        .success()
        .stdout("Listing site good.com\n      10 B  good.html\n");

    good.assert();
}

#[test]
fn test_list_without_ignore_errors_stops_at_site_with_invalid_proxy() {
    let mut server = Server::new();
    let any = server.mock("GET", "/list").expect(0).create();

    let config = bad_proxy_config();
    let mut cmd = common::command();
    cmd.arg("--api-url")
        .arg(server.url())
        .arg("list")
        .arg("--config")
        .arg(config.path());
    cmd.assert().failure().stdout("");

    any.assert();
}

#[test]
fn test_list_no_sites() {
    let f = tempfile::NamedTempFile::new().unwrap();
    let mut cmd = common::command();
    cmd.arg("list").arg("--config").arg(f.path());
    cmd.assert()
        .success()
        .stdout("")
        .stderr(contains("No sites to list."));
}

#[test]
fn test_list_json_no_sites_prints_an_empty_object() {
    let f = tempfile::NamedTempFile::new().unwrap();
    let mut cmd = common::command();
    cmd.arg("list").arg("--json").arg("--config").arg(f.path());
    cmd.assert()
        .success()
        .stdout("{}\n")
        .stderr(contains("No sites to list."));
}

#[test]
fn test_list_warns_about_deprecated_free_account_key() {
    let mut server = Server::new();
    let _list = server
        .mock("GET", "/list")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(single_file_list("a.html"))
        .create();

    let config = common::config_file("apikey", "/path/to/lorem");
    let text = std::fs::read_to_string(config.path()).unwrap();
    std::fs::write(config.path(), format!("{text}free_account = true\n")).unwrap();

    let mut cmd = common::command();
    cmd.arg("--api-url")
        .arg(server.url())
        .arg("list")
        .arg("--config")
        .arg(config.path());
    cmd.assert().success().stderr(contains(
        "Site lorem.com: `free_account` is deprecated and ignored",
    ));
}
