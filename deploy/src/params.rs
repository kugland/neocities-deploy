//  This file is part of the source code for neocities-deploy, a command-  //
//  line tool for deploying your Neocities site.                           //
//                                                                         //
//  Copyright © 2024–2026 André Kugland                                    //
//                                                                         //
//  This program is free software: you can redistribute it and/or modify   //
//  it under the terms of the GNU General Public License as published by   //
//  the Free Software Foundation, either version 3 of the License, or      //
//  (at your option) any later version.                                    //
//                                                                         //
//  This program is distributed in the hope that it will be useful,        //
//  but WITHOUT ANY WARRANTY; without even the implied warranty of         //
//  MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the           //
//  GNU General Public License for more details.                           //
//                                                                         //
//  You should have received a copy of the GNU General Public License      //
//  along with this program. If not, see https://www.gnu.org/licenses/.    //

//! The params module unifies command-line arguments and configuration file
//! handling.

use anyhow::{Context, Result, anyhow};
use clap::{ArgAction::Count, Parser};
use directories::ProjectDirs;
use indexmap::IndexMap;
use neocities_client::{
    Auth, Client,
    ureq::{Agent, Proxy},
};
use serde::{Deserialize, Serialize};
use std::{fs, io, path::PathBuf};
use url::{Host, Url};

#[derive(Debug, Parser)]
#[command(version, about, author, long_about = None)]
pub struct Params {
    /// Config file
    #[clap(short, long, global = true)]
    pub config: Option<PathBuf>,
    /// Select a site. (If not given, all sites are selected.)
    #[clap(short, long = "site", global = true)]
    pub sites: Vec<String>,
    /// Ignore errors and continue.
    #[clap(short, long, global = true)]
    pub ignore_errors: bool,
    /// Neocities API base URL. [default: https://neocities.org/api]
    // This doc comment is the `--help` text, so it can't use Markdown.
    #[allow(clippy::doc_markdown, rustdoc::bare_urls)]
    #[clap(long, global = true, value_name = "URL", value_parser = parse_api_url)]
    pub api_url: Option<String>,
    /// Upload .git, and .env and .env.* files, which are otherwise ignored.
    #[clap(long, global = true)]
    pub no_default_ignores: bool,
    /// More verbosity.
    #[clap(short, long, global = true, action = Count)]
    verbose: u8,
    /// Less verbosity.
    #[clap(short, long, global = true, action = Count)]
    quiet: u8,
    /// Subcommand
    #[clap(subcommand)]
    pub command: Command,
}

#[derive(Debug, Parser)]
pub enum Command {
    /// Configure a site interactively.
    Config,
    /// Replace credentials with API keys in the config file.
    Key,
    /// Show information about the site(s).
    Info {
        /// Print the information as JSON, keyed by site name.
        #[clap(long)]
        json: bool,
    },
    /// List files on the site(s).
    List {
        /// Print the file list as JSON, keyed by site name.
        #[clap(long)]
        json: bool,
    },
    /// Deploy local files to the site(s).
    Deploy,
}

impl Params {
    /// Get the configuration file path.
    pub fn config_file(&self) -> PathBuf {
        self.config
            .clone()
            .unwrap_or_else(Config::default_config_file)
    }

    /// Load the configuration file given in the command line, or the default
    /// one. A missing file is an empty configuration.
    pub fn config(&self) -> Result<Config> {
        Config::load_or_default(self.config_file())
    }

    /// Get the verbosity level for this program.
    pub fn verbosity(&self) -> log::LevelFilter {
        use log::LevelFilter::{Debug, Error, Info, Off, Trace, Warn};
        let numeric_level = 3_u8.saturating_add(self.verbose).saturating_sub(self.quiet);
        match numeric_level {
            0 => Off,
            1 => Error,
            2 => Warn,
            3 => Info,
            4 => Debug,
            _ => Trace,
        }
    }

    /// Get the sites of `config` to work with: those given in the command
    /// line, or all of them if none is.
    fn sites<'a>(&self, config: &'a Config) -> Result<Vec<(&'a str, &'a Site)>> {
        if self.sites.is_empty() {
            return Ok(config.sites.iter().map(|(n, s)| (n.as_str(), s)).collect());
        }
        self.sites
            .iter()
            .map(|name| {
                config
                    .sites
                    .get_key_value(name)
                    .map(|(n, s)| (n.as_str(), s))
                    .ok_or_else(|| anyhow!("Site not found: {name}"))
            })
            .collect()
    }

    /// Run `f` on each selected site of `config`, with a client for it, and
    /// collect what it returns by site name.
    ///
    /// See [`Params::each_site_where`].
    pub fn each_site<T>(
        &self,
        config: &Config,
        what: &str,
        f: impl FnMut(&str, &Site, &Client) -> Result<T>,
    ) -> Result<IndexMap<String, T>> {
        self.each_site_where(config, what, |_| true, f)
    }

    /// Run `f` on each selected site of `config` for which `keep` holds,
    /// with a client for it, and collect what it returns by site name.
    ///
    /// When there is no such site, "No sites to `what`." is printed. A
    /// failure for a site, whether to build its client or in `f`, stops the
    /// run, unless `--ignore-errors` is given: then it is logged, the site is
    /// left out of the result, and the run goes on.
    pub fn each_site_where<T>(
        &self,
        config: &Config,
        what: &str,
        keep: impl Fn(&Site) -> bool,
        mut f: impl FnMut(&str, &Site, &Client) -> Result<T>,
    ) -> Result<IndexMap<String, T>> {
        let sites: Vec<_> = (self.sites(config)?)
            .into_iter()
            .filter(|(_, site)| keep(site))
            .collect();
        if sites.is_empty() {
            eprintln!("No sites to {what}.");
        }
        let mut results = IndexMap::new();
        for (name, site) in sites {
            let result = site
                .build_client(self.api_url.as_deref())
                .and_then(|client| f(name, site, &client));
            match result {
                Ok(value) => {
                    results.insert(name.to_owned(), value);
                }
                Err(e) if self.ignore_errors => log::error!("{e}"),
                Err(e) => return Err(e),
            }
        }
        Ok(results)
    }
}

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[cfg_attr(test, derive(PartialEq))]
/// Main struct for the configuration file.
pub struct Config {
    /// The configured sites.
    #[serde(rename = "site", default)]
    pub sites: IndexMap<String, Site>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(test, derive(PartialEq))]
/// Configuration for a site.
pub struct Site {
    /// Authentication method to use.
    pub auth: Auth,
    /// Deprecated and ignored: every file is offered to the server, and
    /// files it rejects are reported as warnings. Kept so that old
    /// configuration files still load; [`Config::load`] logs a warning when
    /// it is present. Never written back, so saving the configuration removes
    /// it.
    #[serde(skip_serializing)]
    pub free_account: Option<bool>,
    /// Path to the local directory.
    pub path: PathBuf,
    /// Proxy to use for HTTP requests.
    pub proxy: Option<String>,
}

impl Config {
    /// Load the configuration from a file.
    ///
    /// A warning is logged for each site that still has the deprecated
    /// `free_account` key.
    pub fn load(path: impl Into<PathBuf>) -> Result<Self> {
        let path = path.into();
        log::trace!("Loading configuration from {}", path.display());
        let contents = fs::read_to_string(&path)
            .with_context(|| format!("Failed to read {}", path.display()))?;
        let config: Self = toml::from_str(&contents)
            .with_context(|| format!("Failed to parse {}", path.display()))?;
        log::trace!("{config:#?}");
        for (name, _) in config
            .sites
            .iter()
            .filter(|(_, site)| site.free_account.is_some())
        {
            log::warn!(
                "Site {name}: `free_account` is deprecated and ignored; files the server rejects \
                 are now reported as warnings. You can remove it from the configuration file."
            );
        }
        Ok(config)
    }

    /// Load the configuration from a file, or return an empty one if the
    /// file does not exist.
    ///
    /// Any other error is returned: a file that can't be read or parsed
    /// must not pass for an empty configuration.
    pub fn load_or_default(path: impl Into<PathBuf>) -> Result<Self> {
        let path = path.into();
        match fs::metadata(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            _ => Self::load(path),
        }
    }

    /// Save the configuration to a file.
    ///
    /// When the file does not exist, it will be created; if parent
    /// directories do not exist, they will be created as well.
    pub fn save(&self, path: impl Into<PathBuf>) -> Result<()> {
        let path = path.into();
        log::debug!("Saving configuration to {}", path.display());
        log::trace!("{self:#?}");
        if let Some(parent) = path.parent()
            && !parent.exists()
        {
            log::debug!("Creating parent directories for {}", path.display());
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, toml::to_string_pretty(self)?)?;
        log::info!("Configuration saved to {}", path.display());
        Ok(())
    }

    /// Get the default configuration file path.
    pub fn default_config_file() -> PathBuf {
        let mut path = ProjectDirs::from("", "", env!("CARGO_PKG_NAME"))
            .expect("Failed to get project directories")
            .config_dir()
            .to_path_buf();
        path.push("config.toml");
        path
    }
}

impl Site {
    /// Build a [`Client`] from the site configuration.
    ///
    /// `api_url` overrides the default Neocities API base URL.
    pub fn build_client(&self, api_url: Option<&str>) -> Result<Client> {
        build_client(self.auth.clone(), self.proxy.as_deref(), api_url)
    }
}

/// Build a [`Client`] that authenticates with `auth` and sends its requests
/// through `proxy`, if given.
///
/// `api_url` overrides the default Neocities API base URL.
pub fn build_client(auth: Auth, proxy: Option<&str>, api_url: Option<&str>) -> Result<Client> {
    let mut client = Client::new(auth);
    if let Some(api_url) = api_url {
        client = client.with_base_url(api_url);
    }
    if let Some(proxy) = proxy {
        let config = Agent::config_builder()
            .proxy(Some(Proxy::new(proxy)?))
            .build();
        client = client.with_agent(config.into());
    }
    Ok(client)
}

/// Parse the `--api-url` value: an `https` URL, or an `http` URL on a
/// loopback host (so credentials never cross the network unencrypted).
/// Trailing slashes are removed, since the client appends `/<endpoint>`
/// itself.
fn parse_api_url(url: &str) -> Result<String, String> {
    let parsed = Url::parse(url).map_err(|e| e.to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host().is_none() {
        return Err("expected an http:// or https:// URL".to_owned());
    }
    if parsed.scheme() == "http" && !is_loopback(&parsed) {
        return Err(
            "plain http:// is only allowed for 127.0.0.1, ::1 or localhost; use https://"
                .to_owned(),
        );
    }
    Ok(url.trim_end_matches('/').to_owned())
}

/// Whether the host of `url` is a loopback address or `localhost`.
fn is_loopback(url: &Url) -> bool {
    match url.host() {
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        Some(Host::Domain(domain)) => domain.eq_ignore_ascii_case("localhost"),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use itertools::assert_equal;
    use std::path::Path;

    const TOML: &str = r#"
        [site."lorem.com"]
        auth = "user:pass"
        path = "/path/to/lorem"
        proxy = "http://localhost:8080"

        [site."ipsum.com"]
        auth = "api_key"
        path = "/path/to/ipsum"
        proxy = "http://localhost:8081"
    "#;

    #[test]
    fn test_sites() {
        let config: Config = toml::from_str(TOML).unwrap();
        assert_equal(config.sites.keys(), vec!["lorem.com", "ipsum.com"]);
        let lorem = config.sites.get("lorem.com").unwrap();
        let ipsum = config.sites.get("ipsum.com").unwrap();
        assert_eq!(lorem.auth, Auth::from("user:pass"));
        assert_eq!(lorem.path, Path::new("/path/to/lorem"));
        assert_eq!(lorem.proxy, Some("http://localhost:8080".to_string()));
        assert_eq!(ipsum.auth, Auth::from("api_key"));
        assert_eq!(ipsum.path, Path::new("/path/to/ipsum"));
        assert_eq!(ipsum.proxy, Some("http://localhost:8081".to_string()));
    }

    #[test]
    fn test_save() {
        let config: Config = toml::from_str(TOML).unwrap();

        let tmpdir = tempfile::tempdir().unwrap();
        let path = tmpdir.path().join("subdirectory").join("config.toml");
        config.save(&path).unwrap();

        assert!(path.exists());
        let saved_config = Config::load(&path).unwrap();
        assert_eq!(config, saved_config);
    }

    #[test]
    fn test_save_drops_deprecated_free_account() {
        let mut config = Config::default();
        config.sites.insert(
            "lorem.com".to_owned(),
            Site {
                free_account: Some(true),
                ..make_site(None)
            },
        );

        let tmpdir = tempfile::tempdir().unwrap();
        let path = tmpdir.path().join("config.toml");
        config.save(&path).unwrap();

        assert!(!fs::read_to_string(&path).unwrap().contains("free_account"));
        let saved = Config::load(&path).unwrap();
        assert_eq!(saved.sites["lorem.com"].free_account, None);
    }

    fn make_site(proxy: Option<&str>) -> Site {
        Site {
            auth: Auth::from("user:pass"),
            free_account: None,
            path: PathBuf::from("/path/to/site"),
            proxy: proxy.map(str::to_owned),
        }
    }

    #[test]
    fn build_client_with_valid_proxy_succeeds() {
        assert!(
            make_site(Some("http://localhost:8080"))
                .build_client(None)
                .is_ok()
        );
    }

    #[test]
    fn build_client_with_invalid_proxy_errors() {
        assert!(
            make_site(Some("not a valid proxy"))
                .build_client(None)
                .is_err()
        );
    }

    #[test]
    fn api_url_flag_accepts_https_urls() {
        for url in [
            "https://neocities.org/api",
            "https://staging.example.com/api",
            "https://10.0.0.1:8443",
        ] {
            assert_eq!(parse_api_url(url).as_deref(), Ok(url));
        }
    }

    #[test]
    fn api_url_flag_trims_trailing_slashes() {
        assert_eq!(
            parse_api_url("https://neocities.org/api/").as_deref(),
            Ok("https://neocities.org/api")
        );
        assert_eq!(
            parse_api_url("http://127.0.0.1:41234/").as_deref(),
            Ok("http://127.0.0.1:41234")
        );
    }

    #[test]
    fn api_url_flag_rejects_non_http_urls() {
        for url in [
            "not a url",
            "",
            "127.0.0.1:8080",
            "ftp://example.com",
            "file:///etc/passwd",
        ] {
            assert!(parse_api_url(url).is_err(), "{url} should be rejected");
        }
    }

    #[test]
    fn api_url_flag_accepts_plain_http_only_on_loopback() {
        for url in [
            "http://127.0.0.1:41234", // what mockito's Server::url() returns
            "http://127.1.2.3/api",
            "http://[::1]:8080",
            "http://localhost:8080",
            "http://LOCALHOST:8080",
        ] {
            assert_eq!(parse_api_url(url).as_deref(), Ok(url));
        }
    }

    #[test]
    fn api_url_flag_rejects_plain_http_off_loopback() {
        for url in [
            "http://example.com/api",
            "http://10.0.0.1",
            "http://[2001:db8::1]",
            "http://0.0.0.0:8080",
            "HTTP://example.com",
            "http://localhost.evil.example.com",
            "http://127.0.0.1.evil.example.com",
            "http://127.0.0.1@evil.example.com", // userinfo; the host is evil.example.com
        ] {
            let err = parse_api_url(url).unwrap_err();
            assert!(err.contains("https://"), "{url}: unexpected error {err:?}");
        }
    }

    #[test]
    fn default_config_file_ends_with_config_toml() {
        let path = Config::default_config_file();
        assert_eq!(path.file_name().unwrap(), "config.toml");
        assert!(path.is_absolute());
    }

    /// Parse `args` as the command line, after the program name.
    fn parse(args: &[&str]) -> Params {
        Params::try_parse_from(std::iter::once("neocities-deploy").chain(args.iter().copied()))
            .unwrap()
    }

    fn verbosity(flags: &str) -> log::LevelFilter {
        if flags.is_empty() {
            parse(&["list"]).verbosity()
        } else {
            parse(&[&format!("-{flags}"), "list"]).verbosity()
        }
    }

    #[test]
    fn verbosity_default_is_info() {
        assert_eq!(verbosity(""), log::LevelFilter::Info);
    }

    #[test]
    fn verbosity_verbose_increases() {
        assert_eq!(verbosity("v"), log::LevelFilter::Debug);
        assert_eq!(verbosity("vv"), log::LevelFilter::Trace);
        assert_eq!(verbosity(&"v".repeat(50)), log::LevelFilter::Trace);
    }

    #[test]
    fn verbosity_quiet_decreases() {
        assert_eq!(verbosity("q"), log::LevelFilter::Warn);
        assert_eq!(verbosity("qq"), log::LevelFilter::Error);
        assert_eq!(verbosity("qqq"), log::LevelFilter::Off);
        assert_eq!(verbosity(&"q".repeat(50)), log::LevelFilter::Off);
    }

    #[test]
    fn verbosity_saturates_on_overflow() {
        // 3 + 255 saturates to 255, and 3 - 255 to 0, instead of panicking.
        assert_eq!(verbosity(&"v".repeat(255)), log::LevelFilter::Trace);
        assert_eq!(verbosity(&"q".repeat(255)), log::LevelFilter::Off);
    }

    #[test]
    fn verbosity_verbose_quiet_cancel() {
        assert_eq!(verbosity("vvqq"), log::LevelFilter::Info);
    }

    fn write_config(toml_text: &str) -> tempfile::NamedTempFile {
        use std::io::Write;
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(toml_text.as_bytes()).unwrap();
        f
    }

    /// Names of the sites `each_site` runs on, for `args` and the config in
    /// `config_file`, without contacting any of them.
    fn site_names(config_file: &Path, args: &[&str]) -> Result<Vec<String>> {
        let path = config_file.to_str().unwrap();
        let args: Vec<_> = ["--config", path].iter().chain(args).copied().collect();
        let params = parse(&args);
        let ran = params.each_site(&params.config()?, "test", |name, _, _| Ok(name.to_owned()))?;
        Ok(ran.into_values().collect())
    }

    #[test]
    fn each_site_runs_on_all_sites_when_none_is_selected() {
        let f = write_config(TOML);
        assert_eq!(
            site_names(f.path(), &["list"]).unwrap(),
            ["lorem.com", "ipsum.com"]
        );
    }

    #[test]
    fn each_site_runs_on_the_selected_sites() {
        let f = write_config(TOML);
        assert_eq!(
            site_names(f.path(), &["-s", "ipsum.com", "list"]).unwrap(),
            ["ipsum.com"]
        );
    }

    #[test]
    fn each_site_with_an_unknown_site_errors() {
        let f = write_config(TOML);
        let err = site_names(f.path(), &["-s", "nope.com", "list"]).unwrap_err();
        assert!(err.to_string().contains("Site not found: nope.com"));
    }

    #[test]
    fn each_site_with_a_missing_config_runs_on_nothing() {
        let path = Path::new("/nonexistent/config/xyz.toml");
        assert_eq!(site_names(path, &["list"]).unwrap(), Vec::<String>::new());
    }

    #[test]
    fn each_site_with_a_malformed_config_errors() {
        // Treating it as empty would make `deploy` report "No sites to
        // deploy" and exit successfully.
        let f = write_config("[site.\"lorem.com\"\nauth = \"k\"\n");
        let err = site_names(f.path(), &["deploy"]).unwrap_err();
        assert!(
            format!("{err:#}").contains(&f.path().display().to_string()),
            "{err:#}"
        );
    }

    const BAD_PROXY_TOML: &str = r#"
        [site."lorem.com"]
        auth = "api_key"
        path = "/path/to/lorem"
        proxy = "not a valid proxy"

        [site."ipsum.com"]
        auth = "api_key"
        path = "/path/to/ipsum"
    "#;

    #[test]
    fn each_site_stops_when_a_client_cant_be_built() {
        let f = write_config(BAD_PROXY_TOML);
        assert!(site_names(f.path(), &["list"]).is_err());
    }

    #[test]
    fn each_site_skips_a_site_whose_client_cant_be_built_with_ignore_errors() {
        let f = write_config(BAD_PROXY_TOML);
        assert_eq!(
            site_names(f.path(), &["-i", "list"]).unwrap(),
            ["ipsum.com"]
        );
    }

    #[test]
    fn each_site_skips_a_site_whose_closure_fails_with_ignore_errors() {
        let f = write_config(TOML);
        let params = parse(&["--config", f.path().to_str().unwrap(), "-i", "list"]);
        let ran = params
            .each_site(&params.config().unwrap(), "test", |name, _, _| {
                if name == "lorem.com" {
                    Err(anyhow!("boom"))
                } else {
                    Ok(())
                }
            })
            .unwrap();
        assert_equal(ran.keys(), ["ipsum.com"]);
    }

    #[test]
    fn each_site_where_filters_before_running() {
        let f = write_config(TOML);
        let params = parse(&["--config", f.path().to_str().unwrap(), "key"]);
        let ran = params
            .each_site_where(
                &params.config().unwrap(),
                "test",
                |site| matches!(site.auth, Auth::Credentials(..)),
                |_, _, _| Ok(()),
            )
            .unwrap();
        assert_equal(ran.keys(), ["lorem.com"]);
    }
}
