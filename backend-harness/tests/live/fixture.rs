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

//! The stack fixture: boots the compose stack once per test binary, builds
//! the CLI, and seeds sites.

use std::collections::BTreeSet;
use std::mem::ManuallyDrop;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use std::{env, fs, io, thread};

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
    DEFAULT_FILES.iter().map(|f| f.to_string()).collect()
}

#[derive(Default, Clone, Copy)]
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
    pub fn client(&self) -> Client {
        client_with(Auth::ApiKey(self.api_key.clone()))
    }

    /// A client authenticated with the site's username and password.
    pub fn password_client(&self) -> Client {
        client_with(Auth::Credentials(
            self.username.clone(),
            self.password.clone(),
        ))
    }
}

struct Fixture {
    // Kept alive with the stack: the compose handle belongs to this runtime.
    _runtime: tokio::runtime::Runtime,
    _compose: ManuallyDrop<DockerCompose>,
    port: u16,
    cli: PathBuf,
}

static FIXTURE: OnceLock<Result<Fixture, String>> = OnceLock::new();

/// The stack, booted once per test binary. Every test panics with the same
/// message when setup failed; setup is never retried.
fn fixture() -> &'static Fixture {
    match init_once(&FIXTURE, init_fixture) {
        Ok(f) => f,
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
fn compose_handle() -> ManuallyDrop<DockerCompose> {
    let compose = DockerCompose::with_local_client(&[compose_file()])
        .with_project_name(PROJECT)
        .with_build(true);
    ManuallyDrop::new(match env::var("NEOCITIES_REF") {
        Ok(rev) => compose.with_env("NEOCITIES_REF", rev),
        Err(_) => compose,
    })
}

fn init_fixture() -> Result<Fixture, String> {
    preflight("docker", PREFLIGHT_TIMEOUT)?;
    let cli_build = thread::spawn(build_cli);

    let runtime = tokio::runtime::Runtime::new().map_err(|e| format!("tokio runtime: {e}"))?;
    let (compose, port) = runtime.block_on(async {
        let mut compose = compose_handle();
        compose
            .up()
            .await
            .map_err(|e| format!("starting the compose stack: {e}"))?;
        let port = compose
            .service("app")
            .ok_or("the compose stack has no `app` service")?
            .get_host_port_ipv4(9292)
            .await
            .map_err(|e| format!("reading the app's port: {e}"))?;
        Ok::<_, String>((compose, port))
    })?;

    reset_rate_limits()?;

    let cli = cli_build
        .join()
        .map_err(|_| "the CLI build thread panicked".to_owned())??;
    Ok(Fixture {
        _runtime: runtime,
        _compose: compose,
        port,
        cli,
    })
}

/// Clears upstream's failed-password counters. Password auth is rate-limited
/// per IP and per account in Redis, and a warm stack keeps the counts.
fn reset_rate_limits() -> Result<(), String> {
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

/// Seeds a fresh site with a unique name. Panics with the seed's stderr on
/// failure.
pub fn seed_site(options: SeedOptions) -> SeedSite {
    fixture();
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
    if !out.status.success() {
        panic!(
            "seeding failed:\n{}\n{stdout}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    parse_seed_output(&stdout).unwrap_or_else(|e| panic!("{e}"))
}

/// The harness API base URL, e.g. `http://127.0.0.1:56000/api`.
pub fn api_url() -> String {
    format!("http://127.0.0.1:{}/api", fixture().port)
}

pub fn client_with(auth: Auth) -> Client {
    Client::builder()
        .base_url(api_url())
        .auth(auth)
        .build()
        .expect("building the client")
}

/// Every path the server lists, files and directories, without a leading `/`.
pub fn remote_paths(client: &Client) -> BTreeSet<String> {
    let entries = client.list().expect("listing the site");
    entries
        .into_iter()
        .map(|e| e.path.trim_start_matches('/').to_owned())
        .collect()
}

/// Writes `<dir>/config.toml` with one site.
pub fn write_config(dir: &Path, site: &str, auth: &str, site_path: &Path) -> PathBuf {
    let path = dir.join("config.toml");
    let site_path = site_path.to_string_lossy().replace('\\', "/");
    let toml = format!("[site.\"{site}\"]\nauth = \"{auth}\"\npath = \"{site_path}\"\n");
    fs::write(&path, toml).expect("writing the config");
    path
}

/// The built CLI, pointed at the harness and at `config`.
pub fn cli(config: &Path) -> Command {
    cli_command(&fixture().cli, &api_url(), config)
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
    stdout
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .and_then(|l| serde_json::from_str(l).ok())
        .ok_or_else(|| format!("seed printed no site JSON; stdout was:\n{stdout}"))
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

/// The CLI with the harness's globals; `RUST_LOG` is cleared so a developer's
/// shell can't change the stderr the scenarios assert on.
fn cli_command(program: &Path, api_url: &str, config: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.env_remove("RUST_LOG")
        .arg("--api-url")
        .arg(api_url)
        .arg("--config")
        .arg(config);
    cmd
}

/// Runs `init` at most once; a failure is stored and never retried.
fn init_once<T>(
    cell: &OnceLock<Result<T, String>>,
    init: impl FnOnce() -> Result<T, String>,
) -> &Result<T, String> {
    cell.get_or_init(init)
}

#[test]
fn seed_sites_are_unique() {
    let (a, b) = (
        seed_site(SeedOptions::default()),
        seed_site(SeedOptions::default()),
    );
    assert_ne!(a.username, b.username);
    assert!(a.username.starts_with("lt-") && b.username.starts_with("lt-"));
}

/// Redis keys matching `pattern`, whatever namespace upstream puts them in.
fn redis_keys(pattern: &str) -> Vec<String> {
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

#[test]
fn rate_limit_reset_clears_failed_password_attempts() {
    let site = seed_site(SeedOptions::default());
    let wrong = client_with(Auth::Credentials(site.username.clone(), "wrong".to_owned()));
    assert!(wrong.key().is_err());
    let pattern = "*non_signin_password_auth:*";
    assert!(
        !redis_keys(pattern).is_empty(),
        "the failed attempt wasn't recorded"
    );

    reset_rate_limits().unwrap();
    assert_eq!(redis_keys(pattern), Vec::<String>::new());
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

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
        let out = "warning: some gem noise\n{\"username\":\"lt-0a1b2c3d\",\"password\":\"pw-lt-0a1b2c3d\",\"api_key\":\"k\"}\n";
        let s = parse_seed_output(out).unwrap();
        assert_eq!(
            (s.username.as_str(), s.password.as_str(), s.api_key.as_str()),
            ("lt-0a1b2c3d", "pw-lt-0a1b2c3d", "k")
        );
    }

    #[test]
    fn parse_seed_output_rejects_garbage() {
        assert!(parse_seed_output("NameError: uninitialized constant Site\n").is_err());
        assert!(parse_seed_output("").is_err());
    }

    #[test]
    fn parse_cli_artifact_finds_executable() {
        let json = concat!(
            r#"{"reason":"compiler-artifact","target":{"name":"neocities-client"},"executable":null}"#,
            "\n",
            r#"{"reason":"compiler-artifact","target":{"name":"neocities-deploy"},"executable":"/r/target/debug/neocities-deploy"}"#,
            "\n",
            r#"{"reason":"build-finished","success":true}"#,
            "\n"
        );
        assert_eq!(
            parse_cli_artifact(json),
            Some(PathBuf::from("/r/target/debug/neocities-deploy"))
        );
        assert_eq!(
            parse_cli_artifact(r#"{"reason":"build-finished","success":false}"#),
            None
        );
    }

    #[test]
    fn cli_command_clears_rust_log_and_sets_globals() {
        let cmd = cli_command(
            Path::new("/bin/nd"),
            "http://127.0.0.1:1/api",
            Path::new("/c.toml"),
        );
        assert!(cmd.get_envs().any(|(k, v)| k == "RUST_LOG" && v.is_none()));
        let args: Vec<_> = cmd.get_args().collect();
        assert_eq!(
            args,
            ["--api-url", "http://127.0.0.1:1/api", "--config", "/c.toml"]
        );
    }

    /// testcontainers' `Drop` runs `docker compose down -v` (and panics
    /// outside a runtime). An init error after `up` must keep the stack and
    /// its logs, and must reach the tests as an `Err`, not a panic.
    #[test]
    fn compose_handle_is_never_torn_down() {
        let _handle = compose_handle(); // dropped at the end of this scope
    }

    #[test]
    fn failed_init_runs_once() {
        let cell = OnceLock::new();
        let calls = AtomicUsize::new(0);
        for _ in 0..3 {
            let r: &Result<(), String> = init_once(&cell, || {
                calls.fetch_add(1, Ordering::SeqCst);
                Err("boom".into())
            });
            assert_eq!(r.as_ref().unwrap_err(), "boom");
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
}
