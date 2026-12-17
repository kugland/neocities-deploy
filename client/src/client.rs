//  This file is part of the source code for neocities-client, a Rust      //
//  library for interacting with the https://neocities.org/ API.           //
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

//! Client for the Neocities API.

use crate::multipart::{encode_multipart_form, is_valid_upload_path};
use crate::response::{Info, ListEntry, parse_response};
use crate::{Auth, Error, Result};
use ureq::typestate::{WithBody, WithoutBody};
use ureq::{Agent, RequestBuilder};

/// Default base URL for the Neocities API.
const DEFAULT_BASE_URL: &str = "https://neocities.org/api";

/// Default user agent to use for the requests.
const DEFAULT_USER_AGENT: &str = concat!("neocities_client/", env!("CARGO_PKG_VERSION"));

/// Largest upload, in bytes, the server accepts (100 MB).
///
/// Mirrors `Site::MAX_FILE_SIZE` in `models/site.rb` of
/// <https://github.com/neocities/neocities>. The server applies it to the
/// total size of an upload request, not to each of its files, and answers
/// [`ErrorKind::TooLarge`](crate::ErrorKind::TooLarge) when it's exceeded.
pub const MAX_UPLOAD_SIZE: u64 = 100_000_000;

/// Client for the Neocities API.
///
/// Create one with [`Client::new`], then adjust it with the `with_*` methods:
///
/// ```
/// # use neocities_client::{Auth, Client};
/// let client = Client::new(Auth::from("username:password")).with_user_agent("my-tool/1.0");
/// ```
#[derive(Debug)]
pub struct Client {
    /// Agent that sends the requests.
    agent: Agent,
    /// Base URL for the Neocities API, without a trailing slash.
    base_url: String,
    /// Value of the `User-Agent` header.
    user_agent: String,
    /// Authorization sent with every request.
    auth: Auth,
}

impl Client {
    /// Create a client that authenticates with `auth`, talks to
    /// `https://neocities.org/api`, and identifies itself as
    /// `neocities_client/x.y.z`.
    #[must_use]
    pub fn new(auth: Auth) -> Self {
        Self {
            agent: Agent::new_with_defaults(),
            base_url: DEFAULT_BASE_URL.to_owned(),
            user_agent: DEFAULT_USER_AGENT.to_owned(),
            auth,
        }
    }

    /// Use `base_url` instead of `https://neocities.org/api`.
    ///
    /// Endpoints are appended as `/<endpoint>`, so `base_url` should not end
    /// with a slash.
    #[must_use]
    pub fn with_base_url(self, base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into(),
            ..self
        }
    }

    /// Send `user_agent` as the `User-Agent` header.
    #[must_use]
    pub fn with_user_agent(self, user_agent: impl Into<String>) -> Self {
        Self {
            user_agent: user_agent.into(),
            ..self
        }
    }

    /// Send the requests with `agent`, for example to use a proxy or to set
    /// timeouts.
    ///
    /// Any agent works: the client sets the request options it relies on
    /// itself, so API errors are reported as [`Error::Api`] whatever the
    /// agent's `http_status_as_error` setting.
    #[must_use]
    pub fn with_agent(self, agent: Agent) -> Self {
        Self { agent, ..self }
    }

    /// Delete one or more files from the website.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Transport`] if the request fails, [`Error::Api`] if
    /// the API returns an error, [`Error::Status`] for a 4xx/5xx status
    /// without a JSON error, and [`Error::Json`] if a successful response
    /// can't be parsed.
    pub fn delete(&self, paths: &[&str]) -> Result<()> {
        log::trace!("Deleting files {paths:?}");
        let form = paths.iter().map(|path| ("filenames[]", *path));
        let message: Option<String> =
            parse_response("message", self.post("delete").send_form(form))?;
        log::trace!("{message:?}");
        Ok(())
    }

    /// Get the website info.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Transport`] if the request fails, [`Error::Api`] if
    /// the API returns an error, [`Error::Status`] for a 4xx/5xx status
    /// without a JSON error, and [`Error::Json`] if a successful response
    /// can't be parsed.
    pub fn info(&self) -> Result<Info> {
        log::trace!("Getting website info");
        let info = parse_response("info", self.get("info").call())?;
        log::trace!("{info:?}");
        Ok(info)
    }

    /// Get an API key for the website.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Transport`] if the request fails, [`Error::Api`] if
    /// the API returns an error, [`Error::Status`] for a 4xx/5xx status
    /// without a JSON error, and [`Error::Json`] if a successful response
    /// can't be parsed.
    pub fn key(&self) -> Result<String> {
        log::trace!("Getting API key");
        let key = parse_response("api_key", self.get("key").call())?;
        log::trace!("Got an API key: <redacted>");
        Ok(key)
    }

    /// List the files on the website.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Transport`] if the request fails, [`Error::Api`] if
    /// the API returns an error, [`Error::Status`] for a 4xx/5xx status
    /// without a JSON error, and [`Error::Json`] if a successful response
    /// can't be parsed.
    pub fn list(&self) -> Result<Vec<ListEntry>> {
        log::trace!("Listing files");
        let list = parse_response("files", self.get("list").call())?;
        log::trace!("{list:?}");
        Ok(list)
    }

    /// Upload one or more files to the website.
    ///
    /// This method receives a list of tuples, each containing the path of the
    /// file and the contents of the file.
    ///
    /// ```no_run
    /// # use neocities_client::{Auth, Client, Result};
    /// # fn main() -> Result<()> {
    /// # let client = Client::new(Auth::from("faketoken"));
    /// client.upload(&[
    ///     ("/1st_file.txt", b"Contents of the first file"),
    ///     ("/2nd_file.txt", b"Contents of the second file"),
    /// ])?;
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`Error::Transport`] if the request fails, [`Error::Api`] if
    /// the API returns an error, [`Error::Status`] for a 4xx/5xx status
    /// without a JSON error, and [`Error::Json`] if a successful response
    /// can't be parsed.
    ///
    /// Returns [`Error::InvalidPath`], without sending any request, if a path
    /// is empty or contains control characters or backslashes.
    pub fn upload(&self, files: &[(&str, &[u8])]) -> Result<()> {
        // `log` evaluates the arguments only when the level is enabled.
        log::trace!(
            "Uploading files {:?}",
            files.iter().map(|(name, _)| name).collect::<Vec<_>>()
        );
        if let Some((name, _)) = files.iter().find(|(name, _)| !is_valid_upload_path(name)) {
            return Err(Error::InvalidPath((*name).to_owned()));
        }
        let (content_type, post_body) = encode_multipart_form(files);
        let request = self.post("upload").header("Content-Type", &content_type);
        let message: Option<String> = parse_response("message", request.send(&post_body[..]))?;
        log::trace!("{message:?}");
        Ok(())
    }

    /// Start a GET request to `endpoint`.
    fn get(&self, endpoint: &str) -> RequestBuilder<WithoutBody> {
        self.prepare(self.agent.get(&format!("{}/{endpoint}", self.base_url)))
    }

    /// Start a POST request to `endpoint`.
    fn post(&self, endpoint: &str) -> RequestBuilder<WithBody> {
        self.prepare(self.agent.post(&format!("{}/{endpoint}", self.base_url)))
    }

    /// Set the options and headers every API request needs.
    ///
    /// The API reports errors as JSON bodies of 4xx/5xx responses, which
    /// [`parse_response`] reads, so those responses must not be turned into
    /// [`ureq::Error::StatusCode`]. This is set here, per request, so that it
    /// holds whatever agent the client was given.
    fn prepare<B>(&self, request: RequestBuilder<B>) -> RequestBuilder<B> {
        request
            .config()
            .http_status_as_error(false)
            .build()
            .header("User-Agent", &self.user_agent)
            .header("Accept", "application/json")
            .header("Accept-Charset", "utf-8")
            .header("Authorization", &self.auth.header())
    }
}
