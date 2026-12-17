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
  };
}
