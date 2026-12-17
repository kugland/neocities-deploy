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

use common::{Api, Config, Reply, dir, file, listing, two_sites};
use predicates::str::{contains, starts_with};
use serde_json::{Value, json};

mod common;

#[test]
fn test_list() {
    let mut api = Api::new();
    let mock = api
        .mock("GET", "/list")
        .json(&listing([
            file("index.html", &[b'x'; 1023]),
            file("not_found.html", &[b'x'; 271]),
            dir("images"),
            file("images/cat.png", &[b'x'; 16793]),
        ]))
        .create();

    let config = Config::new()
        .site("lorem.com", "apikey", "/path/to/lorem")
        .write();
    api.run(&config, &["-v", "list"])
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
    let mut api = Api::new();
    let mock = api
        .mock("GET", "/list")
        .api_error("invalid_auth", "bad credentials")
        .create();

    let config = Config::new()
        .site("lorem.com", "apikey", "/path/to/lorem")
        .write();
    api.run(&config, &["list"])
        .failure()
        .stderr(contains("bad credentials"));

    mock.assert();
}

#[test]
fn test_list_ignore_errors_succeeds() {
    let mut api = Api::new();
    let mock = api
        .mock("GET", "/list")
        .api_error("invalid_auth", "bad credentials")
        .create();

    let config = Config::new()
        .site("lorem.com", "apikey", "/path/to/lorem")
        .write();
    api.run(&config, &["--ignore-errors", "list"]).success();

    mock.assert();
}

#[test]
fn test_list_multi_site_uses_each_sites_credentials() {
    // Each site must be listed with its own key; using another site's would
    // list (or, for deploy, overwrite) the wrong site.
    let mut api = Api::new();
    let alpha = api
        .mock("GET", "/list")
        .match_header("Authorization", "Bearer k1")
        .json(&listing([file("alpha.html", b"<p>alpha</p>")]))
        .expect(1)
        .create();
    let beta = api
        .mock("GET", "/list")
        .match_header("Authorization", "Bearer k2")
        .json(&listing([file("beta.html", b"<p>beta</p>")]))
        .expect(1)
        .create();

    api.run(two_sites(), &["list"]).success().stdout(
        "Listing site alpha.com\n      12 B  alpha.html\n\
         Listing site beta.com\n      11 B  beta.html\n",
    );

    alpha.assert();
    beta.assert();
}

#[test]
fn test_list_rejects_plain_http_api_url_off_loopback() {
    // Rejected while parsing arguments, before any request is made;
    // --ignore-errors can't bypass it.
    let config = Config::new()
        .site("lorem.com", "apikey", "/path/to/lorem")
        .write();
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
    let alpha_html = file("alpha.html", b"<p>alpha</p>");
    let beta_html = file("beta.html", b"<p>beta</p>");
    let mut api = Api::new();
    let alpha = api
        .mock("GET", "/list")
        .match_header("Authorization", "Bearer k1")
        .json(&listing([alpha_html.clone()]))
        .create();
    let beta = api
        .mock("GET", "/list")
        .match_header("Authorization", "Bearer k2")
        .json(&listing([beta_html.clone()]))
        .create();

    let out = api.run(two_sites(), &["list", "--json"]).success();

    let stdout: Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    assert_eq!(
        stdout,
        json!({ "alpha.com": [alpha_html], "beta.com": [beta_html] })
    );

    alpha.assert();
    beta.assert();
}

#[test]
fn test_list_json_skips_failed_site_with_ignore_errors() {
    // stdout must stay one valid JSON object even when a site fails.
    let mut api = Api::new();
    let alpha = api
        .mock("GET", "/list")
        .match_header("Authorization", "Bearer k1")
        .api_error("invalid_auth", "bad credentials")
        .create();
    let beta = api
        .mock("GET", "/list")
        .match_header("Authorization", "Bearer k2")
        .json(&listing([file("beta.html", b"<p>beta</p>")]))
        .create();

    let out = api
        .run(two_sites(), &["--ignore-errors", "list", "--json"])
        .success()
        .stderr(contains("bad credentials"));

    let stdout: Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    let sites: Vec<_> = stdout.as_object().unwrap().keys().collect();
    assert_eq!(sites, ["beta.com"]);

    alpha.assert();
    beta.assert();
}

/// A config file whose first site, `bad.com`, has a proxy that can't be
/// used, and whose second, `good.com`, has none.
fn bad_proxy_config() -> tempfile::NamedTempFile {
    Config::new()
        .site("bad.com", "k1", "/path/to/bad")
        .with("proxy", "not a valid proxy")
        .site("good.com", "k2", "/path/to/good")
        .write()
}

#[test]
fn test_list_ignore_errors_skips_site_with_invalid_proxy() {
    // `-i` covers failures to build a site's client too.
    let mut api = Api::new();
    let good = api
        .mock("GET", "/list")
        .match_header("Authorization", "Bearer k2")
        .json(&listing([file("good.html", b"<p>good</p>")]))
        .create();

    api.run(bad_proxy_config(), &["--ignore-errors", "list"])
        .success()
        .stdout("Listing site good.com\n      11 B  good.html\n");

    good.assert();
}

#[test]
fn test_list_without_ignore_errors_stops_at_site_with_invalid_proxy() {
    let mut api = Api::new();
    let any = api.mock("GET", "/list").expect(0).create();

    api.run(bad_proxy_config(), &["list"]).failure().stdout("");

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
    let mut api = Api::new();
    let _list = api
        .mock("GET", "/list")
        .json(&listing([file("a.html", b"<p>a</p>")]))
        .create();

    let config = Config::new()
        .site("lorem.com", "apikey", "/path/to/lorem")
        .with("free_account", true)
        .write();
    api.run(&config, &["list"]).success().stderr(contains(
        "Site lorem.com: `free_account` is deprecated and ignored",
    ));
}
