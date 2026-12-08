let
  inherit ((builtins.fromTOML (builtins.readFile ../Cargo.toml)).workspace.package) version;
in {
  perSystem = {
    pkgs,
    config,
    ...
  }: {
    packages = {
      neocities-deploy = pkgs.rustPlatform.buildRustPackage {
        pname = "neocities-deploy";
        inherit version;
        cargoLock.lockFile = ../Cargo.lock;
        # Only what the build reads, so commits that touch docs, CI or packaging
        # keep the same store path (and stay cached on Cachix).
        src = pkgs.lib.fileset.toSource {
          root = ../.;
          fileset = pkgs.lib.fileset.unions [
            ../.cargo
            ../Cargo.toml
            ../Cargo.lock
            ../client
            ../deploy
          ];
        };
        # ureq's rustls uses aws-lc-rs; nixpkgs builds aws-lc-sys against a system
        # AWS-LC, which its build script finds through pkg-config.
        nativeBuildInputs = [pkgs.pkg-config];
        buildInputs = [pkgs.aws-lc];
        # mockito binds 127.0.0.1; the Darwin sandbox blocks loopback by default.
        __darwinAllowLocalNetworking = true;
        meta = with pkgs.lib; {
          description = "A command-line tool for deploying your Neocities site";
          homepage = "https://github.com/kugland/neocities-deploy";
          license = licenses.gpl3;
          maintainers = [maintainers.kugland];
        };
      };
      default = config.packages.neocities-deploy;
    };
    legacyPackages = {
      neocities-deploy = config.packages.neocities-deploy;
      default = config.packages.default;
    };
  };
}
