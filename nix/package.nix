# Standalone package, callable with `pkgs.callPackage ./nix/package.nix {}`.
# Used by the flake (nix/packages.nix) and by default.nix for users without
# flakes. NUR can't import it from a fetched source: that is
# import-from-derivation, which NUR's evaluation rejects. NUR keeps its own
# copy of this definition instead, so keep the two in sync.
{
  lib,
  rustPlatform,
  pkg-config,
  aws-lc,
}:
rustPlatform.buildRustPackage {
  pname = "neocities-deploy";
  inherit ((lib.importTOML ../Cargo.toml).workspace.package) version;
  cargoLock.lockFile = ../Cargo.lock;
  # Only what the build reads, so commits that touch docs, CI or packaging
  # keep the same store path (and stay cached on Cachix). Cargo reads every
  # workspace member's manifest, hence the harness's; its code isn't built.
  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../.cargo
      ../Cargo.toml
      ../Cargo.lock
      ../client
      ../deploy
      ../backend-harness/Cargo.toml
    ];
  };
  # ureq's rustls uses aws-lc-rs; nixpkgs builds aws-lc-sys against a system
  # AWS-LC, which its build script finds through pkg-config.
  nativeBuildInputs = [pkg-config];
  buildInputs = [aws-lc];
  # mockito binds 127.0.0.1; the Darwin sandbox blocks loopback by default.
  __darwinAllowLocalNetworking = true;
  # Description and URL come from Cargo, like the version above.
  meta = let
    workspace = (lib.importTOML ../Cargo.toml).workspace.package;
    crate = (lib.importTOML ../deploy/Cargo.toml).package;
  in
    with lib; {
      inherit (crate) description;
      homepage = workspace.repository;
      license = licenses.gpl3Plus;
      maintainers = [maintainers.kugland];
      mainProgram = "neocities-deploy";
    };
}
