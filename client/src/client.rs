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

use crate::response::{Info, ListEntry, parse_response};
use crate::{Auth, Error, ErrorKind, Result};
use derive_builder::Builder;
use typed_path::Utf8UnixPath;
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
/// [`ErrorKind::TooLarge`] when it's exceeded.
pub const MAX_UPLOAD_SIZE: u64 = 100_000_000;

/// List of file extensions allowed for free accounts.
///
/// Mirrors `Site::VALID_EXTENSIONS` in `models/site.rb` of
/// <https://github.com/neocities/neocities>, plus `pub`. The server also
/// accepts any file it detects as text or JSON, whatever its extension,
/// which can't be decided from the extension alone; `pub` files are
/// almost always text.
const ALLOWED_EXTS_FOR_FREE_ACCOUNTS: &[&str] = &[
    "apng",
    "asc",
    "atom",
    "avif",
    "bin",
    "cjs",
    "css",
    "csv",
    "dae",
    "eot",
    "epub",
    "geojson",
    "gif",
    "glb",
    "glsl",
    "gltf",
    "gpg",
    "htm",
    "html",
    "ico",
    "jpeg",
    "jpg",
    "js",
    "json",
    "jxl",
    "key",
    "kml",
    "knowl",
    "less",
    "manifest",
    "map",
    "markdown",
    "md",
    "mf",
    "mid",
    "midi",
    "mjs",
    "mtl",
    "obj",
    "opml",
    "osdx",
    "otf",
    "pdf",
    "pgp",
    "pls",
    "png",
    "pub",
    "py",
    "rdf",
    "resolvehandle",
    "rss",
    "sass",
    "scss",
    "sf2",
    "svg",
    "text",
    "toml",
    "ts",
    "tsv",
    "ttf",
    "txt",
    "webapp",
    "webmanifest",
    "webp",
    "woff",
    "woff2",
    "xcf",
    "xml",
    "xsl",
    "xslt",
    "yaml",
    "yml",
];

/// Client for the Neocities API.
///
/// This struct is used to make requests to the Neocities API. It can be built
/// using the [`Client::builder()`](#method.builder) method, which returns a
/// [`ClientBuilder`](struct.ClientBuilder.html) struct.
///
/// ```
/// # use neocities_client::{Auth, Client};
/// let client = Client::builder()
///    .auth(Auth::from("username:password"))
///    .build()
///    .unwrap();
/// ```
#[derive(Debug, Builder)]
pub struct Client {
    /// Instance of [`ureq::Agent`] to use for the requests.
    ///
    /// Override this if you want to customize the [`Agent`](ureq::Agent), for
    /// example, to use a proxy, to set a timeout, to add middlewares, *&c*.
    #[builder(default = "Agent::config_builder().http_status_as_error(false).build().into()")]
    ureq_agent: Agent,
    /// Base URL for the Neocities API.
    ///
    /// Defaults to `https://neocities.org/api`.
    ///
    /// This is overridable for testing purposes.
    #[builder(default = "DEFAULT_BASE_URL.to_owned()")]
    base_url: String,
    /// User agent to use for the requests
    ///
    /// Defaults to `neocities_client/x.y.z`
    #[builder(default = "DEFAULT_USER_AGENT.to_owned()")]
    user_agent: String,
    /// Authorization that will be used for the requests.
    auth: Auth,
}

/// Client for the Neocities API.
#[allow(clippy::result_large_err)]
impl Client {
    /// Return a new [`ClientBuilder`] struct.
    #[must_use]
    pub fn builder() -> ClientBuilder {
        ClientBuilder::default()
    }

    /// Delete one or more files from the website.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Transport`] if the request fails, [`Error::Api`] if
    /// the API returns an error (or a 4xx/5xx status without a JSON body),
    /// and [`Error::Json`] if a successful response can't be parsed.
    pub fn delete(&self, paths: &[&str]) -> Result<()> {
        #[cfg(debug_assertions)]
        log::trace!("Deleting files {paths:?}");
        let form = paths
            .iter()
            .map(|path| ("filenames[]", *path))
            .collect::<Vec<_>>();
        self.make_post_request("delete")
            .send_form(form)
            .map_err(Error::from)
            .and_then(|res| parse_response::<String>("message", res))
            .inspect(|msg| log::trace!("{msg}"))
            .inspect_err(|e| log::debug!("{e}"))
            .and(Ok(()))
    }

    /// Get the website info.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Transport`] if the request fails, [`Error::Api`] if
    /// the API returns an error (or a 4xx/5xx status without a JSON body),
    /// and [`Error::Json`] if a successful response can't be parsed.
    pub fn info(&self) -> Result<Info> {
        #[cfg(debug_assertions)]
        log::trace!("Getting website info");
        self.make_get_request("info")
            .call()
            .map_err(Error::from)
            .and_then(|res| parse_response::<Info>("info", res))
            .inspect(|info| log::trace!("{info:?}"))
            .inspect_err(|e| log::debug!("{e}"))
    }

    /// Get an API key for the website.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Transport`] if the request fails, [`Error::Api`] if
    /// the API returns an error (or a 4xx/5xx status without a JSON body),
    /// and [`Error::Json`] if a successful response can't be parsed.
    pub fn key(&self) -> Result<String> {
        #[cfg(debug_assertions)]
        log::trace!("Getting API key");
        self.make_get_request("key")
            .call()
            .map_err(Error::from)
            .and_then(|res| parse_response::<String>("api_key", res))
            .inspect(|_| log::trace!("Got an API key: <redacted>"))
            .inspect_err(|e| log::debug!("{e}"))
    }

    /// List the files on the website.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Transport`] if the request fails, [`Error::Api`] if
    /// the API returns an error (or a 4xx/5xx status without a JSON body),
    /// and [`Error::Json`] if a successful response can't be parsed.
    pub fn list(&self) -> Result<Vec<ListEntry>> {
        #[cfg(debug_assertions)]
        log::trace!("Listing files");
        self.make_get_request("list")
            .call()
            .map_err(Error::from)
            .and_then(|res| parse_response::<Vec<ListEntry>>("files", res))
            .inspect(|list| log::trace!("{list:?}"))
            .inspect_err(|e| log::debug!("{e}"))
    }

    /// Upload one or more files to the website.
    ///
    /// This method receives a list of tuples, each containing the path of the
    /// file and the contents of the file.
    ///
    /// ```no_run
    /// # use neocities_client::{Auth, Client, Result};
    /// # fn main() -> Result<()> {
    /// # let client = Client::builder().auth(Auth::from("faketoken")).build().unwrap();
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
    /// the API returns an error (or a 4xx/5xx status without a JSON body),
    /// and [`Error::Json`] if a successful response can't be parsed.
    ///
    /// Returns [`Error::Api`] with [`ErrorKind::InvalidFilename`], without
    /// sending any request, if a path is not a valid upload path.
    pub fn upload(&self, files: &[(&str, &[u8])]) -> Result<()> {
        #[cfg(debug_assertions)]
        log::trace!(
            "Uploading files {:?}",
            files.iter().map(|(name, _)| name).collect::<Vec<_>>()
        );
        if let Some((name, _)) = files.iter().find(|(name, _)| !is_valid_upload_path(name)) {
            return Err(Error::Api {
                message: format!("{name:?} is not a valid filename"),
                kind: ErrorKind::InvalidFilename,
            });
        }
        let (content_type, post_body) = encode_multipart_form(files);
        self.make_post_request("upload")
            .header("Content-Type", &content_type)
            .send(&post_body[..])
            .map_err(Error::from)
            .and_then(|res| parse_response::<String>("message", res))
            .inspect(|list| log::trace!("{list:?}"))
            .inspect_err(|e| log::debug!("{e}"))
            .and(Ok(()))
    }

    /// Check whether the given path has an extension free accounts can host.
    ///
    /// If `free_account` is `false`, this method always returns `true`.
    /// Otherwise, it checks, case-insensitively, that the file extension of
    /// the given path is in the list of extensions allowed for free accounts.
    ///
    /// This is only a guess: the server also accepts files of other types
    /// that it detects as text or JSON, so this may reject files the server
    /// would accept. To find out for sure, upload the file and check for
    /// [`ErrorKind::InvalidFileType`].
    ///
    /// For more information, see <https://neocities.org/site_files/allowed_types>.
    ///
    /// ```
    /// # #![allow(deprecated)]
    /// # use neocities_client::Client;
    /// assert!(Client::has_allowed_extension(true, "hello.txt"));
    /// assert!(!Client::has_allowed_extension(true, "hello.exe"));
    /// assert!(Client::has_allowed_extension(false, "hello.exe"));
    /// ```
    #[deprecated(
        note = "the server decides which files a site can host; upload the file and check \
                for `ErrorKind::InvalidFileType` instead"
    )]
    #[must_use]
    pub fn has_allowed_extension(free_account: bool, path: &str) -> bool {
        if !free_account {
            return true;
        }
        let ext = Utf8UnixPath::new(path)
            .extension()
            .unwrap_or_default()
            .to_ascii_lowercase();
        ALLOWED_EXTS_FOR_FREE_ACCOUNTS.contains(&ext.as_str())
    }

    /// Build a new GET request with the given path.
    ///
    /// This method will set the appropriate headers, including the
    /// `Authorization` header.
    fn make_get_request(&self, path: &str) -> RequestBuilder<WithoutBody> {
        let path = format!("{}/{}", self.base_url, path);
        self.ureq_agent
            .get(&path)
            .header("User-Agent", &self.user_agent)
            .header("Accept", "application/json")
            .header("Accept-Charset", "utf-8")
            .header("Authorization", &self.auth.header())
    }

    /// Build a new POST request with the given path.
    ///
    /// This method will set the appropriate headers, including the
    /// `Authorization` header.
    fn make_post_request(&self, path: &str) -> RequestBuilder<WithBody> {
        let path = format!("{}/{}", self.base_url, path);
        self.ureq_agent
            .post(&path)
            .header("User-Agent", &self.user_agent)
            .header("Accept", "application/json")
            .header("Accept-Charset", "utf-8")
            .header("Authorization", &self.auth.header())
    }
}

/// Whether the given path can be sent as a multipart field name and is
/// accepted by Neocities.
///
/// Neocities takes the remote path from the `name` parameter of each part,
/// and rejects control characters (which also cannot be carried in a
/// multipart header) and backslashes. Rejecting them here gives a clear error
/// instead of a confusing `missing_files` response.
fn is_valid_upload_path(path: &str) -> bool {
    !path.is_empty() && !path.chars().any(|c| c < ' ' || c == '\\')
}

/// Encode the given files as a `multipart/form-data` body, with one part per
/// file.
///
/// The paths must satisfy [`is_valid_upload_path`].
///
/// Returns the value for the `Content-Type` header (which carries the
/// randomly generated boundary) and the encoded body.
fn encode_multipart_form(files: &[(&str, &[u8])]) -> (String, Vec<u8>) {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};

    // `RandomState` is seeded randomly by the OS, so each hasher yields
    // unpredictable output. 32 hex digits (128 bits) make a collision with
    // the file contents practically impossible.
    let rand = || RandomState::new().build_hasher().finish();
    let boundary = format!("{}{:016x}{:016x}", "-".repeat(36), rand(), rand());

    let mut body = Vec::new();
    for (name, content) in files {
        // Neocities does not percent-decode the name, but its multipart
        // parser (Rack) handles backslash escapes inside the quoted `name`
        // parameter, so this is the only way to send a literal double quote.
        let name = name.replace('"', "\\\"");
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"; \
                 filename=\"file\"\r\nContent-Type: application/octet-stream\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(content);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());

    let content_type = format!("multipart/form-data; boundary={boundary}");
    (content_type, body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ErrorKind;
    use indoc::indoc;
    use mockito::{Matcher, Server};
    use serde_json::json;

    #[test]
    fn delete_ok() {
        let mut server = Server::new();
        let mock = server
            .mock("POST", "/delete")
            .match_header("Accept", "application/json")
            .match_header("Accept-Charset", "utf-8")
            .match_header("Authorization", "Basic dXNlcm5hbWU6cGFzc3dvcmQ=")
            .match_body(Matcher::UrlEncoded(
                "filenames[]".to_owned(),
                "hello.txt".to_owned(),
            ))
            .with_status(200)
            .with_header("Content-Type", "application/json")
            .with_body(
                json!({ "result": "success", "message": "file(s) have been deleted" }).to_string(),
            )
            .create();
        let client = Client::builder()
            .base_url(server.url())
            .auth(Auth::from("username:password"))
            .build()
            .unwrap();
        client.delete(&["hello.txt"]).unwrap();
        mock.assert();
    }

    #[test]
    fn delete_err() {
        let mut server = Server::new();
        let mock = server
            .mock("POST", "/delete")
            .match_header("Accept", "application/json")
            .match_header("Accept-Charset", "utf-8")
            .match_header("Authorization", "Basic dXNlcm5hbWU6cGFzc3dvcmQ=")
            .match_body(Matcher::UrlEncoded(
                "filenames[]".to_owned(),
                "hello.txt".to_owned(),
            ))
            .with_status(200)
            .with_header("Content-Type", "application/json")
            .with_body(
                json!({
                    "result": "error",
                    "error_type": "missing_files",
                    "message": "img1.jpg was not found on your site, canceled deleting"
                })
                .to_string(),
            )
            .create();
        let client = Client::builder()
            .base_url(server.url())
            .auth(Auth::from("username:password"))
            .build()
            .unwrap();
        let err = client.delete(&["hello.txt"]).unwrap_err();
        mock.assert();
        assert!(matches!(
            err,
            Error::Api {
                kind: ErrorKind::MissingFiles,
                ..
            }
        ));
    }

    #[test]
    fn info() {
        let mut server = Server::new();
        let mock = server
            .mock("GET", "/info")
            .match_header("Accept", "application/json")
            .match_header("Accept-Charset", "utf-8")
            .match_header("Authorization", "Basic dXNlcm5hbWU6cGFzc3dvcmQ=")
            .with_status(200)
            .with_header("Content-Type", "application/json")
            .with_body(
                json!({
                    "result": "success",
                    "info": {
                        "sitename": "youpi",
                        "views": 235_684,
                        "hits": 1_487_423,
                        "created_at": "Sat, 29 Jun 2013 10:11:38 -0000",
                        "last_updated": "Fri, 01 Dec 2017 18:47:51 -0000",
                        "domain": null,
                        "supporter": true,
                        "tags": ["anime", "music", "videogames", "personal", "art"]
                    }
                })
                .to_string(),
            )
            .create();
        let client = Client::builder()
            .base_url(server.url())
            .auth(Auth::from("username:password"))
            .build()
            .unwrap();
        let info = client.info().unwrap();
        mock.assert();
        assert_eq!(info.sitename, "youpi");
        assert_eq!(info.views, 235_684);
        assert_eq!(info.hits, 1_487_423);
        assert_eq!(info.created_at, "Sat, 29 Jun 2013 10:11:38 -0000");
        assert_eq!(
            info.last_updated.unwrap(),
            "Fri, 01 Dec 2017 18:47:51 -0000"
        );
        assert_eq!(info.domain, None);
        assert!(info.supporter);
        assert_eq!(
            info.tags,
            vec!["anime", "music", "videogames", "personal", "art"]
        );
    }

    #[test]
    fn key_ok() {
        let mut server = Server::new();
        let mock = server
            .mock("GET", "/key")
            .match_header("Accept", "application/json")
            .match_header("Accept-Charset", "utf-8")
            .match_header("Authorization", "Basic dXNlcm5hbWU6cGFzc3dvcmQ=")
            .with_status(200)
            .with_header("Content-Type", "application/json")
            .with_body(
                json!({ "result": "success", "api_key": "c6275ca833ac06c83926ccb00dff4c82" })
                    .to_string(),
            )
            .create();
        let client = Client::builder()
            .base_url(server.url())
            .auth(Auth::from("username:password"))
            .build()
            .unwrap();
        let key = client.key().unwrap();
        mock.assert();
        assert_eq!(key, "c6275ca833ac06c83926ccb00dff4c82");
    }

    #[test]
    fn key_err() {
        let mut server = Server::new();
        let mock = server
            .mock("GET", "/key")
            .match_header("Accept", "application/json")
            .match_header("Accept-Charset", "utf-8")
            .match_header("Authorization", "Basic dXNlcm5hbWU6cGFzc3dvcmQ=")
            .with_status(200)
            .with_header("Content-Type", "application/json")
            .with_body(
                json!({
                    "result": "error",
                    "error_type": "invalid_auth",
                    "message": "invalid credentials - please check your username and password (or your api key)"
                })
                .to_string(),
            )
            .create();
        let client = Client::builder()
            .base_url(server.url())
            .auth(Auth::from("username:password"))
            .build()
            .unwrap();
        let key = client.key().unwrap_err();
        mock.assert();
        assert!(matches!(
            key,
            Error::Api {
                kind: ErrorKind::InvalidAuth,
                ..
            }
        ));
    }

    #[test]
    fn list() {
        let mut server = Server::new();
        let mock = server
            .mock("GET", "/list")
            .match_header("Accept", "application/json")
            .match_header("Accept-Charset", "utf-8")
            .match_header("Authorization", "Basic dXNlcm5hbWU6cGFzc3dvcmQ=")
            .with_status(200)
            .with_header("Content-Type", "application/json")
            .with_body(
                json!({
                    "result": "success",
                    "files": [{
                        "path": "index.html",
                        "is_directory": false,
                        "size": 1023,
                        "created_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                        "updated_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                        "sha1_hash": "c8aac06f343c962a24a7eb111aad739ff48b7fb1"
                    }, {
                        "path": "not_found.html",
                        "is_directory": false,
                        "size": 271,
                        "created_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                        "updated_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                        "sha1_hash": "cfdf0bda2557c322be78302da23c32fec72ffc0b"
                    }, {
                        "path": "images",
                        "is_directory": true,
                        "created_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                        "updated_at": "Sat, 13 Feb 2016 03:04:00 -0000"
                    }, {
                        "path": "images/cat.png",
                        "is_directory": false,
                        "size": 16793,
                        "created_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                        "updated_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                        "sha1_hash": "41fe08fc0dd44e79f799d03ece903e62be25dc7d"
                    }]
                })
                .to_string(),
            )
            .create();
        let client = Client::builder()
            .base_url(server.url())
            .auth(Auth::from("username:password"))
            .build()
            .unwrap();
        let list = client.list().unwrap();
        mock.assert();
        assert_eq!(list.len(), 4);
        assert_eq!(list[0].path, "index.html");
        assert!(!list[0].is_directory);
        assert_eq!(list[0].size, Some(1023));
        assert_eq!(list[0].created_at, "Sat, 13 Feb 2016 03:04:00 -0000");
        assert_eq!(list[0].updated_at, "Sat, 13 Feb 2016 03:04:00 -0000");
        assert_eq!(
            list[0].sha1_hash.clone().unwrap(),
            "c8aac06f343c962a24a7eb111aad739ff48b7fb1"
        );
        assert_eq!(list[1].path, "not_found.html");
        assert!(!list[1].is_directory);
        assert_eq!(list[1].size, Some(271));
        assert_eq!(list[1].created_at, "Sat, 13 Feb 2016 03:04:00 -0000");
        assert_eq!(list[1].updated_at, "Sat, 13 Feb 2016 03:04:00 -0000");
        assert_eq!(
            list[1].sha1_hash.clone().unwrap(),
            "cfdf0bda2557c322be78302da23c32fec72ffc0b"
        );
        assert_eq!(list[2].path, "images");
        assert!(list[2].is_directory);
        assert_eq!(list[2].size, None);
        assert_eq!(list[2].created_at, "Sat, 13 Feb 2016 03:04:00 -0000");
        assert_eq!(list[2].updated_at, "Sat, 13 Feb 2016 03:04:00 -0000");
        assert_eq!(list[2].sha1_hash, None);
        assert_eq!(list[3].path, "images/cat.png");
        assert!(!list[3].is_directory);
        assert_eq!(list[3].size, Some(16793));
        assert_eq!(list[3].created_at, "Sat, 13 Feb 2016 03:04:00 -0000");
        assert_eq!(list[3].updated_at, "Sat, 13 Feb 2016 03:04:00 -0000");
        assert_eq!(
            list[3].sha1_hash.clone().unwrap(),
            "41fe08fc0dd44e79f799d03ece903e62be25dc7d"
        );
    }

    /// Extract the boundary from a `multipart/form-data` content type.
    fn boundary_of(content_type: &str) -> &str {
        content_type
            .strip_prefix("multipart/form-data; boundary=")
            .expect("unexpected content type")
    }

    #[test]
    fn multipart_content_type_boundary_matches_body() {
        let (content_type, body) = encode_multipart_form(&[("a.txt", b"A"), ("b.txt", b"B")]);
        let boundary = boundary_of(&content_type);
        assert_eq!(boundary.len(), 68);
        assert_eq!(&boundary[..36], "-".repeat(36));
        assert!(boundary[36..].bytes().all(|b| b.is_ascii_hexdigit()));
        let expected = format!(
            "--{boundary}\r\n\
             Content-Disposition: form-data; name=\"a.txt\"; filename=\"file\"\r\n\
             Content-Type: application/octet-stream\r\n\r\nA\r\n\
             --{boundary}\r\n\
             Content-Disposition: form-data; name=\"b.txt\"; filename=\"file\"\r\n\
             Content-Type: application/octet-stream\r\n\r\nB\r\n\
             --{boundary}--\r\n"
        );
        assert_eq!(body, expected.as_bytes());
    }

    #[test]
    fn multipart_no_files_is_only_closing_delimiter() {
        let (content_type, body) = encode_multipart_form(&[]);
        let boundary = boundary_of(&content_type);
        assert_eq!(body, format!("--{boundary}--\r\n").as_bytes());
    }

    #[test]
    fn multipart_preserves_binary_content() {
        let content: Vec<u8> = (0..=255).collect();
        let (content_type, body) = encode_multipart_form(&[("bin", &content)]);
        let boundary = boundary_of(&content_type);
        let header = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"bin\"; filename=\"file\"\r\n\
             Content-Type: application/octet-stream\r\n\r\n"
        );
        let footer = format!("\r\n--{boundary}--\r\n");
        assert_eq!(body.len(), header.len() + content.len() + footer.len());
        assert!(body.starts_with(header.as_bytes()));
        assert!(body.ends_with(footer.as_bytes()));
        assert_eq!(&body[header.len()..header.len() + content.len()], content);
    }

    #[test]
    fn multipart_escapes_double_quotes_in_names_with_backslash() {
        let (_, body) = encode_multipart_form(&[("dir/a\"b.txt", b"x")]);
        let body = String::from_utf8(body).unwrap();
        let header_line = body.lines().nth(1).unwrap();
        assert_eq!(
            header_line,
            "Content-Disposition: form-data; name=\"dir/a\\\"b.txt\"; filename=\"file\""
        );
    }

    #[test]
    fn multipart_does_not_percent_encode_names() {
        let (_, body) = encode_multipart_form(&[("50%25off.txt", b"x")]);
        let body = String::from_utf8(body).unwrap();
        assert!(body.contains("name=\"50%25off.txt\""));
    }

    #[test]
    fn upload_path_validation() {
        for ok in [
            "a.txt",
            "dir/a.txt",
            "a\"b.txt",
            "50%off.txt",
            "ünïcode.txt",
            "a b.txt",
        ] {
            assert!(is_valid_upload_path(ok), "{ok:?} should be valid");
        }
        for bad in [
            "",
            "a\nb.txt",
            "a\rb.txt",
            "a\r\nb.txt",
            "a\tb.txt",
            "a\0b.txt",
            "a\\b.txt",
        ] {
            assert!(!is_valid_upload_path(bad), "{bad:?} should be invalid");
        }
    }

    #[test]
    fn upload_rejects_invalid_paths_without_sending_a_request() {
        // The mock server has no routes, so any request would produce a
        // different error.
        let server = Server::new();
        let client = Client::builder()
            .base_url(server.url())
            .auth(Auth::from("username:password"))
            .build()
            .unwrap();
        for bad in ["a\nb.txt", "a\rb.txt", "a\\b.txt"] {
            let err = client.upload(&[("ok.txt", b"x"), (bad, b"x")]).unwrap_err();
            assert!(
                matches!(
                    err,
                    Error::Api {
                        kind: ErrorKind::InvalidFilename,
                        ..
                    }
                ),
                "{bad:?}: {err:?}"
            );
        }
    }

    #[test]
    fn multipart_boundary_differs_between_calls() {
        let boundaries: std::collections::HashSet<_> =
            (0..100).map(|_| encode_multipart_form(&[]).0).collect();
        assert_eq!(boundaries.len(), 100);
    }

    #[test]
    fn upload_ok() {
        let content_type =
            Matcher::Regex("multipart/form-data; boundary=--------+[-A-Za-z0-9_]{32}".to_owned());
        let body = Matcher::Regex(
            indoc! {"
                --------+[-A-Za-z0-9_]{32}\r\n\
                Content-Disposition: form-data; name=\"hello.txt\"; filename=\"file\"\r\n\
                Content-Type: application/octet-stream\r\n\
                \r\n\
                Hello, world!\n\r\n\
                --------+[-A-Za-z0-9_]{32}\r\n\
                Content-Disposition: form-data; name=\"hello1.txt\"; filename=\"file\"\r\n\
                Content-Type: application/octet-stream\r\n\
                \r\n\
                Hello, world!\n\r\n\
                --------+[-A-Za-z0-9_]{32}--\r\n\
            "}
            .to_owned(),
        );
        let mut server = Server::new();
        let mock = server
            .mock("POST", "/upload")
            .match_header("Accept", "application/json")
            .match_header("Accept-Charset", "utf-8")
            .match_header("Authorization", "Basic dXNlcm5hbWU6cGFzc3dvcmQ=")
            .match_header("Content-Type", content_type)
            .match_body(body)
            .with_status(200)
            .with_header("Content-Type", "application/json")
            .with_body(
                json!({
                    "result": "success",
                    "message": "your file(s) have been successfully uploaded"
                })
                .to_string(),
            )
            .create();
        let content = b"Hello, world!\n";
        let client = Client::builder()
            .base_url(server.url())
            .auth(Auth::from("username:password"))
            .build()
            .unwrap();
        client
            .upload(&[("hello.txt", content), ("hello1.txt", content)])
            .unwrap();
        mock.assert();
    }

    #[test]
    fn upload_err_invalid_file_type() {
        let mut server = Server::new();
        let mock = server
            .mock("POST", "/upload")
            .with_status(200)
            .with_header("Content-Type", "application/json")
            .with_body(
                json!({
                    "result": "error",
                    "error_type": "invalid_file_type",
                    "message": "evil.exe is not a supported file type"
                })
                .to_string(),
            )
            .create();
        let client = Client::builder()
            .base_url(server.url())
            .auth(Auth::from("username:password"))
            .build()
            .unwrap();
        let err = client.upload(&[("evil.exe", b"x")]).unwrap_err();
        mock.assert();
        assert!(matches!(
            err,
            Error::Api {
                kind: ErrorKind::InvalidFileType,
                ..
            }
        ));
    }

    #[test]
    fn delete_cannot_delete_index() {
        let mut server = Server::new();
        let mock = server
            .mock("POST", "/delete")
            .with_status(200)
            .with_header("Content-Type", "application/json")
            .with_body(
                json!({
                    "result": "error",
                    "error_type": "cannot_delete_index",
                    "message": "you cannot delete index.html"
                })
                .to_string(),
            )
            .create();
        let client = Client::builder()
            .base_url(server.url())
            .auth(Auth::from("username:password"))
            .build()
            .unwrap();
        let err = client.delete(&["index.html"]).unwrap_err();
        mock.assert();
        assert!(matches!(
            err,
            Error::Api {
                kind: ErrorKind::CannotDeleteIndex,
                ..
            }
        ));
    }

    #[test]
    fn delete_cannot_delete_site_directory() {
        let mut server = Server::new();
        let mock = server
            .mock("POST", "/delete")
            .with_status(200)
            .with_header("Content-Type", "application/json")
            .with_body(
                json!({
                    "result": "error",
                    "error_type": "cannot_delete_site_directory",
                    "message": "you cannot delete the root site directory"
                })
                .to_string(),
            )
            .create();
        let client = Client::builder()
            .base_url(server.url())
            .auth(Auth::from("username:password"))
            .build()
            .unwrap();
        let err = client.delete(&["/"]).unwrap_err();
        mock.assert();
        assert!(matches!(
            err,
            Error::Api {
                kind: ErrorKind::CannotDeleteSiteDirectory,
                ..
            }
        ));
    }

    #[test]
    fn list_5xx_non_json_returns_status_kind() {
        let mut server = Server::new();
        let mock = server
            .mock("GET", "/list")
            .with_status(503)
            .with_body("<html>Service Unavailable</html>")
            .create();
        let client = Client::builder()
            .base_url(server.url())
            .auth(Auth::from("username:password"))
            .build()
            .unwrap();
        let err = client.list().unwrap_err();
        mock.assert();
        let Error::Api { kind, message } = err else {
            panic!("expected Error::Api, got {err:?}");
        };
        assert_eq!(kind, ErrorKind::Status);
        assert!(message.starts_with("503 "));
    }

    #[test]
    fn key_unknown_error_type_maps_to_unknown() {
        let mut server = Server::new();
        let mock = server
            .mock("GET", "/key")
            .with_status(200)
            .with_header("Content-Type", "application/json")
            .with_body(
                json!({
                    "result": "error",
                    "error_type": "completely_made_up",
                    "message": "we have never seen this before"
                })
                .to_string(),
            )
            .create();
        let client = Client::builder()
            .base_url(server.url())
            .auth(Auth::from("username:password"))
            .build()
            .unwrap();
        let err = client.key().unwrap_err();
        mock.assert();
        assert!(matches!(
            err,
            Error::Api {
                kind: ErrorKind::Unknown,
                ..
            }
        ));
    }

    #[test]
    #[allow(deprecated)]
    fn has_allowed_extension_paid_account_always_true() {
        assert!(Client::has_allowed_extension(false, "anything.exe"));
        assert!(Client::has_allowed_extension(false, "no_extension"));
        assert!(Client::has_allowed_extension(false, "foo.weird"));
    }

    #[test]
    #[allow(deprecated)]
    fn has_allowed_extension_free_account_basic() {
        assert!(Client::has_allowed_extension(true, "index.html"));
        assert!(Client::has_allowed_extension(true, "style.css"));
        assert!(!Client::has_allowed_extension(true, "evil.exe"));
        assert!(!Client::has_allowed_extension(true, "noext"));
        assert!(!Client::has_allowed_extension(true, "LICENSE"));
    }

    #[test]
    #[allow(deprecated)]
    fn has_allowed_extension_case_insensitive() {
        assert!(Client::has_allowed_extension(true, "PHOTO.JPG"));
        assert!(Client::has_allowed_extension(true, "Page.HTML"));
        assert!(Client::has_allowed_extension(true, "MiXeD.PnG"));
        // The server lists this one in mixed case.
        assert!(Client::has_allowed_extension(
            true,
            "xrpc/com.atproto.identity.resolveHandle"
        ));
    }

    #[test]
    fn allowed_exts_are_lowercase() {
        // Extensions are lowercased before the lookup, so an entry with an
        // uppercase letter could never match.
        for ext in ALLOWED_EXTS_FOR_FREE_ACCOUNTS {
            assert_eq!(*ext, ext.to_ascii_lowercase());
        }
    }

    #[test]
    #[allow(deprecated)]
    fn has_allowed_extension_nested_paths() {
        assert!(Client::has_allowed_extension(true, "sub/dir/cat.png"));
        assert!(!Client::has_allowed_extension(true, "sub/dir/run.sh"));
        assert!(Client::has_allowed_extension(
            true,
            "deep/nested/sub/dir/page.html"
        ));
    }

    #[test]
    #[allow(deprecated)]
    fn has_allowed_extension_dotfile_no_extension() {
        // ".gitignore" has no actual extension by typed_path semantics.
        assert!(!Client::has_allowed_extension(true, ".gitignore"));
    }
}
