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
    #[allow(clippy::doc_markdown)]
    #[clap(long, global = true, value_name = "URL", value_parser = parse_api_url)]
    pub api_url: Option<String>,
    /// Upload .git, and .env and .env.* files, which are otherwise ignored.
    #[clap(long, global = true)]
    pub no_default_ignores: bool,
    /// More verbosity.
    #[clap(short, long, global = true, action = Count)]
    verbose: Option<u8>,
    /// Less verbosity.
    #[clap(short, long, global = true, action = Count)]
    quiet: Option<u8>,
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

    /// Load configuration from configuration file specified in the command
    /// line.
    pub fn config(&self) -> Result<Config> {
        Config::load(self.config_file())
    }

    /// Get the verbosity level for this program.
    #[allow(dead_code)]
    pub fn verbosity(&self) -> log::LevelFilter {
        use log::LevelFilter::{Debug, Error, Info, Off, Trace, Warn};
        let numeric_level = 3_u8
            .saturating_add(self.verbose.unwrap_or(0))
            .saturating_sub(self.quiet.unwrap_or(0));
        match numeric_level {
            0 => Off,
            1 => Error,
            2 => Warn,
            3 => Info,
            4 => Debug,
            _ => Trace,
        }
    }

    /// Get the sites to work with, as specified in the command line or all
    /// the available sites if none is specified.
    pub fn sites(&self) -> Result<Vec<(String, Site)>> {
        let config = Config::load_or_default(self.config_file())?;

        let names: Vec<_> = if self.sites.is_empty() {
            config.sites.keys().collect()
        } else {
            self.sites.iter().collect()
        };

        names
            .into_iter()
            .map(|name| {
                let site = config
                    .sites
                    .get(name)
                    .ok_or_else(|| anyhow!("Site not found: {name}"))?;
                Ok((name.to_owned(), site.to_owned()))
            })
            .collect::<Result<Vec<_>>>()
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
    /// configuration files still load; a warning is logged when it is
    /// present. Never written back, so saving the configuration removes it.
    #[serde(skip_serializing)]
    pub free_account: Option<bool>,
    /// Path to the local directory.
    pub path: String,
    /// Proxy to use for HTTP requests.
    pub proxy: Option<String>,
}

impl Config {
    /// Load the configuration from a file.
    pub fn load(path: impl Into<PathBuf>) -> Result<Self> {
        let path = path.into();
        log::trace!("Loading configuration from {}", path.display());
        let contents = fs::read_to_string(&path)
            .with_context(|| format!("Failed to read {}", path.display()))?;
        let config = toml::from_str(&contents)
            .with_context(|| format!("Failed to parse {}", path.display()))?;
        log::trace!("{config:#?}");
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

    /// Whether a site is present in the configuration.
    pub fn has_site(&self, name: &str) -> bool {
        self.sites.contains_key(name)
    }

    /// Insert a site into the configuration.
    pub fn insert_site(&mut self, name: String, site: Site) {
        self.sites.insert(name, site);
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
        let auth = self.auth.clone();
        let agent = {
            let mut builder = Agent::config_builder().http_status_as_error(false);
            if let Some(proxy) = &self.proxy {
                builder = builder.proxy(Some(Proxy::new(proxy)?));
            }
            builder.build().into()
        };
        let mut client_builder = Client::builder();
        if let Some(api_url) = api_url {
            client_builder.base_url(api_url.to_owned());
        }
        Ok(client_builder.ureq_agent(agent).auth(auth).build()?)
    }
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
    if parsed.scheme() == "http" && !is_loopback_url(url) {
        return Err(
            "plain http:// is only allowed for 127.0.0.1, ::1 or localhost; use https://"
                .to_owned(),
        );
    }
    Ok(url.trim_end_matches('/').to_owned())
}

/// Whether `url` is an `http(s)` URL whose host is a loopback address or
/// `localhost`.
fn is_loopback_url(url: &str) -> bool {
    let Ok(url) = Url::parse(url) else {
        return false;
    };
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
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
        assert_eq!(lorem.path, "/path/to/lorem");
        assert_eq!(lorem.proxy, Some("http://localhost:8080".to_string()));
        assert_eq!(ipsum.auth, Auth::from("api_key"));
        assert_eq!(ipsum.path, "/path/to/ipsum");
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
        config.insert_site(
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
            path: "/path/to/site".to_owned(),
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

    fn make_params(verbose: Option<u8>, quiet: Option<u8>) -> Params {
        Params {
            config: None,
            sites: vec![],
            ignore_errors: false,
            api_url: None,
            no_default_ignores: false,
            verbose,
            quiet,
            command: Command::List { json: false },
        }
    }

    #[test]
    fn verbosity_default_is_info() {
        assert_eq!(make_params(None, None).verbosity(), log::LevelFilter::Info);
    }

    #[test]
    fn verbosity_verbose_increases() {
        assert_eq!(
            make_params(Some(1), None).verbosity(),
            log::LevelFilter::Debug
        );
        assert_eq!(
            make_params(Some(2), None).verbosity(),
            log::LevelFilter::Trace
        );
        assert_eq!(
            make_params(Some(50), None).verbosity(),
            log::LevelFilter::Trace
        );
    }

    #[test]
    fn verbosity_quiet_decreases() {
        assert_eq!(
            make_params(None, Some(1)).verbosity(),
            log::LevelFilter::Warn
        );
        assert_eq!(
            make_params(None, Some(2)).verbosity(),
            log::LevelFilter::Error
        );
        assert_eq!(
            make_params(None, Some(3)).verbosity(),
            log::LevelFilter::Off
        );
        assert_eq!(
            make_params(None, Some(50)).verbosity(),
            log::LevelFilter::Off
        );
    }

    #[test]
    fn verbosity_saturates_on_overflow() {
        // verbose=255 + 3 base saturates to 255, not panic.
        assert_eq!(
            make_params(Some(255), None).verbosity(),
            log::LevelFilter::Trace
        );
        // quiet=255 saturates 0 - 252, ends at 0 → Off.
        assert_eq!(
            make_params(None, Some(255)).verbosity(),
            log::LevelFilter::Off
        );
    }

    #[test]
    fn verbosity_verbose_quiet_cancel() {
        assert_eq!(
            make_params(Some(2), Some(2)).verbosity(),
            log::LevelFilter::Info
        );
    }

    fn write_config(toml_text: &str) -> tempfile::NamedTempFile {
        use std::io::Write;
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(toml_text.as_bytes()).unwrap();
        f
    }

    #[test]
    fn sites_returns_all_when_filter_empty() {
        let f = write_config(TOML);
        let params = Params {
            config: Some(f.path().to_path_buf()),
            sites: vec![],
            ignore_errors: false,
            api_url: None,
            no_default_ignores: false,
            verbose: None,
            quiet: None,
            command: Command::List { json: false },
        };
        let sites = params.sites().unwrap();
        let names: Vec<_> = sites.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, vec!["lorem.com", "ipsum.com"]);
    }

    #[test]
    fn sites_filters_to_requested() {
        let f = write_config(TOML);
        let params = Params {
            config: Some(f.path().to_path_buf()),
            sites: vec!["ipsum.com".to_owned()],
            ignore_errors: false,
            api_url: None,
            no_default_ignores: false,
            verbose: None,
            quiet: None,
            command: Command::List { json: false },
        };
        let sites = params.sites().unwrap();
        assert_eq!(sites.len(), 1);
        assert_eq!(sites[0].0, "ipsum.com");
    }

    #[test]
    fn sites_unknown_name_errors() {
        let f = write_config(TOML);
        let params = Params {
            config: Some(f.path().to_path_buf()),
            sites: vec!["nope.com".to_owned()],
            ignore_errors: false,
            api_url: None,
            no_default_ignores: false,
            verbose: None,
            quiet: None,
            command: Command::List { json: false },
        };
        let err = params.sites().unwrap_err();
        assert!(err.to_string().contains("Site not found: nope.com"));
    }

    #[test]
    fn sites_missing_config_returns_empty() {
        let params = Params {
            config: Some(PathBuf::from("/nonexistent/config/xyz.toml")),
            sites: vec![],
            ignore_errors: false,
            api_url: None,
            no_default_ignores: false,
            verbose: None,
            quiet: None,
            command: Command::List { json: false },
        };
        assert_eq!(params.sites().unwrap(), Vec::<(String, Site)>::new());
    }

    #[test]
    fn sites_malformed_config_errors() {
        // Treating it as empty would make `deploy` report "No sites to
        // deploy" and exit successfully.
        let f = write_config("[site.\"lorem.com\"\nauth = \"k\"\n");
        let params = Params {
            config: Some(f.path().to_path_buf()),
            sites: vec![],
            ignore_errors: false,
            api_url: None,
            no_default_ignores: false,
            verbose: None,
            quiet: None,
            command: Command::Deploy,
        };
        let err = params.sites().unwrap_err();
        assert!(
            format!("{err:#}").contains(&f.path().display().to_string()),
            "{err:#}"
        );
    }
}
