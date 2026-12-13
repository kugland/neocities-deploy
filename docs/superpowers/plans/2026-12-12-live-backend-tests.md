# Live-backend tests Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Test the `neocities-deploy` CLI against the real Neocities backend in containers: pinned on every PR, against upstream `master` twice a week.

**Architecture:** `backend-harness/` holds a Compose stack (app built from a pinned upstream commit, Postgres, Redis), a Ruby seed script, and a standalone test-only Rust crate. Its single test binary starts the stack through a testcontainers-rs `DockerCompose` fixture, builds the CLI, seeds one site per test, and asserts on server state through `neocities-client`. A reusable GitHub workflow runs it from `ci.yml` and on a schedule.

**Tech Stack:** Rust (edition 2024, harness MSRV 1.89), testcontainers 0.29 (`docker-compose` feature), tokio, Docker Compose, Ruby 3.4 (upstream app), GitHub Actions, Renovate, numtide devshell.

**Spec:** `docs/superpowers/specs/2026-12-12-live-backend-tests-design.md`. Read it before starting any task. Its sections are referred to as "spec § <name>".

## Global Constraints

- The product's MSRV stays `rust-version = "1.88.0"`. Don't touch the root `Cargo.toml`, `Cargo.lock`, `nix/package.nix` or the existing test jobs, except for the `ci.yml` edits in Task 5.
- Harness crate manifest values:
  - package `neocities-deploy-live-tests`, `publish = false`, `rust-version = "1.89"`, `edition = "2024"`, `license = "GPL-3.0"`
  - its own empty `[workspace]` table and a committed `Cargo.lock`
  - `autotests = false` and exactly one `[[test]]`: `name = "live"`, `path = "tests/live/main.rs"`
  - no lib or bin target
- The compose project name is exactly `neocities-deploy-live`.
- The upstream pin is the full 40-hex SHA `90478bca9a04e94a718f425b167b3329f4546783`. It's always written as `${NEOCITIES_REF:-90478bca9a04e94a718f425b167b3329f4546783}`, appears exactly 3 times in `compose.yml` (build context, `db`, `redis`), and nowhere else.
- Without Docker, tests **fail and never skip**. No `#[ignore]`, no env-var gate, no Cargo feature.
- Every cargo invocation in scripts, CI and docs uses `--locked`.
- Every new `.rs` file starts with the 17-line GPL header copied verbatim from `deploy/src/main.rs:1-17`.
- Format with `cargo +nightly fmt` (`rustfmt.toml` uses nightly-only options).
- Commit messages are conventional commits (`feat(harness): …`, `test(harness): …`, `ci: …`, `build(nix): …`, `docs(harness): …`).
- Pin actions by full commit SHA with a `# vN` or `# master` comment, reusing the pins already in `.github/workflows/ci.yml`.

## Review Focus

These five failure modes are the most likely to bite someone running the suite. The spec implies each one but no scenario covers it, so each gets its own test in the task named:

1. **Docker is missing or the daemon is down.** Every test should fail quickly with a message naming Docker and `backend-harness/README.md`, not hang, panic obscurely or pass. Covered by `preflight_reports_missing_docker` (Task 2).
2. **Fixture setup fails** (image build, CLI build, boot). It should fail once, and every test should report the same message right away. No test should retry a 60 s+ startup. Covered by `failed_init_runs_once` (Task 2).
3. **Ruby or Bundler print warnings on stdout** before the seed JSON. Seeding should still parse. Covered by `parse_seed_output_takes_last_json_line` (Task 2).
4. **Tests run in parallel on a warm stack** that already holds sites from earlier runs. Seed names must never collide. Covered by `seed_sites_are_unique` (Task 2).
5. **A developer has `RUST_LOG` set in their shell.** That changes the CLI's stderr and breaks scenario 4's assertion. Covered by `cli_command_clears_rust_log_and_sets_globals` (Task 2).

---

### Task 1: Backend harness stack and seed script

**Files:**
- Create: `backend-harness/compose.yml`
- Create: `backend-harness/Dockerfile`
- Create: `backend-harness/config.yml.ci`
- Create: `backend-harness/seed.rb`

**Interfaces:**
- Produces:
  - **The stack:** `docker compose -p neocities-deploy-live -f backend-harness/compose.yml up --build --wait` brings up a healthy `app` with container port `9292` published on an ephemeral `127.0.0.1` port.
  - **The seed command:** `docker compose -p neocities-deploy-live -f backend-harness/compose.yml exec -T app bundle exec ruby /harness/seed.rb [--supporter] [--stale]`. Its last stdout line is `{"username":"lt-<8 hex>","password":"…","api_key":"…"}`, and it exits non-zero on failure.

- [ ] **Step 1: Copy `config.yml.ci`**

Copy `.scratch/live-backend-tests/assets/spike-harness/config.yml.ci` to `backend-harness/config.yml.ci` unchanged. It already points the database at `db` and sets `redis_url`, `redis_proxy` and `sidekiq_url` to `redis://redis:6379`.

- [ ] **Step 2: Write `backend-harness/Dockerfile`**

The Bundler version is read from `Gemfile.lock` at build time (spec § Upstream pin and image):

```dockerfile
FROM ruby:3.4-bookworm
RUN apt-get update && apt-get install -y --no-install-recommends \
    libimlib2-dev libmagic-dev libwebp-dev libpq-dev imagemagick file \
 && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=upstream Gemfile Gemfile.lock ./
RUN gem install bundler -v "$(awk '/^BUNDLED WITH/ { getline; print $1 }' Gemfile.lock)" \
 && bundle install -j"$(nproc)"
COPY --from=upstream . .
```

- [ ] **Step 3: Write `backend-harness/compose.yml`**

Every value is pinned by spec § The compose stack. Keep the comments, which are the spec's required blind-spot notes:

```yaml
# Backend harness for the live-backend tests. See README.md and the spec's
# "Known blind spots". The upstream pin is the NEOCITIES_REF default below
# (3 places, bumped together by Renovate).
services:
  db:
    image: postgres:17
    environment:
      POSTGRES_DB: ci_test
      POSTGRES_PASSWORD: citestpassword
      # Changes with the pin, so a pin change recreates the db empty.
      HARNESS_UPSTREAM_REF: ${NEOCITIES_REF:-90478bca9a04e94a718f425b167b3329f4546783}
    tmpfs: [/var/lib/postgresql/data]
    healthcheck: { test: pg_isready -U postgres, interval: 2s, retries: 30 }
  redis:
    image: redis:7
    environment:
      HARNESS_UPSTREAM_REF: ${NEOCITIES_REF:-90478bca9a04e94a718f425b167b3329f4546783}
    healthcheck: { test: redis-cli ping, interval: 2s, retries: 30 }
  app:
    build:
      dockerfile: Dockerfile
      additional_contexts:
        upstream: "https://github.com/neocities/neocities.git#${NEOCITIES_REF:-90478bca9a04e94a718f425b167b3329f4546783}"
    environment:
      CI: "true" # loads config.yml.ci; skips ClamAV (blind spot)
      RACK_ENV: production # production error shape; see spec "First plan step"
    # No Sidekiq worker service: background jobs are queued, never run (blind spot).
    command: bundle exec puma -b tcp://0.0.0.0:9292 config.ru
    ports: ["127.0.0.1::9292"]
    volumes:
      - ./config.yml.ci:/app/config.yml.ci:ro
      - ./seed.rb:/harness/seed.rb:ro
    healthcheck:
      # A JSON site_not_found proves routing, API code and a DB query work.
      test: ["CMD-SHELL", "curl -s 'http://localhost:9292/api/info?sitename=harness-healthcheck' | grep -q site_not_found"]
      interval: 5s
      retries: 3
      start_period: 60s
      start_interval: 1s
    depends_on:
      db: { condition: service_healthy }
      redis: { condition: service_healthy }
```

- [ ] **Step 4: Write `backend-harness/seed.rb`**

It takes the flags `--supporter` and `--stale`. Upstream's model calls aren't obvious, so here is the body:

```ruby
# Creates one seed site through the real Site model and prints it as JSON.
# Usage: bundle exec ruby /harness/seed.rb [--supporter] [--stale]
require 'json'
require 'securerandom'
require './environment'

DB.loggers.clear
Site.bcrypt_cost = BCrypt::Engine::MIN_COST

name = "lt-#{SecureRandom.hex(4)}"
password = "pw-#{name}"
site = Site.new(username: name, password: password, email: "#{name}@example.com",
                email_confirmed: true)
site.save_changes(validate: true)
site.update(plan_type: 'supporter') if ARGV.include?('--supporter')
updated_at = ARGV.include?('--stale') ? Time.now - (201 * 86_400) : Time.now
site.update(site_updated_at: updated_at)
site.generate_api_key!
puts JSON.generate(username: name, password: password, api_key: site.reload.api_key)
```

- [ ] **Step 5: Build and boot**

Run:

```
docker compose -p neocities-deploy-live -f backend-harness/compose.yml up -d --build --wait
```

Expected: exit 0 within about 2–3 minutes cold, and `docker compose -p neocities-deploy-live ps` shows `app` as `healthy`.

- [ ] **Step 6: Prove production mode serves the API** (spec § First plan step)

Run:

```
P=$(docker compose -p neocities-deploy-live port app 9292 | cut -d: -f2)
curl -s "http://127.0.0.1:$P/api/info?sitename=harness-healthcheck"
```

Expected: JSON with `"result":"error"` and `"error_type":"site_not_found"`.

- [ ] **Step 7: Prove seeding and API-key auth**

Run:

```
S=$(docker compose -p neocities-deploy-live -f backend-harness/compose.yml exec -T app bundle exec ruby /harness/seed.rb | tail -n1)
echo "$S"
K=$(jq -r .api_key <<<"$S")
curl -s -H "Authorization: Bearer $K" "http://127.0.0.1:$P/api/info"
```

Expected:
- `$S` matches `{"username":"lt-[0-9a-f]{8}","password":"pw-lt-…","api_key":"…"}`.
- The info call returns `"result":"success"`, with `sitename` equal to the seeded username and `"supporter":false`.

- [ ] **Step 8: Prove the `--supporter` and `--stale` options**

Seed with `--supporter`, then call info with its key. Expected: `"supporter":true`.

Seed with `--stale`, then run `curl -s -u "<username>:<password>" "http://127.0.0.1:$P/api/key"`. Expected: `"error_type":"invalid_auth"`.

- [ ] **Step 9: Fallback, only if Steps 5–8 fail because of `RACK_ENV=production`**

1. Set `RACK_ENV: development` and change its comment to `# production mode didn't boot; SQL logging and HTML 500s are blind spots`.
2. In the spec, under "Known blind spots", reword the `development` bullet from conditional to confirmed.
3. Re-run Steps 5–8.

If `development` fails too, stop and report.

- [ ] **Step 10: Prove a pin change recreates state**

Run:

```
NEOCITIES_REF=0000000000000000000000000000000000000000 docker compose -f backend-harness/compose.yml config | grep -c 'HARNESS_UPSTREAM_REF: "*0\{40\}'
```

Expected: `2`.

- [ ] **Step 11: Tear down and commit**

```bash
docker compose -p neocities-deploy-live down -v
git add backend-harness/compose.yml backend-harness/Dockerfile backend-harness/config.yml.ci backend-harness/seed.rb
git commit -m "feat(harness): add the Neocities backend compose stack and seed script"
```

---

### Task 2: Test crate and fixture

**Files:**
- Create: `backend-harness/Cargo.toml`
- Create: `backend-harness/Cargo.lock` (generated)
- Create: `backend-harness/tests/live/main.rs`
- Create: `backend-harness/tests/live/fixture.rs`
- Create: `backend-harness/tests/live/contract.rs`
- Modify: `.gitignore` (add `/backend-harness/target`)

**Interfaces:**
- Consumes: the stack and the seed command from Task 1.
- Produces, in `tests/live/fixture.rs` (`pub` within the test crate):
  - `pub const DEFAULT_FILES: [&str; 5] = ["index.html", "neocities.png", "not_found.html", "robots.txt", "style.css"];`
  - `pub const NOT_HOSTABLE_ON_FREE: (&str, &[u8])`. The path is `"tool.exe"`. The bytes are binary (non-text) content, e.g. a 16-byte ELF header `b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0"`. Upstream rejects it for free sites because `exe` isn't an allowed extension and the content isn't text.
  - `pub fn default_files() -> BTreeSet<String>`
  - `#[derive(Default, Clone, Copy)] pub struct SeedOptions { pub supporter: bool, pub stale: bool }`
  - `#[derive(Debug, Clone, Deserialize)] pub struct SeedSite { pub username: String, pub password: String, pub api_key: String }`
  - `impl SeedSite { pub fn client(&self) -> Client; pub fn password_client(&self) -> Client }`. Both use `api_url()`. The first authenticates with `Auth::ApiKey`, the second with `Auth::Credentials`.
  - `pub fn seed_site(options: SeedOptions) -> SeedSite`. It panics with the seed's stderr on failure.
  - `pub fn api_url() -> String`, which returns `http://127.0.0.1:<port>/api`.
  - `pub fn client_with(auth: Auth) -> Client`
  - `pub fn remote_paths(client: &Client) -> BTreeSet<String>`: every `list` entry's path, files and directories, without a leading `/`.
  - `pub fn write_config(dir: &Path, site: &str, auth: &str, site_path: &Path) -> PathBuf`. It writes `<dir>/config.toml` containing `[site."<site>"]`, `auth = "<auth>"` and `path = "<site_path with / separators>"`.
  - `pub fn cli(config: &Path) -> std::process::Command`: `cli_command(<built CLI>, &api_url(), config)`.
- Private, but unit-tested:
  - `fn preflight(docker: &str) -> Result<(), String>`
  - `fn parse_seed_output(stdout: &str) -> Result<SeedSite, String>`
  - `fn parse_cli_artifact(cargo_json: &str) -> Option<PathBuf>`
  - `fn cli_command(program: &Path, api_url: &str, config: &Path) -> Command`
  - `fn init_once<T>(cell: &OnceLock<Result<T, String>>, init: impl FnOnce() -> Result<T, String>) -> &Result<T, String>`

- [ ] **Step 1: Write `backend-harness/Cargo.toml`, generate the lockfile, and ignore `target`**

Package values come from Global Constraints. Use `[dev-dependencies]`:
- `neocities-client = { path = "../client" }`
- `testcontainers = { version = "0.29", features = ["docker-compose"] }`
- `tokio = { version = "1", features = ["rt-multi-thread"] }`, adding whatever features testcontainers' compose API needs
- `serde = { version = "1.0.200", features = ["derive"] }`
- `serde_json = "1.0.149"`
- `sha1 = "0.11.0"`
- `tempfile = "3.10.1"`

Parse cargo's JSON by hand with `serde_json`. Don't add `escargot`.

Run `cargo generate-lockfile --manifest-path backend-harness/Cargo.toml`, then add `/backend-harness/target` to `.gitignore`.

Expected: `backend-harness/Cargo.lock` exists, and `git status` doesn't list `backend-harness/target`.

- [ ] **Step 2: Write the failing unit tests** in `fixture.rs` under `#[cfg(test)] mod tests`

```rust
#[test]
fn preflight_reports_missing_docker() {
    let err = preflight("definitely-not-docker-7f3a").unwrap_err();
    assert!(err.contains("docker compose"), "{err}");
    assert!(err.contains("backend-harness/README.md"), "{err}");
}

#[test]
fn parse_seed_output_takes_last_json_line() {
    let out = "warning: some gem noise\n{\"username\":\"lt-0a1b2c3d\",\"password\":\"pw-lt-0a1b2c3d\",\"api_key\":\"k\"}\n";
    let s = parse_seed_output(out).unwrap();
    assert_eq!((s.username.as_str(), s.password.as_str(), s.api_key.as_str()),
               ("lt-0a1b2c3d", "pw-lt-0a1b2c3d", "k"));
}

#[test]
fn parse_seed_output_rejects_garbage() {
    assert!(parse_seed_output("NameError: uninitialized constant Site\n").is_err());
    assert!(parse_seed_output("").is_err());
}

#[test]
fn parse_cli_artifact_finds_executable() {
    let json = concat!(
        r#"{"reason":"compiler-artifact","target":{"name":"neocities-client"},"executable":null}"#, "\n",
        r#"{"reason":"compiler-artifact","target":{"name":"neocities-deploy"},"executable":"/r/target/debug/neocities-deploy"}"#, "\n",
        r#"{"reason":"build-finished","success":true}"#, "\n");
    assert_eq!(parse_cli_artifact(json), Some(PathBuf::from("/r/target/debug/neocities-deploy")));
    assert_eq!(parse_cli_artifact(r#"{"reason":"build-finished","success":false}"#), None);
}

#[test]
fn cli_command_clears_rust_log_and_sets_globals() {
    let cmd = cli_command(Path::new("/bin/nd"), "http://127.0.0.1:1/api", Path::new("/c.toml"));
    assert!(cmd.get_envs().any(|(k, v)| k == "RUST_LOG" && v.is_none()));
    let args: Vec<_> = cmd.get_args().collect();
    assert_eq!(args, ["--api-url", "http://127.0.0.1:1/api", "--config", "/c.toml"]);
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
```

`main.rs` declares `mod fixture;` and `mod contract;`. `contract.rs` is empty for now, apart from the header.

- [ ] **Step 3: Run the unit tests and confirm they fail**

Run: `cargo test --locked --manifest-path backend-harness/Cargo.toml fixture::tests`

Expected: a compile failure naming the missing functions.

- [ ] **Step 4: Implement the private helpers**

- **`preflight`:**
  - Run `<docker> compose version`, then `<docker> info --format '{{.ServerVersion}}'`, which contacts the daemon.
  - On a spawn error or a non-zero exit, return `Err` with the message `live-backend tests need Docker with the `docker compose` CLI and a running daemon (see backend-harness/README.md): <detail>`, where `<detail>` is the io error or stderr.
- **`parse_seed_output`:** deserialize the last non-empty line. Any other input is an `Err` that includes the full stdout.
- **`parse_cli_artifact`:** take the `executable` of the last `compiler-artifact` line whose `target.name == "neocities-deploy"` and whose `executable` is non-null.
- **`cli_command`:** `env_remove("RUST_LOG")` plus exactly those four args, in that order.
- **`init_once`:** `cell.get_or_init(init)`. Storing a `Result` is the point: a failed init is never retried.

- [ ] **Step 5: Run the unit tests and confirm they pass**

Run: `cargo test --locked --manifest-path backend-harness/Cargo.toml fixture::tests`

Expected: 6 passed.

- [ ] **Step 6: Write the first live tests**

Add to `fixture.rs` (outside `mod tests`, so it hits the stack):

```rust
#[test]
fn seed_sites_are_unique() {
    let (a, b) = (seed_site(SeedOptions::default()), seed_site(SeedOptions::default()));
    assert_ne!(a.username, b.username);
    assert!(a.username.starts_with("lt-") && b.username.starts_with("lt-"));
}
```

Add to `contract.rs`:

```rust
mod info {
    #[test]
    fn sitename_is_seed_username() {
        let site = seed_site(SeedOptions::default());
        assert_eq!(site.client().info().unwrap().sitename, site.username);
    }
}
mod list {
    #[test]
    fn fresh_site_lists_default_files() {
        let site = seed_site(SeedOptions::default());
        assert_eq!(remote_paths(&site.client()), default_files());
    }
}
```

- [ ] **Step 7: Implement the fixture and the public API**

Store `static FIXTURE: OnceLock<Result<Fixture, String>>` and access it through `init_once`. A private `fn fixture() -> &'static Fixture` panics with the stored message on `Err`.

`struct Fixture` holds a `tokio::runtime::Runtime`, the `DockerCompose`, `port: u16` and `cli: PathBuf`.

Init order:
1. `preflight("docker")?`.
2. Spawn a `std::thread` that runs `$CARGO` (default `cargo`):

   ```
   build --locked -p neocities-deploy --manifest-path <CARGO_MANIFEST_DIR>/../Cargo.toml --message-format=json
   ```

   It feeds stdout to `parse_cli_artifact`. A failed build is an `Err` that includes cargo's stderr.
3. On the runtime, `block_on` `DockerCompose::with_local_client(&[<CARGO_MANIFEST_DIR>/compose.yml])`:
   - `.with_project_name("neocities-deploy-live")`
   - `.with_build(true)`
   - `.with_env("NEOCITIES_REF", v)` when `NEOCITIES_REF` is set
   - then `.up()`
4. Read the port with `service("app")` and `get_host_port_ipv4(9292)`.
5. Clear the rate-limit keys:

   ```
   docker compose -p neocities-deploy-live -f <compose.yml> exec -T redis redis-cli EVAL "for _,k in ipairs(redis.call('keys',ARGV[1])) do redis.call('del',k) end" 0 'non_signin_password_auth:*'
   ```

6. Join the CLI build thread.

`seed_site` runs the Task 1 seed command through `std::process::Command`, adding `--supporter` or `--stale` per the options, and parses stdout with `parse_seed_output`. It doesn't use testcontainers' exec, so every test thread can seed in parallel without the runtime.

Check testcontainers 0.29's exact signatures on docs.rs. The calls above are the ones to use.

- [ ] **Step 8: Run the whole suite cold, then warm**

Run `cargo test --locked --manifest-path backend-harness/Cargo.toml` twice.

Expected:
- Both runs report 9 passed.
- The first run includes the image build.
- The second run doesn't reboot the stack: the `app` container's `docker compose -p neocities-deploy-live ps` "Created" time is unchanged.

- [ ] **Step 9: Prove fail-fast without a daemon**

Run: `DOCKER_HOST=unix:///nonexistent.sock cargo test --locked --manifest-path backend-harness/Cargo.toml`

Expected:
- the 6 unit tests pass
- every live test FAILS with the preflight message
- no test is reported as ignored
- the run finishes in seconds

- [ ] **Step 10: Lint, format and commit**

Run:
- `cargo clippy --locked --manifest-path backend-harness/Cargo.toml --all-targets -- --deny warnings`
- `cargo +nightly fmt --manifest-path backend-harness/Cargo.toml --all -- --check`

Expected: both clean.

```bash
git add .gitignore backend-harness/Cargo.toml backend-harness/Cargo.lock backend-harness/tests
git commit -m "feat(harness): add the live-backend test crate and its stack fixture"
```

---

### Task 3: Per-endpoint contract checks

**Files:**
- Modify: `backend-harness/tests/live/contract.rs`

**Interfaces:**
- Consumes, from Task 2's `fixture`:
  - `seed_site`, `SeedOptions`, `SeedSite::{client, password_client}`
  - `client_with`, `remote_paths`, `default_files`
  - `NOT_HOSTABLE_ON_FREE`
- Produces: nothing used later.

These tests pin existing server behaviour, so they should pass as soon as they're written. If one fails, that's a finding. Stop and report it with the server's response. Don't bend the assertion to fit.

- [ ] **Step 1: Add an error-kind helper and the tests**

Add a private `fn api_kind<T: std::fmt::Debug>(r: neocities_client::Result<T>) -> ErrorKind`. It returns `kind` from `Err(Error::Api { kind, .. })` and panics with the value otherwise. Every API call below goes through the site's API-key `client()`, unless the test says otherwise.

| Module and test | Setup | Assertion |
| --- | --- | --- |
| `list::entries_report_directories_sizes_and_sha1` | Upload `("d/x.txt", b"hello live\n")`. | `d` has `is_directory == true` and `size == None`. `d/x.txt` has `size == Some(11)` and `sha1_hash` equal to the lowercase hex SHA-1 of the bytes (computed with `sha1`). |
| `upload::mixed_batch_is_rejected_whole` | Upload `("ok.html", b"<p>ok</p>")` and `NOT_HOSTABLE_ON_FREE` in one call. | `api_kind(..) == ErrorKind::InvalidFileType`, and `remote_paths == default_files()`. |
| `delete::missing_file_is_missing_files` | Delete `["no-such-file.html"]`. | `MissingFiles` |
| `delete::index_html_cannot_be_deleted` | Delete `["index.html"]`. | `CannotDeleteIndex`, and `index.html` is still in `remote_paths`. |
| `delete::directory_is_deleted_recursively` | Upload `dir/a.html` and `dir/b/c.html`, then delete `["dir"]` (`Ok`). | No path in `remote_paths` equals `dir` or starts with `dir/`. |
| `auth::bad_api_key_is_invalid_auth` | No seed. Call `client_with(Auth::ApiKey("0".repeat(32))).info()`. | `InvalidAuth` |
| `key::stale_site_password_is_invalid_auth` | `seed_site(SeedOptions { stale: true, ..Default::default() })`, then `password_client().key()`. | `InvalidAuth` |

- [ ] **Step 2: Run them and confirm they pass**

Run: `cargo test --locked --manifest-path backend-harness/Cargo.toml contract::`

Expected: 9 passed (7 new plus the 2 from Task 2).

- [ ] **Step 3: Lint, format and commit**

Run the clippy and fmt commands from Task 2, Step 10. Expected: clean.

```bash
git add backend-harness/tests/live/contract.rs
git commit -m "test(harness): add per-endpoint contract checks against the live backend"
```

---

### Task 4: CLI scenarios

**Files:**
- Create: `backend-harness/tests/live/scenarios.rs`
- Modify: `backend-harness/tests/live/main.rs` (add `mod scenarios;`)

**Interfaces:**
- Consumes, from Task 2's `fixture`:
  - `seed_site`, `SeedOptions`, `SeedSite`
  - `cli`, `write_config`, `remote_paths`
  - `NOT_HOSTABLE_ON_FREE`
- Private helpers in `scenarios.rs`:
  - `fn write_tree(root: &Path, files: &[(&str, &[u8])])`, which creates parent directories.
  - `fn local_paths(root: &Path) -> BTreeSet<String>`: every file **and** directory under `root`, relative and `/`-separated. That's the same shape as `remote_paths`.
  - `fn deploy(site: &SeedSite, root: &Path) -> std::process::Output`. It writes a config with `auth = site.api_key` and `path = root` into its own `tempfile::TempDir`, then runs `cli(config).arg("deploy")`.

Like Task 3, these pin existing behaviour. A failure is a finding to report, not an assertion to change.

- [ ] **Step 1: Write the six scenarios** (spec § CLI scenarios)

Every tree includes `index.html`. Every `deploy` call is asserted with `assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr))`.

| Test | Steps | Assertions |
| --- | --- | --- |
| `deploy_mirrors_tree` | Tree: `index.html`, `style.css`, `sub/page.html`. Deploy. | `remote_paths == local_paths`. `neocities.png`, `not_found.html` and `robots.txt` are gone. |
| `redeploy_unchanged_writes_nothing` | Deploy, then capture each file's `path → updated_at` from `list`. Sleep 1100 ms (`updated_at` has one-second resolution). Deploy again. | The map is identical. |
| `redeploy_syncs_changes` | Tree: `index.html`, `a.html`, `b.html`, `old/x.html`. Deploy. Then rewrite `a.html` with new bytes, remove `b.html` and `old/`, add `new/deep/y.html`, and deploy again. | `remote_paths == local_paths`. Neither `old` nor `old/x.html` is present. `a.html`'s remote `sha1_hash` changed between the two deploys. |
| `free_site_rejected_type_is_skipped` | Tree: `index.html`, `style.css`, and `NOT_HOSTABLE_ON_FREE`. Deploy. | Exit 0. `remote_paths == {index.html, style.css}`. stderr contains `tool.exe`. |
| `supporter_site_hosts_that_type` | The same tree on `seed_site(SeedOptions { supporter: true, ..Default::default() })`. Deploy. | `remote_paths == local_paths`, which includes `tool.exe`. |
| `key_swaps_password_for_api_key` | Write a config with `auth = "<username>:<password>"` and run `cli(cfg).arg("key")`. Then run `cli(cfg).arg("list")`. | `key` succeeds. The config file contains `auth = "<site.api_key>"` (the server returns the seed's existing key) and no longer contains the password. `list` succeeds, and its stdout contains `index.html`. |

- [ ] **Step 2: Run them and confirm they pass**

Run: `cargo test --locked --manifest-path backend-harness/Cargo.toml scenarios::`

Expected: 6 passed.

- [ ] **Step 3: Run the full suite and time it**

Run: `time cargo test --locked --manifest-path backend-harness/Cargo.toml` against the warm stack.

Expected: 22 passed (6 unit, 1 fixture, 9 contract, 6 scenarios). Note the wall time of the test phase for Task 5's budget check. The spec targets about a minute.

- [ ] **Step 4: Lint, format and commit**

Run the clippy and fmt commands from Task 2, Step 10. Expected: clean.

```bash
git add backend-harness/tests/live/main.rs backend-harness/tests/live/scenarios.rs
git commit -m "test(harness): add CLI scenarios against the live backend"
```

---

### Task 5: CI workflow and Renovate

**Files:**
- Create: `.github/workflows/live-backend.yml`
- Modify: `.github/workflows/ci.yml`:
  - the `ci-gate` `needs` list (line 62)
  - a new `live-backend` job after `sanity-checks`
  - a fmt step in `sanity-checks` after "Check formatation" (line 138)
  - the `draft-release` `needs` (line 309)
  - the `publish-lib` `needs` (line 329)
- Modify: `renovate.json`

**Interfaces:**
- Consumes: the suite command and project name from Tasks 1–4.
- Produces: the job id `live-backend`, which CI Gate and the release jobs depend on.

- [ ] **Step 1: Write `.github/workflows/live-backend.yml`** (spec § CI)

- `name: Live backend`.
- **Triggers:**
  - `workflow_call: {}`
  - `schedule: [{ cron: "17 5 * * 2,5" }]`
  - `workflow_dispatch` with input `drift` (boolean, default `true`, description "Build upstream master instead of the pin")
- **No top-level `concurrency`.** Add a comment saying why: inside a called workflow `github.workflow` is the caller's.
- Top-level `permissions: contents: read`.
- **One job, `live-backend`:**
  - `name: "Live backend"`, `runs-on: ubuntu-latest`, `timeout-minutes: 15`.
  - `env: DRIFT: ${{ github.event_name == 'schedule' || (github.event_name == 'workflow_dispatch' && inputs.drift == true) }}`
  - **Steps:**
    1. `actions/checkout` (pin from `ci.yml`).
    2. `dtolnay/rust-toolchain` with `toolchain: stable` and `components: clippy` (pin from `ci.yml`).
    3. `if: env.DRIFT == 'true'`: set `NEOCITIES_REF` to the SHA from `git ls-remote https://github.com/neocities/neocities refs/heads/master | cut -f1`, failing if it isn't 40 hex characters, and write it to `$GITHUB_ENV`. Also set `PIN` to `grep -oE 'NEOCITIES_REF:-[0-9a-f]{40}' backend-harness/compose.yml | head -1 | cut -d- -f2`, also written to `$GITHUB_ENV`.
    4. `cargo test --locked --manifest-path backend-harness/Cargo.toml`.
    5. `cargo clippy --locked --manifest-path backend-harness/Cargo.toml --all-targets -- --deny warnings`.
    6. `if: failure()`: `docker compose -p neocities-deploy-live logs --no-color --timestamps`.
    7. `if: always() && env.DRIFT == 'true'`: append to `$GITHUB_STEP_SUMMARY` the resolved `$NEOCITIES_REF` and `https://github.com/neocities/neocities/compare/$PIN...$NEOCITIES_REF`.

- [ ] **Step 2: Edit `ci.yml`**

- **New job:**

  ```yaml
  live-backend:
    needs: [dedupe, changes]
    if: ${{ !cancelled() && needs.dedupe.outputs.skip != 'true' && needs.changes.outputs.code == 'true' }}
    uses: ./.github/workflows/live-backend.yml
    permissions:
      contents: read
  ```

- **`ci-gate`:** `needs: [dedupe, changes, sanity-checks, nix-build, test-and-build, live-backend]`.
- **`draft-release` and `publish-lib`:** `needs: [test-and-build, live-backend]`.
- **`sanity-checks`:** after "Check formatation", add a step named "Check harness formatation" that runs `cargo fmt --manifest-path backend-harness/Cargo.toml --all -- --check`. The job's toolchain is already nightly.

- [ ] **Step 3: Edit `renovate.json`**

Add the custom manager:

```json
"customManagers": [
  {
    "customType": "regex",
    "description": "Upstream pin of the backend harness (3 occurrences, bumped together)",
    "managerFilePatterns": ["/^backend-harness/compose\\.yml$/"],
    "matchStrings": ["NEOCITIES_REF:-(?<currentDigest>[0-9a-f]{40})"],
    "currentValueTemplate": "master",
    "depNameTemplate": "neocities/neocities",
    "packageNameTemplate": "https://github.com/neocities/neocities",
    "datasourceTemplate": "git-refs"
  }
]
```

Append two packageRules **after** the existing ones, so they override the automerge rules:
- **The pin:** `matchDepNames: ["neocities/neocities"]`, `minimumReleaseAge: null`, `schedule: ["before 6am on monday"]`, `automerge: false`. Description: `git-refs has no timestamps, so the global soak would hold this forever; a human judges every upstream bump`.
- **The harness images:** `matchManagers: ["docker-compose", "dockerfile"]`, `matchFileNames: ["backend-harness/**"]`, `automerge: false`. Description: `Images under the backend change the backend; merge by hand`.

`matchManagers` narrows the spec's `matchFileNames: ["backend-harness/**"]` on purpose. Without it the rule would also stop automerge for the crate's Cargo dependencies, which the spec says follow the global rules.

- [ ] **Step 4: Validate**

Run:
- `, actionlint .github/workflows/ci.yml .github/workflows/live-backend.yml`
- `npx --yes --package renovate -- renovate-config-validator renovate.json`

Expected: actionlint prints nothing and exits 0. The validator reports the config as valid.

- [ ] **Step 5: Commit**

```bash
git add .github/workflows/live-backend.yml .github/workflows/ci.yml renovate.json
git commit -m "ci: run the live-backend tests on PRs and against upstream master twice a week"
```

- [ ] **Step 6: Check the budget on the first PR run** (after the branch is pushed, with the user's go-ahead)

Expected:
- The "Live backend" job is green, and CI Gate lists `live-backend: success`.
- The job takes about 5 minutes or less.

If it takes longer, apply the levers in spec § Budget in order, starting with a background `docker compose -p neocities-deploy-live -f backend-harness/compose.yml build` step before the test step. Record the measured time in the PR description.

---

### Task 6: Devshell commands and harness README

**Files:**
- Modify: `nix/develop.nix` (the `commands` list)
- Create: `backend-harness/README.md`

**Interfaces:**
- Consumes: the suite command and project name.
- Produces: the devshell commands `live-test` and `live-down`.

- [ ] **Step 1: Add the commands**

Append to `commands`:
- **`live-test`:**
  - `command = "cargo test --locked --manifest-path \"$PRJ_ROOT/backend-harness/Cargo.toml\" \"$@\"";`
  - `help = "Run the live-backend tests (needs Docker; see backend-harness/README.md)";`
- **`live-down`:**
  - `command = "docker compose -p neocities-deploy-live down -v";`
  - `help = "Remove the live-backend stack and its data (see backend-harness/README.md)";`

No packages are added.

- [ ] **Step 2: Verify the devshell**

Run:
- `nix develop -c menu | grep -E 'live-(test|down)'`
- `nix flake check -L`

Expected: both commands are listed with their help text, and the flake check passes.

- [ ] **Step 3: Write `backend-harness/README.md`** (spec § Local development)

Sections:
1. **What this is:** live-backend vs mock tests, with a link to the spec.
2. **Prerequisites:** the Docker daemon and the `docker compose` CLI. Cover NixOS (`virtualisation.docker.enable` or rootless), Docker Engine, and Docker Desktop, colima or OrbStack. Podman is unsupported.
3. **Running:** `live-test` in the devshell, or `cargo test --locked --manifest-path backend-harness/Cargo.toml`. A filter argument narrows the run, e.g. `live-test contract::`. nextest is unsupported.
4. **First run and pin bumps:** a 70–100 s cold image build. Warm reruns reuse the stack, and data persists until the pin changes.
5. **Resetting and logs:** `live-down`, and `docker compose -p neocities-deploy-live logs`.
6. **Another upstream commit:** `NEOCITIES_REF=<full 40-hex sha> live-test`.
7. **Seeding by hand:** the Task 1 seed command.
8. **Known blind spots:** a link to the spec section.
9. **Adding a test:** the spec's rule. A live test earns its place only if it checks a server behaviour or contract that a mock can't.

- [ ] **Step 4: Commit**

```bash
git add nix/develop.nix backend-harness/README.md
git commit -m "build(nix): add live-test and live-down devshell commands; document the harness"
```
