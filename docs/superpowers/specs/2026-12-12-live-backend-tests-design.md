# Live-backend tests: design

Date: 2026-12-12. Assembled from the map `.scratch/live-backend-tests/map.md` and its 11 resolved tickets. Each section links the ticket that holds the reasoning. Where a later ticket amended an earlier one, this spec states the final position.

## Goal

Test `neocities-deploy` against the real Neocities backend running in containers, so that regressions in how the client and the server work together show up in CI. There are two modes:

- **Pinned** (every PR, push and tag): the backend is built from a fixed upstream commit, so a red run means our code broke.
- **Drift** (scheduled): the backend is built from upstream `master`, so a red run means upstream changed something we depend on.

The existing mockito tests stay. Live tests add only what a mock can't check.

## Vocabulary

- **Mock tests:** the existing mockito-based tests in `deploy/tests/`.
- **Live-backend tests:** tests against a real Neocities server running in containers.
- **Backend harness:** the Compose stack (app, Postgres, Redis) and its config.
- **Seed site:** a site created directly in the backend for a single test. It has a fresh `site_updated_at` and an API key.
- **Upstream pin:** the neocities/neocities commit the harness builds from.

These terms describe test infrastructure, so they stay out of `CONTEXT.md`.

## Layout

Everything lives in one root-level directory, `backend-harness/`. It sits outside `client/` and `deploy/`, so the published crate, the root workspace, the Nix package fileset and the existing CI jobs never see it ([Where does the backend harness live?](../../../.scratch/live-backend-tests/issues/01-where-the-harness-lives.md)).

```
backend-harness/
├── README.md             contributor docs
├── compose.yml           the only definition of the stack; holds the upstream pin
├── Dockerfile            app image, built on top of the upstream checkout
├── config.yml.ci         upstream's config.yml.ci, pointed at the compose services
├── seed.rb               creates seed sites through the real Site model
├── Cargo.toml            standalone crate and workspace
├── Cargo.lock            committed
└── tests/live/
    ├── main.rs           the single test binary
    ├── fixture.rs        stack, CLI build, seed_site()
    ├── scenarios.rs      CLI scenarios
    └── contract.rs       per-endpoint contract checks
```

The module split under `tests/live/` is a suggestion. The single `[[test]]` target is required.

Changes to existing files:

- `.gitignore`: add `/backend-harness/target`.
- `.github/workflows/ci.yml` and a new `.github/workflows/live-backend.yml` (see [CI](#ci)).
- `renovate.json` (see [Upstream pin and image](#upstream-pin-and-image)).
- `nix/develop.nix` (see [Local development](#local-development)).

## The test crate

From [What do live-backend tests drive, and how are they switched on?](../../../.scratch/live-backend-tests/issues/05-what-tests-drive-and-gating.md):

- Package `neocities-deploy-live-tests`, with its own `[workspace]` table, `publish = false` and `rust-version = "1.89"`. It depends on `neocities-client = { path = "../client" }` and on testcontainers (feature `docker-compose`).
- The product's MSRV stays at 1.88. The root lockfile, the Nix package and the existing CI jobs don't change. The 1.89 requirement and the roughly 72 testcontainers crates stay inside this crate (ADR 0001 and its amendment).
- `autotests = false`, a single `[[test]] name = "live"` at `tests/live/main.rs`, and no lib or bin target. Keeping everything in one binary is what makes "one stack per run" hold.
- **Nothing switches it on at runtime.** A plain `cargo test` at the root, the cross and macOS matrix, and the Nix check phase never build the crate. To run it: `backend-harness/sync-lock.sh && cargo test --locked --manifest-path backend-harness/Cargo.toml`. The sync script absorbs product changes (version bumps, client dependency changes) that would trip `--locked`, and pins the client's runtime crates to the product's locked versions. There's no env var, `#[ignore]` or feature flag.
- **Without Docker or `docker compose`, it fails and never skips.** The error message names what's missing. A skip would show up as green in CI without testing anything.
- **Roles:**
  - The CLI binary is the thing under test.
  - The `neocities-client` library reads server state after a CLI run (`list`, `info`) and runs the per-endpoint contract checks.
  - CLI output is never parsed to find out server state.
- Running under nextest (one process per test) is unsupported.

## Stack lifecycle and fixture

From [Who starts the stack?](../../../.scratch/live-backend-tests/issues/04-who-starts-the-stack.md), amended by tickets 05 and 07. The rationale is in [ADR 0001](../../adr/0001-live-backend-tests-start-their-own-stack.md).

- **The tests start the stack** through a testcontainers-rs `DockerCompose` fixture running `backend-harness/compose.yml`. Nothing can point the tests at a backend they didn't start, because seeding needs the compose project.
- **One stack per run.** The fixture is a `OnceLock` static. The single test binary means one process, which means one run.
- **It uses a fixed, reused compose project, `neocities-deploy-live`.** Running `up` against a warm stack does nothing, so local reruns skip the roughly 20 s boot. Nothing tears the stack down automatically: CI throws its VM away, and locally you run `live-down`.
- **The app port is ephemeral** on loopback (`127.0.0.1::9292`). The fixture reads it with `compose.service("app")?.get_host_port_ipv4(9292)` and passes `--api-url http://127.0.0.1:<port>/api` to the CLI.
- **The fixture owns a dedicated tokio runtime**, stored in the same static, and calls `block_on` internally. Tests are plain blocking `#[test]` functions. Two reasons:
  - testcontainers' compose `Drop` panics outside a runtime.
  - The Docker client's connection tasks die with the runtime that created them.
- **The fixture builds the CLI binary** once, inside the `OnceLock` and in parallel with the stack boot:

  ```
  $CARGO build --locked -p neocities-deploy --manifest-path <repo>/Cargo.toml --message-format=json
  ```

  It reads the executable path from the JSON output, either by hand or with `escargot` (the plan chooses). There's no override for testing a prebuilt binary.
- **Once per run, after `up`,** the fixture clears the Redis keys `non_signin_password_auth:*` with one `redis-cli` exec, so earlier password failures can't trip the rate limit.
- **Readiness:** the `app` service has a healthcheck with `start_period` and `start_interval` set. That makes testcontainers' `--wait` (hard-coded to 60 s) mean "API ready", not just "container started".
  - The check requests `GET /api/info?sitename=<a name no seed can produce>`. Upstream answers that with a JSON 400 `site_not_found` (`app/api.rb`), which proves that routing, the API code and a DB query all work.
  - So the check must accept that response by looking for `"site_not_found"` in the body. `curl -f` is wrong here, because it rejects the 400.
- **The image build doesn't count against the 60 s wait.** Only the boot does. The plan checks that environment variables such as `NEOCITIES_REF` reach Compose's interpolation through testcontainers' child process.

## The compose stack

From tickets 04, 06, 07 and 10. Start from the spike's files in `.scratch/live-backend-tests/assets/spike-harness/`.

- **`db`:** `postgres:17` with a `pg_isready` healthcheck. Its data directory is a `tmpfs`.
- **`redis`:** `redis:7` with a `redis-cli ping` healthcheck. Its `/data` is a `tmpfs` too, or the image's volume would survive recreation.
- **`app`:**
  - **Build:** our `Dockerfile`, with the upstream source as a named git-URL build context:

    ```yaml
    additional_contexts:
      upstream: "https://github.com/neocities/neocities.git#${NEOCITIES_REF:-<40-hex sha>}"
    ```

  - **Environment:** `CI: "true"` and `RACK_ENV: production`, each with a one-line comment pointing to [Known blind spots](#known-blind-spots).
  - **Command:** `bundle exec puma -b tcp://0.0.0.0:9292 config.ru`.
  - **Port:** `127.0.0.1::9292`.
  - **Healthcheck:** the `/api/info` check described under [Stack lifecycle and fixture](#stack-lifecycle-and-fixture).
  - **Startup order:** waits for healthy `db` and `redis`.
  - **Harness files** are copied into the image (`/app/config.yml.ci`, `/harness/seed.rb`), not bind-mounted. A mount's source is the checkout's path, so each worktree would give `app` a different config and recreate it under another worktree's run.
- **No Sidekiq worker service.** The file says so in a comment.
- **Recreating state when the pin changes:** `db` and `redis` both set `HARNESS_UPSTREAM_REF: ${NEOCITIES_REF:-<same sha>}`. A pin change alters their config, so Compose recreates them empty. Otherwise, going back to an older pin would boot the app against migrations it doesn't know. Data persists across runs with the same pin.
- **`config.yml.ci`:** upstream's file, with the database host set to `db`, plus `redis_url`, `redis_proxy` and `sidekiq_url` pointing at `redis`. This is what the spike used.
- **The app runs its migrations at boot** (`environment.rb`), so no migration step is needed.

## Upstream pin and image

From [Decide the upstream pin and image strategy](../../../.scratch/live-backend-tests/issues/07-upstream-pin-and-image-strategy.md):

- **Pin:** a full 40-hex SHA, written as the `${NEOCITIES_REF:-<sha>}` default in `compose.yml`. It appears three times: in the build context and as `HARNESS_UPSTREAM_REF` on `db` and on `redis`. Short SHAs fail. Start from the spike's `90478bca9a04e94a718f425b167b3329f4546783`, or from `master` at implementation time.
- **Dockerfile:** single-stage `ruby:3.4-bookworm` with the `-dev` libraries the spike needed (`libimlib2-dev libmagic-dev libwebp-dev libpq-dev imagemagick file`). The upstream source arrives with `COPY --from=upstream`. Ruby stays at 3.4.
- **Bundler version:** read from `Gemfile.lock` (`BUNDLED WITH`) at build time, never hard-coded.
- **Delivery:** a cold build on every run. There's no image cache, no GHCR and no extra permissions. Expect 70–100 s plus about 12 s to fetch the git context.
- **Renovate:**
  - **The pin:** a regex custom manager on `backend-harness/compose.yml`:
    - match `NEOCITIES_REF:-(?<currentDigest>[0-9a-f]{40})`
    - `currentValueTemplate: "master"`
    - `datasourceTemplate: "git-refs"`
    - `packageNameTemplate: "https://github.com/neocities/neocities"`

    A packageRule for it sets `minimumReleaseAge: null`, because `git-refs` has no timestamps and the global 7-day soak would hold the bump forever. The same rule sets `schedule: ["before 6am on monday"]`. These are `digest` updates and are merged by hand. The regex updates all three occurrences of the SHA.
  - **The other images:** a packageRule with `matchFileNames: ["backend-harness/**"]` and `automerge: false` covers `ruby`, `postgres` and `redis`.
  - **The crate's Cargo dependencies** follow the global rules. The live job sits in CI Gate, so those dependency bumps test themselves.

## Seed sites

From [How are seed sites created?](../../../.scratch/live-backend-tests/issues/06-how-seed-sites-are-created.md):

- **`backend-harness/seed.rb`** runs through the real `Site` model:

  ```
  compose exec -T app bundle exec ruby /harness/seed.rb [options]
  ```

  - It calls `DB.loggers.clear` first, so stdout carries only JSON.
  - It sets `Site.bcrypt_cost = BCrypt::Engine::MIN_COST`.
  - It prints one JSON line: `{"username","password","api_key"}`.
  - Anyone can run it by hand.
- **Each site** gets the name `lt-<8 random hex>`, the email `<name>@example.com` and a password derived from the name. By default it is free, email-confirmed, recently updated (`site_updated_at = now`) and has an API key.
- **Options:**
  - `supporter` sets `plan_type = 'supporter'`.
  - `stale` sets `site_updated_at` to more than 200 days ago, so password login is refused.
- **Rust API:** `seed_site(options) -> SeedSite { username, password, api_key }`, with one exec per call (about 3 s). Each test gets its own fresh site. Old sites pile up on a warm local stack, which is harmless.
- **Default files:** every new site ships 5 files. A shared `DEFAULT_FILES` constant lists them: `index.html`, `not_found.html`, `style.css`, `neocities.png`, `robots.txt`. Expected state is written as "defaults plus or minus X".
- **Upgrade path, if seeding gets slow:** a pre-seeded pool or a long-lived seed process, kept inside the fixture.

## Scenarios and contract checks

From [Which scenarios do live-backend tests cover?](../../../.scratch/live-backend-tests/issues/09-scenarios-to-cover.md).

**Assertions:** check the exit status, then read server state through the library. Assert on CLI output only when the output is the behaviour under test. That applies only to scenario 4, and it matches the rejected path, not the wording.

### CLI scenarios

Each scenario runs the CLI against its own seed site. Every tree includes `index.html`. The scenarios stay separate rather than merged into one lifecycle test, so a failure is easy to pin down.

1. **`deploy_mirrors_tree`:** a free site and a tree with `index.html`, a CSS file and `sub/page.html`. Afterwards `list` matches the local tree exactly, so the default files that aren't in the tree are gone.
2. **`redeploy_unchanged_writes_nothing`:** deploy twice. No file's `updated_at` changes on the second run, which proves the client's SHA-1 matches the server's.
3. **`redeploy_syncs_changes`:** deploy, then change a file, delete a file, delete a directory and add a nested file, and deploy again. `list` matches the new tree, and the remote directory is gone.
4. **`free_site_rejected_type_is_skipped`:** a free site and a tree containing a type free accounts can't host. Exit status is 0, everything else is uploaded, the rejected file is absent, and stderr names the rejected path.
5. **`supporter_site_hosts_that_type`:** the same tree on a `supporter` site. Everything is uploaded.
6. **`key_swaps_password_for_api_key`:** a config with `user:password` on a fresh site. `key` rewrites the config with the API key, and a follow-up CLI `list` using that config succeeds.

### Contract checks

These use the library only. They're grouped and named by endpoint, so a drift failure names the endpoint that broke. Tests within a group may share a seed site where that doesn't hurt clarity.

| Endpoint | Check |
| --- | --- |
| `list` | A fresh site lists exactly `DEFAULT_FILES`. Directory entries have `is_directory`. File entries have `size` and a `sha1_hash` equal to the SHA-1 of the uploaded bytes. |
| `info` | `sitename` equals the seed username. |
| `upload` | A batch with one disallowed file returns `InvalidFileType`, and nothing is stored. |
| `delete` | A missing file returns `MissingFiles`. `/index.html` returns `CannotDeleteIndex`. A directory is deleted recursively. |
| auth | A bad API key returns `InvalidAuth`. |
| `key` | Password auth on a `stale` site returns `InvalidAuth`. This is the suite's only deliberate password failure. |

That's about 12 seed sites in total. No test asserts the 429 response, so the once-per-run Redis reset can't make concurrent runs flaky.

### Mock-only

These stay as mock tests:

- the size limit and out-of-space errors (`TooLarge`)
- `--ignore-errors` and multi-site runs
- API-URL validation
- the deprecated `free_account` warning
- the `config` command
- dotfile and `.env` exclusion

### Rule for later additions

A live test earns its place only if it checks a server behaviour or contract that a mock can't.

## CI

From [Design the CI jobs](../../../.scratch/live-backend-tests/issues/08-ci-jobs.md).

### `.github/workflows/live-backend.yml`

- **Triggers:** `workflow_call`, `schedule: cron: "17 5 * * 2,5"` (Tuesday and Friday, 05:17 UTC) and `workflow_dispatch`. The steps exist once, and the event (or an input) chooses between pinned and drift.
- **No workflow-level `concurrency`.** Inside a called workflow, `github.workflow` is the caller's, so a group built from it would cancel or block the caller's own run.
- **Runner and permissions:** `ubuntu-latest`, `timeout-minutes: 15`, `contents: read`.
- **Steps:**
  1. Check out the repo and install stable Rust.
  2. **Drift only:** resolve `master` with `git ls-remote https://github.com/neocities/neocities refs/heads/master` and export the full SHA as `NEOCITIES_REF`.
  3. Run `backend-harness/sync-lock.sh`, then `cargo test --locked --manifest-path backend-harness/Cargo.toml`.
  4. Run `cargo clippy --locked --manifest-path backend-harness/Cargo.toml --all-targets -- --deny warnings`.
  5. **On failure:** run `docker compose -p neocities-deploy-live logs --no-color --timestamps` into the job log. There's no artifact.
  6. **Drift only:** write a `$GITHUB_STEP_SUMMARY` with the resolved SHA and the link `https://github.com/neocities/neocities/compare/<pin>...<sha>`.
- **Drift runs even when `master` equals the pin**, because that run still catches rot in the base image and the gems.
- **A drift failure is reported as a failing run.** The red X sits on master's head commit, never on PRs, and GitHub emails whoever last edited the cron line. Upgrade path: open or update a single `upstream-drift` issue (needs `issues: write`).

### `.github/workflows/ci.yml`

- **New job `live-backend`:** calls the reusable workflow with `needs: [dedupe, changes]` and the same `if:` as Sanity Checks and the Nix jobs:

  ```
  !cancelled() && needs.dedupe.outputs.skip != 'true' && needs.changes.outputs.code == 'true'
  ```

  It runs in parallel with Sanity Checks, not after it. It has no path filter of its own, since `backend-harness/**` already counts as code.
- **`ci-gate`:** add `live-backend` to `needs`. A red live job blocks merges and Renovate automerges.
- **`draft-release` and `publish-lib`:** add `live-backend` to `needs`.
- **`sanity-checks`:** add `cargo +nightly fmt --manifest-path backend-harness/Cargo.toml --all -- --check`. It needs nightly because of `rustfmt.toml`.

### Budget

The target is about 5 minutes for the PR job. Estimate:

1. Cold crate compile: 60–90 s.
2. Image build (about 80 s), in parallel with the fixture's CLI build.
3. Tests: about a minute.

That comes to about 3–4 minutes. There are no caches, because the Actions cache is full. If real runs go over budget, try these in order:

1. Start `docker compose -p neocities-deploy-live -f backend-harness/compose.yml build` in the background early in the job.
2. Add `Swatinem/rust-cache` with `save-if: github.ref == 'refs/heads/master'`.
3. Switch to the prebuilt GHCR image (see [Upgrade paths](#upgrade-paths)).

The network is a dependency: GitHub git fetch, Docker Hub and rubygems. An outage elsewhere can turn a PR red, and the fix is a re-run.

## Local development

From [How does the Nix devshell support running live-backend tests?](../../../.scratch/live-backend-tests/issues/11-local-developer-setup.md):

- **Prerequisite:** a Docker daemon with the `docker compose` CLI, from the host. On NixOS that's `virtualisation.docker.enable` (or rootless Docker). On other Linux it's Docker Engine, and on macOS Docker Desktop, colima or OrbStack. Podman is untested and unsupported.
- **The devshell** (`nix/develop.nix`) adds no packages. Its rustc 1.99.1 already covers 1.89. It gets two commands, whose help text points to the harness README:
  - `live-test` runs `backend-harness/sync-lock.sh`, then `cargo test --locked --manifest-path backend-harness/Cargo.toml`.
  - `live-down` runs `docker compose -p neocities-deploy-live down -v`.
- **`backend-harness/README.md`** covers:
  - what the suite is
  - prerequisites
  - how to run it, with and without the devshell
  - the cold-build cost (70–100 s on the first run or after a pin bump)
  - how to reset the stack (`live-down`)
  - how to read logs (`docker compose -p neocities-deploy-live logs`)
  - how to run against another upstream commit (`NEOCITIES_REF=<sha>`)
  - a pointer to this spec's known blind spots

  There's no root README section and no CONTRIBUTING.md.

## Known blind spots

From [Which differences from production does the harness accept?](../../../.scratch/live-backend-tests/issues/10-differences-from-production.md). Each is accepted on purpose.

- **ClamAV is skipped** (`CI=true`). The only behaviour lost is rejecting a matched threat, which would reach the client as `invalid_file_type`, and scenario 4 covers that response. A ClamAV service would take minutes to start. If upstream stops honouring `CI` for the scan, the drift run will fail and point at it.
- **No Sidekiq worker.** Thumbnails, screenshots, cache purges and emails are queued and never run. None of them affects `list`, `info`, `upload`, `delete` or `key`.
- **Transport:** plain HTTP straight to puma. TLS, the front proxy's body-size and timeout limits, and the CDN are not exercised. The mock tests don't exercise them either.
- **`CI=true` also skips** hCaptcha and the disposable-email MX lookup. Neither is on the API path.
- **If the production fallback is taken** (see the first plan step below), `RACK_ENV=development` adds two more:
  - every SQL query is logged to stdout
  - an unhandled exception returns Sinatra's HTML debug page instead of the app's JSON `server_error`

## First plan step: prove production mode boots

Before building on it, prove that the stack boots with `RACK_ENV=production` and `CI=true`, and that `/api/info` returns JSON: both the healthcheck's `site_not_found` and a successful call for a seeded site. The spike only ran `development`. If production mode won't boot without patching upstream:

- fall back to `RACK_ENV=development`
- update the comment in `compose.yml`
- move the two development differences into Known blind spots as confirmed

`RACK_ENV=test` is ruled out: it swaps Redis for an in-process MockRedis, which breaks the fixture's Redis reset.

## Upgrade paths

None of these is built now. Each has a trigger:

- **Prebuilt GHCR image:**
  - **Trigger:** runner timings blow the budget.
  - **How:** publish a public image from `master` (`packages: write`) and put `image:` next to `build:` in `compose.yml`, so bump PRs and drift runs fall back to building.
  - **Open questions:** it needs a tag scheme covering both the pin and the Dockerfile. Compose's pull-then-build fallback is unverified. The slim multi-stage image (~583 MB) belongs with this path.
- **Rust cache in the live job:** see [Budget](#budget).
- **Seed pool or long-lived seed process:**
  - **Trigger:** seeding dominates test time.
- **`upstream-drift` issue:**
  - **Trigger:** drift failure emails get lost.
- **Podman support:**
  - **Needs:** `policy.json`, a managed `podman system service`, and proof that git-URL builds and testcontainers' compose client work over the Podman socket.

## Out of scope

- Codeberg CI. The suite targets GitHub Actions only.
- Sending the harness upstream to neocities/neocities.
- Client bugs the spike found, each to be fixed separately, with its PR adding its own live test:
  - `key` hits "stale account" with password auth.
  - `deploy` deletes a `.env` already on the server.
  - Deploying a tree without `index.html` aborts on `cannot_delete_index` and skips the remaining actions.
- Testing against production neocities.org.
- Podman through the devshell.
