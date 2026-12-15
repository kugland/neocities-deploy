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

//! The backend stack, as a library both test binaries link: starts the
//! compose stack once per test binary and seeds sites. Helpers that need the
//! stack start it on first use and panic if setup failed.

use std::collections::BTreeSet;
use std::fmt::{Display, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use neocities_client::{Auth, Client};
use serde::Deserialize;
use sha1::{Digest, Sha1};

/// The compose project; fixed so a warm stack is reused across runs. Every
/// checkout shares it, so runs from worktrees whose harness differs (another
/// pin, or edited harness files) must not overlap: see the README.
const PROJECT: &str = "neocities-deploy-live";

/// The files upstream creates on every new site.
pub const DEFAULT_FILES: [&str; 5] = [
    "index.html",
    "neocities.png",
    "not_found.html",
    "robots.txt",
    "style.css",
];

/// A file free sites can't host: `exe` isn't an allowed extension and the
/// content isn't text. Supporter sites can host it.
pub const NOT_HOSTABLE_ON_FREE: (&str, &[u8]) =
    ("tool.exe", b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0");

pub fn default_files() -> BTreeSet<String> {
    DEFAULT_FILES.map(String::from).into()
}

#[derive(Debug, Default, Clone, Copy)]
pub struct SeedOptions {
    /// Seed with `plan_type = 'supporter'`.
    pub supporter: bool,
    /// Seed with `site_updated_at` 201 days ago, which refuses password auth
    /// on `/api/key`.
    pub stale: bool,
}

/// A site created by `seed.rb` through upstream's own `Site` model.
#[derive(Debug, Clone, Deserialize)]
pub struct SeedSite {
    pub username: String,
    pub password: String,
    pub api_key: String,
}

impl SeedSite {
    /// A client authenticated with the site's API key.
    #[must_use]
    pub fn client(&self) -> Client {
        client_with(Auth::ApiKey(self.api_key.clone()))
    }

    /// A client authenticated with the site's username and password.
    #[must_use]
    pub fn password_client(&self) -> Client {
        client_with(Auth::Credentials(
            self.username.clone(),
            self.password.clone(),
        ))
    }
}

static PORT: OnceLock<Result<u16, String>> = OnceLock::new();

/// The app's host port, starting the stack on first use. Every test panics
/// with the same message when setup failed; setup is never retried.
fn port() -> u16 {
    match PORT.get_or_init(boot) {
        Ok(port) => *port,
        Err(e) => panic!("{e}"),
    }
}

/// Starts the stack, or reuses a warm one: `up` builds and recreates only
/// what changed, and `--wait` returns once every healthcheck passes (or
/// fails). The stack stays up afterwards, on success for warm reruns and on
/// failure so its logs can be read; `live-down` removes it.
fn boot() -> Result<u16, String> {
    up("docker")?;
    let port = parse_port(&compose(&["port", "app", "9292"])?)?;
    clear_rate_limits()?;
    Ok(port)
}

/// `<docker> compose up`. A missing CLI and a stopped daemon both surface
/// here first, so any failure points to the README.
fn up(docker: &str) -> Result<(), String> {
    docker_compose(docker, &["up", "-d", "--build", "--wait"])
        .map(drop)
        .map_err(readme_hint)
}

/// `docker compose` for this project. It inherits this process's
/// environment, `NEOCITIES_REF` included.
fn compose(args: &[&str]) -> Result<String, String> {
    docker_compose("docker", args)
}

/// Runs `<docker> compose -p PROJECT -f compose.yml <args>`: `Ok(stdout)`,
/// or `Err(stderr)` when it fails.
fn docker_compose(docker: &str, args: &[&str]) -> Result<String, String> {
    let compose_file = Path::new(env!("CARGO_MANIFEST_DIR")).join("compose.yml");
    let out = Command::new(docker)
        .args(["compose", "-p", PROJECT, "-f"])
        .arg(compose_file)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("running `{docker}`: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "`docker compose {}` failed ({}):\n{}",
            args.join(" "),
            out.status,
            last_lines(&String::from_utf8_lossy(&out.stderr), STDERR_LINES)
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// How much of a failed command's stderr to keep. A failed `up --build`
/// prints the whole build log, and every test repeats the setup error.
const STDERR_LINES: usize = 40;

/// The last `n` lines of `text`, noting how many were cut.
fn last_lines(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.trim_end().lines().collect();
    let cut = lines.len().saturating_sub(n);
    let tail = lines[cut..].join("\n");
    if cut == 0 {
        tail
    } else {
        format!("[{cut} earlier lines cut]\n{tail}")
    }
}

fn readme_hint(detail: impl Display) -> String {
    format!(
        "live-backend tests need Docker with the `docker compose` CLI and a running daemon \
         (see backend-harness/README.md): {detail}"
    )
}

/// The port in `docker compose port` output, e.g. `127.0.0.1:56001`.
fn parse_port(out: &str) -> Result<u16, String> {
    out.trim()
        .rsplit_once(':')
        .and_then(|(_, port)| port.parse().ok())
        .ok_or_else(|| format!("`docker compose port` printed no port: {out:?}"))
}

/// Clears upstream's failed-password counters. Password auth is rate-limited
/// per IP and per account in Redis, and a warm stack keeps the counts.
///
/// # Errors
///
/// If `redis-cli` can't be run or fails.
pub fn reset_rate_limits() -> Result<(), String> {
    port();
    clear_rate_limits()
}

/// [`reset_rate_limits`] without starting the stack, for `boot`.
fn clear_rate_limits() -> Result<(), String> {
    compose(&[
        "exec",
        "-T",
        "redis",
        "redis-cli",
        "EVAL",
        "for _,k in ipairs(redis.call('keys',ARGV[1])) do redis.call('del',k) end",
        // Upstream stores them through `Redis::Namespace.new :cache`.
        "0",
        "cache:non_signin_password_auth:*",
    ])
    .map(drop)
    .map_err(|e| format!("clearing rate limits: {e}"))
}

/// Redis keys matching `pattern`, whatever namespace upstream puts them in.
///
/// # Panics
///
/// If `redis-cli` can't be run or fails.
#[must_use]
pub fn redis_keys(pattern: &str) -> Vec<String> {
    port();
    let out = compose(&["exec", "-T", "redis", "redis-cli", "--raw", "KEYS", pattern])
        .unwrap_or_else(|e| panic!("{e}"));
    // `--raw` prints one blank line when nothing matches.
    out.lines()
        .filter(|k| !k.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Seeds a fresh site with a unique name.
///
/// # Panics
///
/// With the seed's output, if it fails or prints no site.
#[must_use]
pub fn seed_site(options: SeedOptions) -> SeedSite {
    port();
    let mut args = vec![
        "exec",
        "-T",
        "app",
        "bundle",
        "exec",
        "ruby",
        "/harness/seed.rb",
    ];
    if options.supporter {
        args.push("--supporter");
    }
    if options.stale {
        args.push("--stale");
    }
    let stdout = compose(&args).unwrap_or_else(|e| panic!("seeding failed: {e}"));
    parse_seed_output(&stdout).unwrap_or_else(|e| panic!("{e}"))
}

/// Upstream's `Site::VALID_EXTENSIONS`, read from the running app.
///
/// # Panics
///
/// With the output, if the app can't be queried or prints no list.
#[must_use]
pub fn upstream_valid_extensions() -> Vec<String> {
    port();
    let script = "require 'json'; require './environment'; \
                  puts JSON.generate(Site::VALID_EXTENSIONS)";
    let stdout = compose(&["exec", "-T", "app", "bundle", "exec", "ruby", "-e", script])
        .unwrap_or_else(|e| panic!("reading Site::VALID_EXTENSIONS failed: {e}"));
    // Gem noise may precede the list, as with the seed.
    stdout
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .and_then(|l| serde_json::from_str(l).ok())
        .unwrap_or_else(|| panic!("no extension list in the output:\n{stdout}"))
}

/// The harness API base URL, e.g. `http://127.0.0.1:56000/api`.
#[must_use]
pub fn api_url() -> String {
    format!("http://127.0.0.1:{}/api", port())
}

/// A client for the harness API with `auth`.
///
/// # Panics
///
/// If the client can't be built.
#[must_use]
pub fn client_with(auth: Auth) -> Client {
    Client::builder()
        .base_url(api_url())
        .auth(auth)
        .build()
        .expect("building the client")
}

/// Every path the server lists, files and directories, without a leading `/`.
///
/// # Panics
///
/// If listing fails.
#[must_use]
pub fn remote_paths(client: &Client) -> BTreeSet<String> {
    let entries = client.list().expect("listing the site");
    entries
        .into_iter()
        .map(|e| e.path.trim_start_matches('/').to_owned())
        .collect()
}

/// The lowercase hex SHA-1 of `content`, as `/api/list` reports it.
#[must_use]
pub fn sha1_hex(content: &[u8]) -> String {
    Sha1::digest(content)
        .iter()
        .fold(String::new(), |mut hex, b| {
            write!(hex, "{b:02x}").unwrap();
            hex
        })
}

/// Parses the seed's last non-empty stdout line; gem noise may precede it.
fn parse_seed_output(stdout: &str) -> Result<SeedSite, String> {
    let line = stdout
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .ok_or_else(|| format!("seed printed nothing; stdout was:\n{stdout}"))?;
    serde_json::from_str(line)
        .map_err(|e| format!("seed printed no site JSON ({e}); stdout was:\n{stdout}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_lines_keeps_the_tail_of_long_output() {
        let long = (0..100).fold(String::new(), |mut s, i| {
            writeln!(s, "line {i}").unwrap();
            s
        });
        let tail = last_lines(&long, 40);
        assert!(
            tail.starts_with("[60 earlier lines cut]\nline 60\n"),
            "{tail}"
        );
        assert!(tail.ends_with("line 99"), "{tail}");
        assert!(!tail.contains("line 59\n"), "{tail}");
        assert_eq!(last_lines("a\nb\n", 40), "a\nb");
    }

    #[test]
    fn sha1_hex_is_lowercase_hex() {
        assert_eq!(sha1_hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
    }

    #[test]
    fn missing_docker_points_to_readme() {
        let err = up("definitely-not-docker-7f3a").unwrap_err();
        assert!(err.contains("docker compose"), "{err}");
        assert!(err.contains("backend-harness/README.md"), "{err}");
    }

    #[test]
    fn parse_port_reads_compose_port_output() {
        assert_eq!(parse_port("127.0.0.1:56001\n"), Ok(56001));
        assert_eq!(parse_port("[::1]:56001"), Ok(56001));
        assert!(parse_port("").is_err());
        assert!(parse_port("127.0.0.1:http").is_err());
    }

    #[test]
    fn parse_seed_output_takes_last_json_line() {
        let site = serde_json::json!({
            "username": "lt-0a1b2c3d",
            "password": "pw-lt-0a1b2c3d",
            "api_key": "k",
        });
        let out = format!("warning: some gem noise\n{site}\n");
        let s = parse_seed_output(&out).unwrap();
        assert_eq!(
            (s.username.as_str(), s.password.as_str(), s.api_key.as_str()),
            ("lt-0a1b2c3d", "pw-lt-0a1b2c3d", "k")
        );
    }

    #[test]
    fn parse_seed_output_rejects_garbage() {
        let err = parse_seed_output("NameError: uninitialized constant Site\n").unwrap_err();
        assert!(err.contains("expected value"), "{err}");
        assert!(err.contains("NameError"), "{err}");
        for empty in ["", "\n  \n"] {
            let err = parse_seed_output(empty).unwrap_err();
            assert!(err.contains("seed printed nothing"), "{err}");
        }
    }

    #[test]
    fn parse_seed_output_reports_the_serde_error() {
        let site = serde_json::json!({
            "username": "lt-0a1b2c3d",
            "password": "pw-lt-0a1b2c3d",
            "api_key": null,
        });
        let err = parse_seed_output(&format!("warning: some gem noise\n{site}\n")).unwrap_err();
        assert!(err.contains("invalid type: null"), "{err}");
        assert!(err.contains("lt-0a1b2c3d"), "{err}");
    }
}
