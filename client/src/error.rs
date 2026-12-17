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

//! This module contains the types used for error handling in this crate.

use parse_display::Display;
use serde::Deserialize;
use thiserror::Error as ThisError;

#[derive(ThisError, Debug)]
#[non_exhaustive]
pub enum Error {
    /// Transport errors returned by [`ureq`].
    #[error("Transport error: {0}")]
    Transport(#[from] Box<ureq::Error>),

    /// Errors when deserializing JSON.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    /// An error the API returned as part of a JSON response body.
    #[error("API error: {message}{}", kind_suffix(kind))]
    Api {
        /// The kind of error, from the response's `error_type`.
        kind: ErrorKind,
        /// The error message returned by the API.
        message: String,
    },

    /// The server answered with a 4xx or 5xx status and a body that isn't a
    /// JSON error, for instance an HTML error page from a proxy.
    #[error("HTTP error: {}", status_line(*code))]
    Status {
        /// The HTTP status code.
        code: u16,
    },

    /// A path given to [`Client::upload`](crate::Client::upload) can't be
    /// uploaded: it is empty, or contains control characters or
    /// backslashes. No request was sent.
    #[error("Invalid upload path: {0:?}")]
    InvalidPath(String),
}

impl From<ureq::Error> for Error {
    fn from(error: ureq::Error) -> Self {
        Self::Transport(Box::new(error))
    }
}

/// ` (kind)` to follow an API error's message, or nothing if the server sent
/// no `error_type`.
fn kind_suffix(kind: &ErrorKind) -> String {
    match kind {
        ErrorKind::Other(wire) if wire.is_empty() => String::new(),
        kind => format!(" ({kind})"),
    }
}

/// `code` followed by its reason phrase, if it has one.
fn status_line(code: u16) -> String {
    match ureq::http::StatusCode::from_u16(code)
        .ok()
        .and_then(|status| status.canonical_reason())
    {
        Some(reason) => format!("{code} {reason}"),
        None => code.to_string(),
    }
}

/// Kinds of error returned by the API, from the `error_type` of its JSON
/// error responses.
///
/// These errors are not clearly documented by the API, this list is a
/// reverse-engineered list of errors returned by the API.
///
/// The named kinds are the error types that the endpoints this client calls
/// (`upload`, `delete`, `info`, `list` and `key`) can return. Other error
/// types come through as [`ErrorKind::Other`].
///
/// The server checks every file of an upload before storing any, so an upload
/// error means none of the files in that request were stored.
#[derive(Deserialize, Display, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[display(style = "snake_case")]
#[non_exhaustive]
pub enum ErrorKind {
    /// The site you asked for doesn't exist.
    SiteNotFound,
    /// Authentication failed
    InvalidAuth,
    /// You tried to delete `/index.html`.
    CannotDeleteIndex,
    /// You tried to delete `/`.
    CannotDeleteSiteDirectory,
    /// You tried to delete a file that doesn't exist, or to upload no files.
    MissingFiles,
    /// You tried to delete no files.
    MissingFilenames,
    /// You tried to delete a file whose path is not valid.
    BadFilename,
    /// A free site tried to upload a file type it can't host.
    ///
    /// The server decides by the file's extension and detected content type
    /// (text and JSON are accepted whatever the extension). It also sends
    /// this error, with the same message, for files its virus scanner flags.
    /// Supporter sites never get this error.
    InvalidFileType,
    /// You tried to upload a file whose path is not valid (for instance, one
    /// containing control characters or backslashes).
    InvalidFilename,
    /// An upload is larger than [`MAX_UPLOAD_SIZE`](crate::MAX_UPLOAD_SIZE),
    /// or doesn't fit in the site's remaining space.
    ///
    /// The server checks this before it checks the files' types, so an
    /// oversize file of a type free sites can't host gets this error, not
    /// [`ErrorKind::InvalidFileType`].
    TooLarge,
    /// A single file of an upload is too large.
    ///
    /// The server has this error, but can't currently send it: it checks the
    /// total size of the upload first, with the same limits, and answers
    /// [`ErrorKind::TooLarge`] instead.
    FileTooLarge,
    /// The upload would exceed the site's maximum number of files.
    TooManyFiles,
    /// You tried to upload a file to a path where a directory exists.
    DirectoryExists,
    /// You tried to upload a file whose path is too long.
    FilePathTooLong,
    /// You tried to upload a file whose name is too long.
    FileNameTooLong,
    /// The server failed to store every file of an upload.
    StoreFailed,
    /// Every file of an upload failed to upload (sent with status 500).
    UploadFailed,
    /// The logged-in site isn't allowed to change the site you asked for.
    SiteNotAllowed,
    /// Too many authentication attempts; try again later.
    RateLimited,
    /// The API call doesn't exist (for instance, because the base URL is
    /// wrong).
    NotFound,
    /// An `error_type` this client doesn't know, as the server sent it
    /// (empty if the server sent none).
    #[serde(untagged)]
    #[display("{0}")]
    Other(String),
}

/// The result type used by this crate.
pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The `error_type` strings the server sends, and the kind each parses
    /// to. A typo here would turn that server error into
    /// [`ErrorKind::Other`].
    const SERVER_ERROR_TYPES: &[(&str, ErrorKind)] = &[
        ("site_not_found", ErrorKind::SiteNotFound),
        ("invalid_auth", ErrorKind::InvalidAuth),
        ("cannot_delete_index", ErrorKind::CannotDeleteIndex),
        (
            "cannot_delete_site_directory",
            ErrorKind::CannotDeleteSiteDirectory,
        ),
        ("missing_files", ErrorKind::MissingFiles),
        ("missing_filenames", ErrorKind::MissingFilenames),
        ("bad_filename", ErrorKind::BadFilename),
        ("invalid_file_type", ErrorKind::InvalidFileType),
        ("invalid_filename", ErrorKind::InvalidFilename),
        ("too_large", ErrorKind::TooLarge),
        ("file_too_large", ErrorKind::FileTooLarge),
        ("too_many_files", ErrorKind::TooManyFiles),
        ("directory_exists", ErrorKind::DirectoryExists),
        ("file_path_too_long", ErrorKind::FilePathTooLong),
        ("file_name_too_long", ErrorKind::FileNameTooLong),
        ("store_failed", ErrorKind::StoreFailed),
        ("upload_failed", ErrorKind::UploadFailed),
        ("site_not_allowed", ErrorKind::SiteNotAllowed),
        ("rate_limited", ErrorKind::RateLimited),
        ("not_found", ErrorKind::NotFound),
    ];

    #[test]
    fn server_error_types_parse_to_their_kinds_and_display_back() {
        for (wire, kind) in SERVER_ERROR_TYPES {
            let parsed: ErrorKind = serde_json::from_value(json!(wire)).unwrap();
            assert_eq!(&parsed, kind, "{wire}");
            assert_eq!(kind.to_string(), *wire);
        }
    }

    #[test]
    fn unknown_error_type_is_kept_as_other() {
        let parsed: ErrorKind = serde_json::from_value(json!("made_up")).unwrap();
        assert_eq!(parsed, ErrorKind::Other("made_up".to_owned()));
        assert_eq!(parsed.to_string(), "made_up");
    }

    #[test]
    fn display_formats() {
        let api = Error::Api {
            kind: ErrorKind::InvalidAuth,
            message: "boom".to_owned(),
        };
        assert_eq!(api.to_string(), "API error: boom (invalid_auth)");
        let untyped = Error::Api {
            kind: ErrorKind::Other(String::new()),
            message: "boom".to_owned(),
        };
        assert_eq!(untyped.to_string(), "API error: boom");
        assert_eq!(
            Error::Status { code: 503 }.to_string(),
            "HTTP error: 503 Service Unavailable"
        );
        assert_eq!(Error::Status { code: 599 }.to_string(), "HTTP error: 599");
    }
}
