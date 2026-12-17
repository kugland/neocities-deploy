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

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;
use std::{env, fs};

use harness::{SeedSite, api_url};
use serde::Serialize;
use serde_json::Value;
use tempfile::TempDir;

static CLI: OnceLock<Result<PathBuf, String>> = OnceLock::new();

/// A one-site config file in a temporary directory, removed on drop.
pub struct SiteConfig {
    _dir: TempDir,
    path: PathBuf,
}

impl SiteConfig {
    /// `site` with any `auth`, deploying `root`.
    pub fn deploying(site: &SeedSite, auth: &str, root: &Path) -> Self {
        Self::write(site, auth, Some(root))
    }

    /// `site` with its API key, for commands that deploy nothing: the root
    /// is the config's own directory.
    pub fn api_key(site: &SeedSite) -> Self {
        Self::write(site, &site.api_key, None)
    }

    /// `site` with its username and password, for `key`. Its root is the
    /// config's own directory.
    pub fn password(site: &SeedSite) -> Self {
        Self::write(site, &site.credentials(), None)
    }

    fn write(site: &SeedSite, auth: &str, root: Option<&Path>) -> Self {
        let dir = TempDir::new().unwrap();
        let root = root.unwrap_or(dir.path());
        let path = write_config(dir.path(), &site.username, auth, root);
        Self { _dir: dir, path }
    }

    /// The config file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Runs the CLI with `args`.
    pub fn run(&self, args: &[&str]) -> Output {
        cli(&self.path)
            .args(args)
            .output()
            .expect("running the CLI")
    }

    /// Runs the CLI with `args`, which must succeed, and parses its stdout.
    pub fn run_json(&self, args: &[&str]) -> Value {
        let out = self.run(args);
        crate::assert_success(&out);
        serde_json::from_slice(&out.stdout).expect("parsing the CLI's JSON")
    }
}

/// The built CLI, pointed at the harness and at `config`. `RUST_LOG` is
/// cleared so a developer's shell can't change the stderr the tests assert
/// on.
fn cli(config: &Path) -> Command {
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

/// Writes `<dir>/config.toml` with one site, serialized with the same
/// `toml` crate the CLI reads it with.
fn write_config(dir: &Path, site: &str, auth: &str, site_path: &Path) -> PathBuf {
    #[derive(Serialize)]
    struct Config<'a> {
        site: BTreeMap<&'a str, Site<'a>>,
    }
    #[derive(Serialize)]
    struct Site<'a> {
        auth: &'a str,
        path: &'a Path,
    }

    let config = Config {
        site: BTreeMap::from([(
            site,
            Site {
                auth,
                path: site_path,
            },
        )]),
    };
    let path = dir.join("config.toml");
    let toml = toml::to_string(&config).expect("serializing the config");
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
    fn write_config_round_trips_awkward_values() {
        let dir = tempfile::TempDir::new().unwrap();
        let site = "a\"b.c";
        let auth = "user:p\u{e4}ss\\w\"o\nrd\u{1}";
        let site_path = Path::new(r#"C:\some dir\"quoted""#);
        let config = write_config(dir.path(), site, auth, site_path);

        let parsed: toml::Table = toml::from_str(&fs::read_to_string(config).unwrap()).unwrap();
        let entry = &parsed["site"][site];
        assert_eq!(entry["auth"].as_str(), Some(auth));
        assert_eq!(entry["path"].as_str(), site_path.to_str());
    }
}
