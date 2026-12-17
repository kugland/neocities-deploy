# For users without flakes: `import ./. {}` (or `import (fetchGit …) {}`)
# evaluates to the package. Flake users get the same derivation from
# `packages.<system>.default`.
{pkgs ? import <nixpkgs> {}}: pkgs.callPackage ./nix/package.nix {}
