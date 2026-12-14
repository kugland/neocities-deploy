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

#[test]
fn test_list_multi_site() {
    let mut server = Server::new();
    let mock = server
        .mock("GET", "/list")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(
            json!({
                "result": "success",
                "files": [{
                    "path": "x.html",
                    "is_directory": false,
                    "size": 10,
                    "created_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                    "updated_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                    "sha1_hash": "0000000000000000000000000000000000000000"
                }]
            })
            .to_string(),
        )
        .expect(2)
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
    cmd.assert()
        .success()
        .stdout(contains("Listing site alpha.com"))
        .stdout(contains("Listing site beta.com"));

    mock.assert();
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
fn test_list_rejects_invalid_api_url() {
    let config = common::config_file("apikey", "/path/to/lorem");
    let mut cmd = common::command();
    cmd.arg("--api-url")
        .arg("ftp://example.com")
        .arg("list")
        .arg("--config")
        .arg(config.path());
    cmd.assert().failure().stderr(contains(
        "invalid value 'ftp://example.com' for '--api-url <URL>'",
    ));
}
