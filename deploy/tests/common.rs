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

use assert_cmd::Command;
use std::{io::Write, path::Path};
use tempfile::NamedTempFile;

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
pub fn command() -> Command {
    let mut cmd = Command::cargo_bin("neocities-deploy").unwrap();
    cmd.env_remove("RUST_LOG");
    cmd
}

/// Build a single-site config file. Kept for backward compatibility with
/// existing tests.
pub fn config_file(auth: &str, path: impl AsRef<Path>) -> NamedTempFile {
    config_file_multi(&[("lorem.com", auth, path.as_ref())])
}

/// Build a config file with one or more sites.
///
/// Each entry is `(name, auth, path)`. Order is preserved.
pub fn config_file_multi(sites: &[(&str, &str, &Path)]) -> NamedTempFile {
    let mut text = String::new();
    for (name, auth, path) in sites {
        let path_str = path.to_str().unwrap().replace('\\', "/");
        text.push_str(&format!(
            "[site.\"{}\"]\nauth = \"{}\"\npath = \"{}\"\n\n",
            name, auth, path_str
        ));
    }
    let mut file = NamedTempFile::new().unwrap();
    file.write_all(text.as_bytes()).unwrap();
    file
}

/// Mock the `/info` endpoint of the given server, reporting the given
/// `supporter` value, for any credentials.
pub fn mock_info(server: &mut mockito::Server, supporter: bool) -> mockito::Mock {
    server
        .mock("GET", "/info")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(format!(
            r#"{{"result":"success","info":{{"sitename":"lorem","views":0,"hits":0,
                "created_at":"Sat, 13 Feb 2016 03:04:00 -0000","last_updated":null,
                "domain":null,"supporter":{supporter},"tags":[]}}}}"#
        ))
        .create()
}
