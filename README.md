# neocities-deploy

[![Release](https://img.shields.io/github/v/release/kugland/neocities-deploy)](https://github.com/kugland/neocities-deploy/releases/latest)
[![GitHub Actions Workflow Status](https://img.shields.io/github/actions/workflow/status/kugland/neocities-deploy/.github%2Fworkflows%2Fci.yml)](https://github.com/kugland/neocities-deploy/actions/workflows/ci.yml)
[![Deps.rs Repository Dependencies](https://img.shields.io/deps-rs/repo/github/kugland/neocities-deploy)](https://deps.rs/repo/github/kugland/neocities-deploy)
[![Codeberg Version](https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fcodeberg.org%2Fapi%2Fv1%2Frepos%2Fkugland%2Fneocities-deploy%2Ftags%3Flimit%3D1&query=%24%5B0%5D.name&label=codeberg)](https://codeberg.org/kugland/neocities-deploy/tags)
[![AUR Version](https://img.shields.io/aur/version/neocities-deploy)](https://aur.archlinux.org/packages/neocities-deploy)
[![License](https://img.shields.io/github/license/kugland/neocities-deploy)](./LICENSE)

---

[GitHub](https://github.com/kugland/neocities-deploy) |
[Codeberg](https://codeberg.org/kugland/neocities-deploy) |
[Releases](https://github.com/kugland/neocities-deploy/releases/latest) |
[AUR](https://aur.archlinux.org/packages/neocities-deploy) |
[AUR (git)](https://aur.archlinux.org/packages/neocities-deploy-git) |
[AUR (binary)](https://aur.archlinux.org/packages/neocities-deploy-bin) |
[crates.io](https://crates.io/crates/neocities-client) |
[docs.rs](https://docs.rs/neocities-client)

---

**neocities-deploy** is a command-line tool for deploying your Neocities site.
It can upload files to your site, list remote files, and more.

Also part of this project is a Rust library for interacting with the Neocities
API, **[neocities-client](./client)**.

This project *is in no way affiliated with Neocities*. It is a personal project
and is not endorsed by Neocities.

## Usage

```neocities-deploy [OPTIONS...] COMMAND```

### Options

* `-c`, `--config`: Path of the configuration file.

* `-s`, `--site`: Select a site. (If not given, all sites are selected.)

* `-i`, `--ignore-errors`: Ignore errors and continue.

* `--api-url <URL>`: Base URL of the Neocities API. (Defaults to `https://neocities.org/api`.)
  Useful for testing against a mock or staging server. Must be an `https://` URL; plain
  `http://` is only accepted for `127.0.0.1`, `::1` or `localhost`, so your credentials are
  never sent unencrypted over the network.

* `--no-default-ignores`: Upload `.git`, and `.env` and `.env.*` files, which are otherwise
  ignored (see [.neocitiesignore](#neocitiesignore)).

* `-v`, `--verbose`: More verbosity.

* `-q`, `--quiet`: Less verbosity.

* `-h`, `--help`: Display help message.

* `-V`, `--version`: Display version.

### Commands

* `config`: Configure a site interactively.

* `key`: Replace credentials with API keys in the config file.

* `info`: Show information about the site(s): views, hits, creation and last update times,
  custom domain, supporter status and tags.

* `list`: List files on the site(s).

* `deploy`: Deploy local files to the site(s).

`info` and `list` accept `--json` to print a single JSON object keyed by site name, for use in
scripts (e.g. `neocities-deploy list --json | jq -r '.["mysite"][].path'`). With
`--ignore-errors`, sites that fail are left out of the object.

## Configuration

The configuration file is a TOML file.

### Location of the configuration

The location of the configuration file varies with the platform you’re
using. (See the documentation for the `config_dir` function in the Rust
package called [directories](https://docs.rs/directories/latest/directories/struct.ProjectDirs.html#method.config_dir)
for clarification.)

On **Linux**, `$XDG_CONFIG_HOME/neocities-deploy/config.toml`
(or `$HOME/.config/neocities-deploy/config.toml` if `$XDG_CONFIG_HOME` is
not defined). For example: `/home/alice/.config/neocities-deploy/config.toml`.

On **macOS**, `$HOME/Library/Application Support/neocities-deploy/config.toml`.
For example, `/Users/Alice/Library/Application Support/neocities-deploy/config.toml`.

On **Windows**, `{FOLDERID_RoamingAppData}\neocities-deploy\config\config.toml`.
For example, `C:\Users\Alice\AppData\Roaming\neocities-deploy\config\config.toml`.

### Example configuration

A configuration file might look like this:

```toml
[site."site1"]
auth = "username:password"
path = "/path/to/site1"

[site."site2"]
auth = "6f5902ac237024bdd0c176cb93063dc4" # An API key
path = "/path/to/site2"
proxy = "http://localhost:8081"
```

* Only the fields `auth` and `path` are required.

* The `auth` field can be either a username:password pair or an API key. If it
contains a colon, it’s assumed to be a username:password pair.

* Every local file is offered to the server, which decides what the site
can host. Files it rejects because free accounts can't host their type are
reported with a warning, and the deploy goes on. Files over the server's
100 MB limit are skipped the same way, without being sent. Copies of skipped
files already on the site are left untouched, not deleted. Each site ends
with a summary of the skipped files. The old `free_account` key is
deprecated and ignored; a warning is shown if it is present.

* Files on the site that aren't in the local tree are deleted, except
`index.html`: the server never lets a site delete it, so if the local tree has
none, the site's copy stays and a warning is shown.

## .neocitiesignore

The `.neocitiesignore` file is a text file that specifies files and directories
that will be ignored when deploying. It has the same syntax as `.gitignore` and
works similarly to it: each `.neocitiesignore` file applies to the directory in
which it resides and all its subdirectories.

`.git`, and `.env` and `.env.*` files, are not uploaded, as if every
`.neocitiesignore` listed them, unless `--no-default-ignores` is given. Like
other ignored files, copies of them already on the site are deleted. Directories
named `.env` or `.env.*` are uploaded like any other.

Other files are uploaded even if they aren't meant to be public, and the
server accepts any text file, even on free accounts. List anything private,
such as scripts or notes, in a `.neocitiesignore`.

## Installation

### Windows

It would be best not to use Windows, but if you must, or if you are a masochist,
you like having your data stolen, and you like seeing ads in your operating system,
there are pre-built binaries available on the [releases page](https://github.com/kugland/neocities-deploy/releases/latest).

### macOS

Ditto for macOS. Pre-built binaries are available on the [releases page](https://github.com/kugland/neocities-deploy/releases/latest).

### Arch Linux

The package is available in the AUR as [`neocities-deploy`](https://aur.archlinux.org/packages/neocities-deploy).
You can install it with your favorite AUR helper, for example:

```sh
$ yay -S neocities-deploy
```

### Nix

#### NUR

neocities-deploy is in the [NUR](https://github.com/nix-community/NUR), in
[my repository](https://github.com/kugland/nur-packages), which tracks the
latest release. Binaries are cached on [kugland.cachix.org](https://kugland.cachix.org).

Once NUR is set up (see [its instructions](https://github.com/nix-community/NUR#installation)),
the package is `nur.repos.kugland.neocities-deploy`:

```nix
# With NixOS
environment.systemPackages = [ pkgs.nur.repos.kugland.neocities-deploy ];

# With Home Manager
home.packages = [ pkgs.nur.repos.kugland.neocities-deploy ];
```

You can also run it without installing anything:

```console
$ nix run github:nix-community/NUR#repos.kugland.neocities-deploy
```

#### nix-shell

```console
$ nix-shell -p '(import (builtins.fetchTarball "https://github.com/kugland/neocities-deploy/tarball/master") {})'
```

#### NixOS / Home Manager

```nix
# With NixOS
environment.systemPackages = [ (import (builtins.fetchGit {
  url = "https://github.com/kugland/neocities-deploy";
  ref = "master";
  rev = "8f3ae3938bafcef93199e6e472cb1a800464911a"; # v0.2.0
}) { inherit pkgs; }) ];

# For a single user:
users.users.<user>.packages = [ ... ];

# With Home Manager
home.packages = [ ... ];
```

Replace `rev` with the commit of the [latest release](https://github.com/kugland/neocities-deploy/releases/latest).


#### Nix with flakes

To use Nix with flakes, add `github:kugland/neocities-deploy` as an input
to your `flake.nix`, and then use the package defined in the flake, as
`packages.<system>.neocities-deploy`.

You can also run it directly with `nix run`:

```console
nix run github:kugland/neocities-deploy
```


#### Other distros

You can build the project from source, or use the pre-built static binaries
available on the [releases page](https://github.com/kugland/neocities-deploy/releases/latest)
for a variety of architectures.

## License

This project is licensed under the GNU General Public License v3.0. See the
[LICENSE](LICENSE) file for details.

## Send me a tip

If you find this project useful, you can send me a tip.

**Bitcoin:** `bc1qlj7jdw6fff0q8yg93ssg6qp04p88cuurgwxk8r`

**Monero:** `43mSMDDTuwbGX8LBH7XpT6gbnUcJ86KWVfrpKbopnk7QTDpQkSb53e43MBGGyZ8FgYZ3YzcaTa4Pb46cQUz3DsXeRn4Ef5e`
