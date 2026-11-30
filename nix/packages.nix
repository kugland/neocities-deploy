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
        src = pkgs.lib.cleanSource ../.;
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
