//  This file is part of the source code for neocities-client, a Rust      //
//  library for interacting with the https://neocities.org/ API.           //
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

//! The client's endpoints against a mock server: what each request carries
//! and how each response is read.

use indoc::indoc;
use mockito::{Matcher, Mock, Server};
use neocities_client::response::{Info, ListEntry};
use neocities_client::ureq::Agent;
use neocities_client::{Auth, Client, Error, ErrorKind};
use serde_json::{Value, json};

/// A client for `server`, authenticated as `username:password`.
fn client(server: &Server) -> Client {
    Client::new(Auth::from("username:password")).with_base_url(server.url())
}

/// A mock for `method path` that requires the headers every API request
/// carries.
fn api_mock(server: &mut Server, method: &str, path: &str) -> Mock {
    server
        .mock(method, path)
        .match_header("Accept", "application/json")
        .match_header("Accept-Charset", "utf-8")
        .match_header("Authorization", "Basic dXNlcm5hbWU6cGFzc3dvcmQ=")
}

/// Make `mock` answer with `status` and `body` as JSON.
fn reply(mock: Mock, status: usize, body: &Value) -> Mock {
    mock.with_status(status)
        .with_header("Content-Type", "application/json")
        .with_body(body.to_string())
}

#[test]
fn delete() {
    let mut server = Server::new();
    let mock = api_mock(&mut server, "POST", "/delete").match_body(Matcher::UrlEncoded(
        "filenames[]".to_owned(),
        "hello.txt".to_owned(),
    ));
    let mock = reply(
        mock,
        200,
        &json!({ "result": "success", "message": "file(s) have been deleted" }),
    )
    .create();
    client(&server).delete(&["hello.txt"]).unwrap();
    mock.assert();
}

#[test]
fn delete_error() {
    let mut server = Server::new();
    let mock = reply(
        api_mock(&mut server, "POST", "/delete"),
        200,
        &json!({
            "result": "error",
            "error_type": "missing_files",
            "message": "hello.txt was not found on your site, canceled deleting"
        }),
    )
    .create();
    let err = client(&server).delete(&["hello.txt"]).unwrap_err();
    mock.assert();
    assert!(
        matches!(
            &err,
            Error::Api {
                kind: ErrorKind::MissingFiles,
                message,
            } if message == "hello.txt was not found on your site, canceled deleting"
        ),
        "{err:?}"
    );
}

#[test]
#[allow(deprecated)] // `latest_ipfs_hash`
fn info() {
    let mut server = Server::new();
    let mock = api_mock(&mut server, "GET", "/info");
    let mock = reply(
        mock,
        200,
        &json!({
            "result": "success",
            "info": {
                "sitename": "youpi",
                "views": 235_684,
                "hits": 1_487_423,
                "created_at": "Sat, 29 Jun 2013 10:11:38 -0000",
                "last_updated": "Fri, 01 Dec 2017 18:47:51 -0000",
                "domain": null,
                "supporter": true,
                "tags": ["anime", "music", "videogames", "personal", "art"]
            }
        }),
    )
    .create();
    let info = client(&server).info().unwrap();
    mock.assert();
    assert_eq!(
        info,
        Info {
            sitename: "youpi".to_owned(),
            views: 235_684,
            hits: 1_487_423,
            created_at: "Sat, 29 Jun 2013 10:11:38 -0000".to_owned(),
            last_updated: Some("Fri, 01 Dec 2017 18:47:51 -0000".to_owned()),
            domain: None,
            supporter: true,
            tags: ["anime", "music", "videogames", "personal", "art"]
                .map(str::to_owned)
                .to_vec(),
            latest_ipfs_hash: None,
        }
    );
}

#[test]
fn key() {
    let mut server = Server::new();
    let mock = api_mock(&mut server, "GET", "/key");
    let mock = reply(
        mock,
        200,
        &json!({ "result": "success", "api_key": "c6275ca833ac06c83926ccb00dff4c82" }),
    )
    .create();
    let key = client(&server).key().unwrap();
    mock.assert();
    assert_eq!(key, "c6275ca833ac06c83926ccb00dff4c82");
}

#[test]
fn key_error() {
    let mut server = Server::new();
    let mock = reply(
        api_mock(&mut server, "GET", "/key"),
        200,
        &json!({
            "result": "error",
            "error_type": "invalid_auth",
            "message": "invalid credentials - please check your username and password (or your api key)"
        }),
    )
    .create();
    let err = client(&server).key().unwrap_err();
    mock.assert();
    assert!(
        matches!(
            &err,
            Error::Api {
                kind: ErrorKind::InvalidAuth,
                ..
            }
        ),
        "{err:?}"
    );
}

#[test]
fn list() {
    const DATE: &str = "Sat, 13 Feb 2016 03:04:00 -0000";
    let mut server = Server::new();
    let mock = api_mock(&mut server, "GET", "/list");
    let mock = reply(
        mock,
        200,
        &json!({
            "result": "success",
            "files": [{
                "path": "index.html",
                "is_directory": false,
                "size": 1023,
                "created_at": DATE,
                "updated_at": DATE,
                "sha1_hash": "c8aac06f343c962a24a7eb111aad739ff48b7fb1"
            }, {
                "path": "images",
                "is_directory": true,
                "created_at": DATE,
                "updated_at": DATE
            }, {
                "path": "images/cat.png",
                "is_directory": false,
                "size": 16793,
                "created_at": DATE,
                "updated_at": DATE,
                "sha1_hash": "41fe08fc0dd44e79f799d03ece903e62be25dc7d"
            }]
        }),
    )
    .create();
    let list = client(&server).list().unwrap();
    mock.assert();
    let file = |path: &str, size, sha1_hash: &str| ListEntry {
        path: path.to_owned(),
        is_directory: false,
        created_at: DATE.to_owned(),
        updated_at: DATE.to_owned(),
        size: Some(size),
        sha1_hash: Some(sha1_hash.to_owned()),
    };
    assert_eq!(
        list,
        [
            file(
                "index.html",
                1023,
                "c8aac06f343c962a24a7eb111aad739ff48b7fb1"
            ),
            ListEntry {
                path: "images".to_owned(),
                is_directory: true,
                created_at: DATE.to_owned(),
                updated_at: DATE.to_owned(),
                size: None,
                sha1_hash: None,
            },
            file(
                "images/cat.png",
                16793,
                "41fe08fc0dd44e79f799d03ece903e62be25dc7d"
            ),
        ]
    );
}

#[test]
fn upload() {
    let content_type = Matcher::Regex(r"^multipart/form-data; boundary=\S+$".to_owned());
    let body = Matcher::Regex(
        indoc! {"
            --\\S+\r\n\
            Content-Disposition: form-data; name=\"hello.txt\"; filename=\"file\"\r\n\
            Content-Type: application/octet-stream\r\n\
            \r\n\
            Hello, world!\n\r\n\
            --\\S+\r\n\
            Content-Disposition: form-data; name=\"hello1.txt\"; filename=\"file\"\r\n\
            Content-Type: application/octet-stream\r\n\
            \r\n\
            Hello, world!\n\r\n\
            --\\S+--\r\n\
        "}
        .to_owned(),
    );
    let mut server = Server::new();
    let mock = api_mock(&mut server, "POST", "/upload")
        .match_header("Content-Type", content_type)
        .match_body(body);
    let mock = reply(
        mock,
        200,
        &json!({
            "result": "success",
            "message": "your file(s) have been successfully uploaded"
        }),
    )
    .create();
    let content = b"Hello, world!\n";
    client(&server)
        .upload(&[("hello.txt", content), ("hello1.txt", content)])
        .unwrap();
    mock.assert();
}

/// The client reads `message` only to log it, so a success without one is
/// still a success.
#[test]
fn upload_and_delete_succeed_without_a_message() {
    let mut server = Server::new();
    let success = json!({ "result": "success" });
    let upload = reply(api_mock(&mut server, "POST", "/upload"), 200, &success).create();
    let delete = reply(api_mock(&mut server, "POST", "/delete"), 200, &success).create();
    let client = client(&server);
    client.upload(&[("a.txt", b"x")]).unwrap();
    client.delete(&["a.txt"]).unwrap();
    upload.assert();
    delete.assert();
}

#[test]
fn upload_rejects_invalid_paths_without_sending_a_request() {
    // The mock server has no routes, so any request would produce a
    // different error.
    let server = Server::new();
    let client = client(&server);
    for bad in ["a\nb.txt", "a\rb.txt", "a\\b.txt"] {
        let err = client.upload(&[("ok.txt", b"x"), (bad, b"x")]).unwrap_err();
        assert!(
            matches!(&err, Error::InvalidPath(p) if p == bad),
            "{bad:?}: {err:?}"
        );
    }
}

#[test]
fn json_error_with_4xx_status_is_api_error_whatever_the_agent() {
    let mut server = Server::new();
    let mock = reply(
        server.mock("GET", "/info"),
        401,
        &json!({
            "result": "error",
            "error_type": "invalid_auth",
            "message": "invalid credentials - please check your username and password"
        }),
    )
    .expect(2)
    .create();
    // ureq's default turns 4xx/5xx into `ureq::Error::StatusCode`, which
    // would hide the server's JSON error.
    let strict_agent: Agent = Agent::config_builder()
        .http_status_as_error(true)
        .build()
        .into();
    for client in [client(&server), client(&server).with_agent(strict_agent)] {
        let err = client.info().unwrap_err();
        assert!(
            matches!(
                &err,
                Error::Api {
                    kind: ErrorKind::InvalidAuth,
                    ..
                }
            ),
            "{err:?}"
        );
    }
    mock.assert();
}

#[test]
fn list_5xx_non_json_is_status_error() {
    let mut server = Server::new();
    let mock = server
        .mock("GET", "/list")
        .with_status(503)
        .with_body("<html>Service Unavailable</html>")
        .create();
    let err = client(&server).list().unwrap_err();
    mock.assert();
    assert!(matches!(err, Error::Status { code: 503 }), "{err:?}");
}
