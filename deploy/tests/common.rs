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

#![allow(dead_code)]

use assert_cmd::{Command, assert::Assert};
use mockito::{Mock, Server, ServerGuard};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use std::{fmt::Write as _, fs, path::Path};
use tempfile::NamedTempFile;

/// The timestamp every mocked API response uses.
pub const TIMESTAMP: &str = "Sat, 13 Feb 2016 03:04:00 -0000";

/// Command running the `neocities-deploy` binary with a controlled
/// environment.
///
/// `RUST_LOG` is removed so the binary uses its own default log filter
/// regardless of what the test runner inherited (e.g. Nix exports
/// `RUST_LOG=""`, which would silence `-v` output).
///
/// Uses `Command::cargo_bin`, not the `cargo_bin_cmd!` macro: only the former
/// runs the binary through `CARGO_TARGET_<TRIPLE>_RUNNER`, which `cross`
/// relies on (QEMU) to execute cross-compiled binaries in CI.
///
/// # Panics
///
/// Panics if the `neocities-deploy` binary can't be found.
#[must_use]
pub fn command() -> Command {
    let mut cmd = Command::cargo_bin("neocities-deploy").unwrap();
    cmd.env_remove("RUST_LOG");
    cmd
}

/// A mock Neocities API.
pub struct Api {
    server: ServerGuard,
}

impl Default for Api {
    fn default() -> Self {
        Self {
            server: Server::new(),
        }
    }
}

impl Api {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts a mock of `method path`. Give it a reply with [`Reply`], then
    /// `.create()` it.
    pub fn mock(&mut self, method: &str, path: &str) -> Mock {
        self.server.mock(method, path)
    }

    /// Runs the CLI with `args` against this API, with `config` as its
    /// configuration file.
    pub fn run(&self, config: impl AsRef<Path>, args: &[&str]) -> Assert {
        command()
            .args(args)
            .arg("--api-url")
            .arg(self.server.url())
            .arg("--config")
            .arg(config.as_ref())
            .assert()
    }
}

/// Replies of the Neocities API.
pub trait Reply {
    /// A successful response with `body`.
    #[must_use]
    fn json(self, body: &Value) -> Self;

    /// A successful response to an upload or delete.
    #[must_use]
    fn succeeds(self) -> Self;

    /// An API error of type `kind`.
    #[must_use]
    fn api_error(self, kind: &str, message: &str) -> Self;
}

impl Reply for Mock {
    fn json(self, body: &Value) -> Self {
        self.with_status(200)
            .with_header("Content-Type", "application/json")
            .with_body(body.to_string())
    }

    fn succeeds(self) -> Self {
        self.json(&json!({ "result": "success", "message": "ok" }))
    }

    fn api_error(self, kind: &str, message: &str) -> Self {
        // The client reads an error from the body whatever the status is.
        self.json(&json!({ "result": "error", "error_type": kind, "message": message }))
            .with_status(400)
    }
}

/// The SHA-1 of `content`, in hex.
#[must_use]
pub fn sha1_hex(content: &[u8]) -> String {
    Sha1::digest(content)
        .iter()
        .fold(String::new(), |mut hex, b| {
            let _ = write!(hex, "{b:02x}");
            hex
        })
}

/// A `/list` entry for a file at `path` holding `content`.
#[must_use]
pub fn file(path: &str, content: &[u8]) -> Value {
    json!({
        "path": path,
        "is_directory": false,
        "size": content.len(),
        "created_at": TIMESTAMP,
        "updated_at": TIMESTAMP,
        "sha1_hash": sha1_hex(content),
    })
}

/// A `/list` entry for a directory at `path`.
#[must_use]
pub fn dir(path: &str) -> Value {
    json!({
        "path": path,
        "is_directory": true,
        "created_at": TIMESTAMP,
        "updated_at": TIMESTAMP,
    })
}

/// A `/list` response with `entries`.
#[must_use]
pub fn listing(entries: impl IntoIterator<Item = Value>) -> Value {
    json!({ "result": "success", "files": entries.into_iter().collect::<Vec<_>>() })
}

/// A configuration file, built site by site.
#[derive(Default)]
pub struct Config {
    sites: toml::Table,
    last: Option<String>,
}

impl Config {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a site `name` with `auth`, deploying `path`.
    ///
    /// # Panics
    ///
    /// Panics if `path` isn't valid UTF-8.
    #[must_use]
    pub fn site(mut self, name: &str, auth: &str, path: impl AsRef<Path>) -> Self {
        let mut site = toml::Table::new();
        site.insert("auth".into(), auth.into());
        site.insert("path".into(), path.as_ref().to_str().unwrap().into());
        self.sites.insert(name.into(), site.into());
        self.last = Some(name.into());
        self
    }

    /// Sets `key` to `value` in the last site added.
    ///
    /// # Panics
    ///
    /// Panics if no site was added yet.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<toml::Value>) -> Self {
        let last = self.last.as_deref().expect("a site to set the key in");
        self.sites[last]
            .as_table_mut()
            .unwrap()
            .insert(key.into(), value.into());
        self
    }

    /// Writes the configuration to a temporary file.
    ///
    /// # Panics
    ///
    /// Panics if the file can't be written.
    #[must_use]
    pub fn write(&self) -> NamedTempFile {
        let mut config = toml::Table::new();
        config.insert("site".into(), self.sites.clone().into());
        let file = NamedTempFile::new().unwrap();
        fs::write(file.path(), toml::to_string(&config).unwrap()).unwrap();
        file
    }
}

/// A config with two sites: `alpha.com` with key `k1`, then `beta.com` with
/// key `k2`.
#[must_use]
pub fn two_sites() -> NamedTempFile {
    Config::new()
        .site("alpha.com", "k1", "/path/to/a")
        .site("beta.com", "k2", "/path/to/b")
        .write()
}
