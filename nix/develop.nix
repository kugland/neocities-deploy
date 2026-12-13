{
  perSystem = {
    pkgs,
    config,
    ...
  }: {
    devshells.default = {
      packages = with pkgs; [
        cargo
        rustc
        rust-analyzer
        clippy
        rustfmt
        pkg-config
      ];
      env = [
        {
          name = "RUST_BACKTRACE";
          value = "1";
        }
      ];
      commands = [
        {
          help = "Build the project";
          name = "build";
          command = "cargo build";
        }
        {
          help = "Run the live-backend tests (needs Docker; see backend-harness/README.md)";
          name = "live-test";
          command = "\"$PRJ_ROOT/backend-harness/sync-lock.sh\" && cargo test --locked --manifest-path \"$PRJ_ROOT/backend-harness/Cargo.toml\" \"$@\"";
        }
        {
          help = "Remove the live-backend stack and its data (see backend-harness/README.md)";
          name = "live-down";
          command = "docker compose -p neocities-deploy-live down -v";
        }
      ];
    };
  };
}
