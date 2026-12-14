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

use harness::api_url;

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
    let toml = format!(
        "[site.{}]\nauth = {}\npath = {}\n",
        toml_string(site),
        toml_string(auth),
        toml_string(&site_path),
    );
    fs::write(&path, toml).expect("writing the config");
    path
}

/// Renders `s` as a TOML basic string, quotes included.
fn toml_string(s: &str) -> String {
    use std::fmt::Write as _;

    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            '\0'..='\u{1f}' | '\u{7f}' => {
                write!(out, "\\u{:04X}", u32::from(c)).unwrap();
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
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
    let stderr = String::from_utf8_lossy(&out.stderr);
    if !out.status.success() {
        return Err(format!(
            "building the CLI failed ({}):\n{stderr}",
            out.status
        ));
    }
    parse_cli_artifact(&stdout).ok_or_else(|| {
        format!(
            "cargo built successfully but reported no `neocities-deploy` executable \
             (manifest: {}).\nstdout:\n{stdout}\nstderr:\n{stderr}",
            manifest.display()
        )
    })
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn parse_cli_artifact_finds_executable() {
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
        let stdout: String = lines.iter().map(|l| l.to_string() + "\n").collect();
        assert_eq!(
            parse_cli_artifact(&stdout),
            Some(PathBuf::from("/r/target/debug/neocities-deploy"))
        );
        let failed = json!({ "reason": "build-finished", "success": false });
        assert_eq!(parse_cli_artifact(&failed.to_string()), None);
    }

    #[test]
    fn toml_string_escapes_per_spec() {
        assert_eq!(toml_string("plain"), r#""plain""#);
        assert_eq!(toml_string(r#"a"b"#), r#""a\"b""#);
        assert_eq!(toml_string(r"C:\x"), r#""C:\\x""#);
        assert_eq!(toml_string("a\nb\tc"), r#""a\nb\tc""#);
        assert_eq!(toml_string("\u{1}\u{7f}"), r#""\u0001\u007F""#);
        assert_eq!(toml_string("user:pässword"), r#""user:pässword""#);
    }
}
