# neocities-client

[![Crates.io Version](https://img.shields.io/crates/v/neocities-client)](https://crates.io/crates/neocities-client)
[![GitHub Actions Workflow Status](https://img.shields.io/github/actions/workflow/status/kugland/neocities-deploy/.github%2Fworkflows%2Fci.yml)](https://github.com/kugland/neocities-deploy/actions/workflows/ci.yml)
[![Deps.rs Crate Dependencies](https://img.shields.io/deps-rs/neocities-client/latest)](https://deps.rs/crate/neocities-client)
[![Crates.io MSRV](https://img.shields.io/crates/msrv/neocities-client)](https://crates.io/crates/neocities-client)
[![License](https://img.shields.io/crates/l/neocities-client)](../LICENSE)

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

This is a Rust library for interacting with the [Neocities](https://neocities.org/)
API. It is part of the **neocities-deploy** project, a command-line tool for
deploying a Neocities site.

This project *is in no way affiliated with Neocities*. It is a personal project
and is not endorsed by Neocities.

## Usage

The `Client` struct provides a simple interface for interacting with the
website API. Create one with your credentials (replace `"username:password"`
with your actual username and password, or with an API key), then call its
methods:

```rust,no_run
use neocities_client::{Auth, Client};

fn main() -> neocities_client::Result<()> {
    let client = Client::new(Auth::from("username:password"));

    // Create an API key, which can later be used to authenticate with the
    // API without providing your username and password.
    let api_key = client.key()?;
    println!("API key: {api_key}");

    // Get more information about the website.
    let info = client.info()?;
    println!("{info:?}");

    // List the files on the website.
    for file in client.list()? {
        println!("{}", file.path);
    }

    // Upload one or more files to the website.
    client.upload(&[
        ("/1st_file.txt", b"Contents of the first file"),
        ("/2nd_file.txt", b"Contents of the second file"),
    ])?;

    // Delete one or more files from the website.
    client.delete(&["file1.txt", "file2.txt"])?;

    Ok(())
}
```

`with_base_url`, `with_user_agent` and `with_agent` adjust the client; for
example, `with_agent` takes a `ureq::Agent` that uses a proxy or has custom
timeouts.

For more information on the available methods, see the documentation for the
`Client` struct.

## License

This project is licensed under the GNU General Public License v3.0. See the
[LICENSE](../LICENSE) file for details.

## Send me a tip

If you find this project useful, you can send me a tip.

**Bitcoin:** `bc1qlj7jdw6fff0q8yg93ssg6qp04p88cuurgwxk8r`

**Monero:** `43mSMDDTuwbGX8LBH7XpT6gbnUcJ86KWVfrpKbopnk7QTDpQkSb53e43MBGGyZ8FgYZ3YzcaTa4Pb46cQUz3DsXeRn4Ef5e`
