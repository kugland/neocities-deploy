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

use common::{Api, Config, Reply};
use predicates::str::{contains, starts_with};
use serde_json::json;
use std::path::Path;

mod common;

/// The `auth` that the config file at `config` holds for `site`.
fn saved_auth(config: &Path, site: &str) -> String {
    let config: toml::Table = toml::from_str(&std::fs::read_to_string(config).unwrap()).unwrap();
    config["site"][site]["auth"].as_str().unwrap().to_owned()
}

/// A config with the site `lorem.com`, logged in with a username and
/// password.
fn password_config() -> tempfile::NamedTempFile {
    Config::new()
        .site("lorem.com", "username:password", "/path/to/lorem")
        .write()
}

#[test]
fn test_key() {
    let mut api = Api::new();
    // The key is asked for with the site's username and password.
    let mock = api
        .mock("GET", "/key")
        .match_header("Authorization", "Basic dXNlcm5hbWU6cGFzc3dvcmQ=")
        .json(&json!({ "result": "success", "api_key": "c6275ca833ac06c83926ccb00dff4c82" }))
        .create();

    let config = password_config();
    api.run(&config, &["-v", "key"])
        .success()
        .stdout(starts_with("Getting API key for site lorem.com\n"));

    mock.assert();
    assert_eq!(
        saved_auth(config.path(), "lorem.com"),
        "c6275ca833ac06c83926ccb00dff4c82"
    );
}

#[test]
fn test_key_error() {
    let mut api = Api::new();
    let mock = api
        .mock("GET", "/key")
        .match_header("Authorization", "Basic dXNlcm5hbWU6cGFzc3dvcmQ=")
        .api_error(
            "invalid_auth",
            "invalid credentials - please check your username and password (or your api key)",
        )
        .create();

    let config = password_config();
    api.run(&config, &["-v", "key"])
        .failure()
        .stdout(starts_with("Getting API key for site lorem.com\n"))
        .stderr(contains(concat!(
            "Error: API error: invalid credentials - please check your ",
            "username and password (or your api key) (invalid_auth)\n"
        )));

    mock.assert();
    assert_eq!(saved_auth(config.path(), "lorem.com"), "username:password");
}

#[test]
fn test_key_ignore_errors() {
    let mut api = Api::new();
    let mock = api
        .mock("GET", "/key")
        .api_error("invalid_auth", "bad credentials")
        .create();

    let config = password_config();
    api.run(&config, &["--ignore-errors", "key"]).success();

    mock.assert();
    // Auth should be unchanged because the error path skipped the rewrite.
    assert_eq!(saved_auth(config.path(), "lorem.com"), "username:password");
}

#[test]
fn test_key_no_credentials_to_convert() {
    // Site already has an API key — nothing to do.
    let config = Config::new()
        .site("lorem.com", "alreadyanapikey", "/path/to/lorem")
        .write();
    let mut cmd = common::command();
    cmd.arg("key").arg("--config").arg(config.path());
    cmd.assert()
        .success()
        .stderr(contains("No sites to get API keys for."));
}
