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

//! The backend stack, as a library both test binaries link: boots the
//! compose stack once per test binary and seeds sites. Helpers that need the
//! stack boot it on first use and panic if setup failed.

use std::collections::BTreeSet;
use std::mem::ManuallyDrop;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use std::{io, thread};

use neocities_client::{Auth, Client};
use serde::Deserialize;
use testcontainers::compose::DockerCompose;

/// The compose project; fixed so a warm stack is reused across runs. Every
/// checkout shares it, so runs from worktrees whose harness differs (another
/// pin, or edited harness files) must not overlap: see the README.
const PROJECT: &str = "neocities-deploy-live";

/// How long each preflight command may take; a hung daemon fails instead of
/// hanging every test.
const PREFLIGHT_TIMEOUT: Duration = Duration::from_secs(10);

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

struct Stack {
    port: u16,
}

static STACK: OnceLock<Result<Stack, String>> = OnceLock::new();

/// The stack, booted once per test binary. Every test panics with the same
/// message when setup failed; setup is never retried, even after a panic.
fn stack() -> &'static Stack {
    let init = || {
        // A panic would leave the cell empty and the next test would retry.
        panic::catch_unwind(AssertUnwindSafe(init_stack)).unwrap_or_else(|payload| {
            let msg = payload
                .downcast_ref::<&str>()
                .map(|s| (*s).to_owned())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "a non-string payload".to_owned());
            Err(format!("setting up the stack panicked: {msg}"))
        })
    };
    match STACK.get_or_init(init) {
        Ok(s) => s,
        Err(e) => panic!("{e}"),
    }
}

fn compose_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("compose.yml")
}

/// `docker compose` for this project, for commands testcontainers doesn't
/// cover.
fn compose_cli() -> Command {
    let mut cmd = Command::new("docker");
    cmd.args(["compose", "-p", PROJECT, "-f"])
        .arg(compose_file());
    cmd
}

/// The testcontainers handle for the stack, never dropped: its `Drop` would
/// run `docker compose down -v`. The stack stays up on success (warm reruns)
/// and on failure (so its logs can be read); `live-down` removes it.
///
/// `docker compose` inherits this process's environment, `NEOCITIES_REF`
/// included.
fn compose_handle() -> ManuallyDrop<DockerCompose> {
    ManuallyDrop::new(
        DockerCompose::with_local_client(&[compose_file()])
            .with_project_name(PROJECT)
            .with_build(true),
    )
}

fn init_stack() -> Result<Stack, String> {
    preflight("docker", PREFLIGHT_TIMEOUT)?;

    // Only `up` and the port lookup need the runtime and the handle; nothing
    // in testcontainers uses either afterwards. The runtime is dropped on
    // return, the handle leaked (see `compose_handle`).
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("tokio runtime: {e}"))?;
    let port = runtime.block_on(async {
        let mut compose = compose_handle();
        compose
            .up()
            .await
            .map_err(|e| format!("starting the compose stack: {e}"))?;
        compose
            .service("app")
            .ok_or("the compose stack has no `app` service")?
            .get_host_port_ipv4(9292)
            .await
            .map_err(|e| format!("reading the app's port: {e}"))
    })?;

    clear_rate_limits()?;

    Ok(Stack { port })
}

/// Clears upstream's failed-password counters. Password auth is rate-limited
/// per IP and per account in Redis, and a warm stack keeps the counts.
///
/// # Errors
///
/// If `redis-cli` can't be run or fails.
pub fn reset_rate_limits() -> Result<(), String> {
    stack();
    clear_rate_limits()
}

/// [`reset_rate_limits`] without booting the stack, for `init_stack`.
fn clear_rate_limits() -> Result<(), String> {
    let out = compose_cli()
        .args(["exec", "-T", "redis", "redis-cli", "EVAL"])
        .arg("for _,k in ipairs(redis.call('keys',ARGV[1])) do redis.call('del',k) end")
        // Upstream stores them through `Redis::Namespace.new :cache`.
        .args(["0", "cache:non_signin_password_auth:*"])
        .output()
        .map_err(|e| format!("clearing rate limits: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "clearing rate limits: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(())
}

/// Redis keys matching `pattern`, whatever namespace upstream puts them in.
///
/// # Panics
///
/// If `redis-cli` can't be run or fails.
#[must_use]
pub fn redis_keys(pattern: &str) -> Vec<String> {
    stack();
    let out = compose_cli()
        .args(["exec", "-T", "redis", "redis-cli", "--raw", "KEYS", pattern])
        .output()
        .expect("running redis-cli");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    // `--raw` prints one blank line when nothing matches.
    let stdout = String::from_utf8_lossy(&out.stdout);
    stdout
        .lines()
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
    stack();
    let mut cmd = compose_cli();
    cmd.args([
        "exec",
        "-T",
        "app",
        "bundle",
        "exec",
        "ruby",
        "/harness/seed.rb",
    ]);
    if options.supporter {
        cmd.arg("--supporter");
    }
    if options.stale {
        cmd.arg("--stale");
    }
    let out = cmd.output().expect("running the seed script");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "seeding failed:\n{}\n{stdout}",
        String::from_utf8_lossy(&out.stderr)
    );
    parse_seed_output(&stdout).unwrap_or_else(|e| panic!("{e}"))
}

/// The harness API base URL, e.g. `http://127.0.0.1:56000/api`.
#[must_use]
pub fn api_url() -> String {
    format!("http://127.0.0.1:{}/api", stack().port)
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

/// Checks that the `docker compose` CLI exists and the daemon answers.
fn preflight(docker: &str, timeout: Duration) -> Result<(), String> {
    let fail = |detail: String| {
        format!(
            "live-backend tests need Docker with the `docker compose` CLI and a running daemon \
             (see backend-harness/README.md): {detail}"
        )
    };
    for args in [
        &["compose", "version"][..],
        &["info", "--format", "{{.ServerVersion}}"],
    ] {
        let command = format!("`{docker} {}`", args.join(" "));
        let mut cmd = Command::new(docker);
        cmd.args(args);
        let out = output_within(&mut cmd, timeout)
            .map_err(|e| fail(format!("{command}: {e}")))?
            .ok_or_else(|| {
                fail(format!(
                    "{command} timed out after {timeout:?}; is the daemon stuck?"
                ))
            })?;
        if !out.status.success() {
            return Err(fail(String::from_utf8_lossy(&out.stderr).trim().to_owned()));
        }
    }
    Ok(())
}

/// Runs `cmd` to completion, or kills it and returns `None` after `timeout`.
/// Meant for commands with little output: a full pipe would block the child.
fn output_within(cmd: &mut Command, timeout: Duration) -> io::Result<Option<Output>> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let deadline = Instant::now() + timeout;
    while child.try_wait()?.is_none() {
        if Instant::now() >= deadline {
            child.kill()?;
            child.wait()?;
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(20));
    }
    child.wait_with_output().map(Some)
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
    use std::fs;

    use super::*;

    #[test]
    fn preflight_reports_missing_docker() {
        let err = preflight("definitely-not-docker-7f3a", PREFLIGHT_TIMEOUT).unwrap_err();
        assert!(err.contains("docker compose"), "{err}");
        assert!(err.contains("backend-harness/README.md"), "{err}");
    }

    #[cfg(unix)]
    #[test]
    fn preflight_times_out_on_a_hung_daemon() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::TempDir::new().unwrap();
        let docker = dir.path().join("docker");
        fs::write(&docker, "#!/bin/sh\nexec sleep 3\n").unwrap();
        fs::set_permissions(&docker, fs::Permissions::from_mode(0o755)).unwrap();

        let start = Instant::now();
        let mut err = String::new();
        // Another thread forking while `fs::write` held the script open makes
        // exec fail with ETXTBSY until that child execs; it clears quickly.
        for _ in 0..50 {
            err = preflight(docker.to_str().unwrap(), Duration::from_millis(300)).unwrap_err();
            if !err.contains("Text file busy") {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "took {:?}",
            start.elapsed()
        );
        assert!(err.contains("timed out"), "{err}");
        assert!(err.contains("backend-harness/README.md"), "{err}");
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

    /// testcontainers' `Drop` runs `docker compose down -v` (and panics
    /// outside a runtime). An init error after `up` must keep the stack and
    /// its logs, and must reach the tests as an `Err`, not a panic.
    #[test]
    fn compose_handle_is_never_torn_down() {
        let _handle = compose_handle(); // dropped at the end of this scope
    }
}
