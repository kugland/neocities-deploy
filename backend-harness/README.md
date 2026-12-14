# Live-backend tests

This directory contains integration tests that run `neocities-deploy` and
`neocities-client` against a real Neocities backend in containers. The app is
built from a pinned upstream commit and runs with PostgreSQL and Redis.

The mock tests in `deploy/tests` and `client/` check what the CLI sends and
how it handles mocked responses. The live tests check what the real server
does with those requests.

Layout:

- `compose.yml`, `Dockerfile` and `config.yml.ci`: Docker configuration.
- `seed.rb`: creates a site using upstream's own `Site` model.
- `src/` and `tests/`: a standalone test crate with its own `Cargo.lock` and
  MSRV (1.89), separate from the product workspace. It has two test
  binaries:
  - `tests/client/`: `neocities-client` against the API, one file per
    endpoint.
  - `tests/deploy/`: the built `neocities-deploy` CLI end to end.

  Both link the crate's library, `harness` (`src/lib.rs`), which boots the
  stack and seeds sites.
- `sync-lock.sh`: synchronises the harness's `Cargo.lock` with the workspace
  lockfile (see [Running](#running)).

## Prerequisites

You need a running Docker daemon and the `docker compose` CLI on the host.

- **NixOS:** set `virtualisation.docker.enable = true;`, or use rootless
  Docker.
- **Other Linux:** Docker Engine with the Compose plugin.
- **macOS:** Docker Desktop, colima or OrbStack.

Podman is untested and unsupported.

The test harness connects to the daemon through testcontainers, which ignores
Docker contexts. It automatically detects the standard Docker socket paths,
including those used by Docker Desktop and rootless Docker. With colima,
OrbStack or any other context-based setup, set `DOCKER_HOST` to the active
context first:

```sh
export DOCKER_HOST="$(docker context inspect --format '{{.Endpoints.docker.Host}}')"
```

If Docker is unavailable, the tests fail with a message referring to this
document. They are never skipped.

## Running

In the devshell (`nix develop`):

```sh
live-test
```

Without the devshell:

```sh
backend-harness/sync-lock.sh &&
  cargo test --locked --manifest-path backend-harness/Cargo.toml
```

`sync-lock.sh` runs first, both in `live-test` and in CI. It does two things:

- It updates the lockfile to account for changes to the product workspace
  that would otherwise cause `--locked` to fail, such as a version bump or a
  dependency added to or removed from the client.
- It pins every crate the client uses at runtime to the version in the
  product's `Cargo.lock`, so the tests use the same dependency versions as the
  released client. Crates used only by the harness keep their locked versions.
  Some dependencies cannot be pinned because the harness requires newer
  versions; the script lists those.

Running `live-test` may leave `backend-harness/Cargo.lock` modified. You can
commit it along with the change that caused it, or leave it as is, since CI
runs the same sync.

Pass `--test client` or `--test deploy` to run one binary, and a test name
filter to run a subset, e.g. `live-test --test deploy deploy_mirrors_tree`.
cargo-nextest is unsupported: each test binary starts the containers once,
whereas nextest runs each test in its own process.

## Initial build and subsequent runs

The first run builds the app image from the upstream commit, which takes
roughly 70 to 100 s. The containers then stay up between runs, and subsequent
runs of the full test suite take about 15 s.

Each test seeds its own uniquely named site, so data from previous runs does
not interfere with the tests. PostgreSQL and Redis keep their data on tmpfs,
and both are recreated empty when the upstream pin changes.

## Concurrent runs across checkouts

A single set of containers is shared by every checkout and worktree on the
machine. Runs from checkouts with identical `backend-harness/` files can
overlap, since they build the same image and leave the running containers
alone.

A checkout whose harness differs (a different pin, or changes to
`compose.yml`, `Dockerfile`, `config.yml.ci` or `seed.rb`) rebuilds the
containers when its run starts. This restarts the app, and on a pin change
also empties the database, even if runs from other checkouts are still going.
Run these checkouts sequentially to avoid interrupting tests in progress.

## Resetting and logs

To remove the containers and their data:

```sh
live-down    # or: docker compose -p neocities-deploy-live down -v
```

To read the server's logs:

```sh
docker compose -p neocities-deploy-live logs
```

## Testing a different upstream commit

To test against a different upstream commit, pass its full 40-character SHA:

```sh
NEOCITIES_REF=<full 40-hex sha> live-test
```

The upstream commit is specified by the `NEOCITIES_REF` default in
`compose.yml`. It appears there three times, and Renovate updates all three
together. CI also runs the suite against upstream `master` twice a week.

## Manual seeding

With the containers running, create a site and print its credentials as JSON:

```sh
docker compose -p neocities-deploy-live -f backend-harness/compose.yml \
  exec -T app bundle exec ruby /harness/seed.rb [--supporter] [--stale]
```

`--supporter` makes it a supporter site. `--stale` backdates its last update
by 201 days, which causes password authentication on `/api/key` to be
refused.

## Limitations

The test environment differs from production in the following respects:

- No ClamAV (`CI=true` skips the scan). This prevents testing the
  rejection of a detected threat, which the client receives as
  `invalid_file_type`; the rejected-type scenario covers that response. If
  upstream stops honouring `CI` for the scan, the scheduled CI run against
  upstream `master` will fail.
- No Sidekiq worker. Thumbnails, screenshots, cache purges and emails are
  queued but never processed. None of them affects `list`, `info`, `upload`,
  `delete` or `key`.
- Plain HTTP directly to Puma. TLS, the front proxy's body size and
  timeout limits, and the CDN aren't tested.
- `CI=true` also skips hCaptcha and the disposable-email MX lookup. Neither
  is on the API path.

`RACK_ENV=production` preserves the production error response format: an
unhandled exception returns the app's JSON `server_error` rather than
Sinatra's HTML debug page.

## Adding a test

Use live tests for server behaviour that cannot be verified with mocks. Use
mock tests for everything else.

- Per-endpoint client checks go in `tests/client/<endpoint>.rs`.
- End-to-end CLI runs go in `tests/deploy/`.

Seed a fresh site with `harness::seed_site` in every test, and don't share
sites between tests.
