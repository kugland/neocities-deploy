# Live-backend tests

This directory holds the **live-backend tests**: `neocities-deploy` and
`neocities-client` running against a real Neocities backend in containers.
The app is built from a pinned upstream commit, with Postgres and Redis
alongside it.

The mock tests in `deploy/tests` and `client/` check what the CLI sends and
how it reacts to canned responses. The live tests check what the real server
does with those requests. The design is in
[the spec](../docs/superpowers/specs/2026-12-12-live-backend-tests-design.md).

Layout:

- `compose.yml`, `Dockerfile` and `config.yml.ci`: the stack.
- `seed.rb`: creates one site through upstream's own `Site` model.
- `tests/live/`: a standalone test crate with one test binary. It has its own
  `Cargo.lock` and MSRV (1.89), separate from the product workspace.
- `sync-lock.sh`: brings this crate's `Cargo.lock` in line with the product's
  (see [Running](#running)).

## Prerequisites

You need a running Docker daemon and the `docker compose` CLI on the host.

- **NixOS:** set `virtualisation.docker.enable = true;`, or use rootless
  Docker.
- **Other Linux:** Docker Engine with the Compose plugin.
- **macOS:** Docker Desktop, colima or OrbStack.

Podman is untested and unsupported.

The test fixture talks to the daemon through testcontainers, which ignores
Docker contexts. It finds the standard socket paths (including Docker
Desktop's and rootless Docker's) on its own. With colima, OrbStack or any
other context-based setup, point `DOCKER_HOST` at the active context first:

```sh
export DOCKER_HOST="$(docker context inspect --format '{{.Endpoints.docker.Host}}')"
```

Without Docker, the live tests **fail** with a message pointing here. They
are never skipped.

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

`sync-lock.sh` runs first, in `live-test` and in CI. It does two things:

- It absorbs product changes that would otherwise trip `--locked`, such as a
  version bump or a dependency added to or removed from the client.
- It pins every crate the client uses at runtime to the version in the
  product's `Cargo.lock`, so the contract tests exercise the client as it
  ships. Crates only the harness uses keep their locked versions. A few can't
  follow when the harness's own dependencies need newer ones; the script
  lists those.

So `live-test` may leave `backend-harness/Cargo.lock` modified. Commit it
with the change that caused it, or leave it: CI runs the same sync.

Pass a test-name filter to run a subset, e.g. `live-test contract::` or
`live-test scenarios::deploy_mirrors_tree`. cargo-nextest is unsupported: the
stack fixture boots once per test binary, and nextest runs each test in its
own process.

## First run and pin bumps

The first run builds the app image from the upstream commit, which takes
roughly 70–100 s. After that the stack stays up between runs, and a warm run
of the whole suite takes about 15 s.

Every test seeds its own uniquely named site, so data left from earlier runs
does no harm. Postgres and Redis keep their data on tmpfs, and both are
recreated empty when the upstream pin changes.

## Several checkouts

There's one stack per machine, shared by every checkout and worktree. Runs
from checkouts with identical `backend-harness/` files can overlap: they
build the same image and leave the running containers alone.

A checkout whose harness differs (another pin, or edits to `compose.yml`,
`Dockerfile`, `config.yml.ci` or `seed.rb`) rebuilds the stack when its run
starts. That restarts the app, and on a pin change empties the database,
under any run still in progress. Let such runs finish one at a time.

## Resetting and logs

Remove the stack and its data:

```sh
live-down    # or: docker compose -p neocities-deploy-live down -v
```

Read the server's logs:

```sh
docker compose -p neocities-deploy-live logs
```

## Another upstream commit

To test against a different upstream commit, pass its full 40-character SHA:

```sh
NEOCITIES_REF=<full 40-hex sha> live-test
```

The pin itself is the `NEOCITIES_REF` default in `compose.yml`. It appears
three times there, and Renovate bumps all three together. CI also runs the
suite against upstream `master` twice a week.

## Seeding by hand

With the stack up, create a site and print its credentials as JSON:

```sh
docker compose -p neocities-deploy-live -f backend-harness/compose.yml \
  exec -T app bundle exec ruby /harness/seed.rb [--supporter] [--stale]
```

`--supporter` makes it a supporter site. `--stale` backdates its last update
by 201 days, so password auth on `/api/key` is refused.

## Known blind spots

The harness differs from production in a few ways, each accepted on purpose:

- **No ClamAV** (`CI=true` skips the scan). The only behaviour lost is
  rejecting a matched threat, which reaches the client as
  `invalid_file_type`; the rejected-type scenario covers that response. If
  upstream stops honouring `CI` for the scan, the drift run fails and points
  at it.
- **No Sidekiq worker.** Thumbnails, screenshots, cache purges and emails are
  queued and never run. None of them affects `list`, `info`, `upload`,
  `delete` or `key`.
- **Plain HTTP straight to puma.** TLS, the front proxy's body-size and
  timeout limits, and the CDN aren't exercised. The mock tests don't
  exercise them either.
- **`CI=true` also skips** hCaptcha and the disposable-email MX lookup.
  Neither is on the API path.

`RACK_ENV=production` keeps the production error shape: an unhandled
exception comes back as the app's JSON `server_error`, not Sinatra's HTML
debug page.

## Adding a test

A live test earns its place only if it checks a server behaviour or contract
that a mock can't. Everything else belongs in the mock tests.

- Per-endpoint checks of the client go in `tests/live/contract.rs`.
- End-to-end runs of the CLI go in `tests/live/scenarios.rs`.

Seed a fresh site with `fixture::seed_site` in every test, and never share
one between tests.
