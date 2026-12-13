# Live-backend tests start their own stack with testcontainers-rs

The live-backend tests start the backend harness themselves, through testcontainers-rs `DockerCompose` running `backend-harness/compose.yml`, rather than relying on an outside `docker compose up --wait` step before `cargo test`. We wanted `cargo test` to be the whole story and the compose file to be the only definition of the stack. In exchange we take on about 72 dev-dependency crates and raise `rust-version` to 1.89, which testcontainers 0.29 needs. The research we did beforehand leaned towards the outside step for exactly those costs. This was a deliberate choice, not an oversight.

## Consequences

- testcontainers-rs has no reaper, and a `static` is never dropped. So the stack uses a fixed compose project name (`neocities-deploy-live`) and is reused across runs rather than torn down. CI throws away its VM, and locally you clean up with `docker compose -p neocities-deploy-live down -v`.
- One stack per run only holds if all live-backend tests are in a single test binary. Running them under nextest (one process per test) is unsupported.
- `DockerCompose` is async-only, and its `Drop` panics outside a tokio runtime. The shared fixture owns a dedicated runtime, and the tests stay blocking `#[test]` functions.

## Amendment (2026-12-12)

The live-backend tests became a standalone crate in `backend-harness/` with its own workspace and lockfile (decided in "What do live-backend tests drive, and how are they switched on?"). So the cost above no longer touches the product. Only that crate declares `rust-version = "1.89"` and pulls in testcontainers. The product's MSRV stays at 1.88, and its lockfile, Nix package and CI jobs are unchanged.
