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

//! The CLI under test: built once per binary from the product workspace.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::{env, fs};

use crate::stack::api_url;

static CLI: OnceLock<Result<PathBuf, String>> = OnceLock::new();

/// The built CLI, pointed at the harness and at `config`. `RUST_LOG` is
/// cleared so a developer's shell can't change the stderr the tests assert
/// on.
pub fn cli(config: &Path) -> Command {
    let program = match CLI.get_or_init(build_cli) {
        Ok(p) => p,
        Err(e) => panic!("{e}"),
    };
    let mut cmd = Command::new(program);
    cmd.env_remove("RUST_LOG")
        .arg("--api-url")
        .arg(api_url())
        .arg("--config")
        .arg(config);
    cmd
}

/// Writes `<dir>/config.toml` with one site.
pub fn write_config(dir: &Path, site: &str, auth: &str, site_path: &Path) -> PathBuf {
    let path = dir.join("config.toml");
    let site_path = site_path.to_string_lossy().replace('\\', "/");
    let toml = format!("[site.\"{site}\"]\nauth = \"{auth}\"\npath = \"{site_path}\"\n");
    fs::write(&path, toml).expect("writing the config");
    path
}

/// Builds the CLI from the product workspace with the developer's toolchain.
fn build_cli() -> Result<PathBuf, String> {
    let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../Cargo.toml");
    let out = Command::new(&cargo)
        .args([
            "build",
            "--locked",
            "-p",
            "neocities-deploy",
            "--manifest-path",
        ])
        .arg(&manifest)
        // Plain `json` would put rustc's errors on stdout, where only the
        // artifact path is read; this way cargo renders them on stderr.
        .arg("--message-format=json-render-diagnostics")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("running {cargo}: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    match parse_cli_artifact(&stdout) {
        Some(cli) if out.status.success() => Ok(cli),
        _ => Err(format!(
            "building the CLI failed:\n{}",
            String::from_utf8_lossy(&out.stderr)
        )),
    }
}

/// Finds the `neocities-deploy` executable in `cargo --message-format=json`
/// output.
fn parse_cli_artifact(cargo_json: &str) -> Option<PathBuf> {
    cargo_json
        .lines()
        .rev()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter(|v| v["reason"] == "compiler-artifact" && v["target"]["name"] == "neocities-deploy")
        .find_map(|v| v["executable"].as_str().map(PathBuf::from))
}

#[test]
fn parse_cli_artifact_finds_executable() {
    use serde_json::json;

    let lines = [
        json!({
            "reason": "compiler-artifact",
            "target": { "name": "neocities-client" },
            "executable": null,
        }),
        json!({
            "reason": "compiler-artifact",
            "target": { "name": "neocities-deploy" },
            "executable": "/r/target/debug/neocities-deploy",
        }),
        json!({ "reason": "build-finished", "success": true }),
    ];
    let stdout: String = lines.iter().map(|l| format!("{l}\n")).collect();
    assert_eq!(
        parse_cli_artifact(&stdout),
        Some(PathBuf::from("/r/target/debug/neocities-deploy"))
    );
    let failed = json!({ "reason": "build-finished", "success": false });
    assert_eq!(parse_cli_artifact(&failed.to_string()), None);
}
