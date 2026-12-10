{
  perSystem = {
    pkgs,
    config,
    ...
  }: {
    packages = {
      neocities-deploy = pkgs.callPackage ./package.nix {};
      default = config.packages.neocities-deploy;
    };
    legacyPackages = {
      neocities-deploy = config.packages.neocities-deploy;
      default = config.packages.default;
    };
  };
}
