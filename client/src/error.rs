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

use parse_display::{Display, FromStr};
use thiserror::Error as ThisError;

#[derive(ThisError, Debug)]
pub enum Error {
    /// Transport errors returned by [`ureq`].
    #[error("Transport error: {0}")]
    Transport(#[from] ureq::Error),

    /// Errors when deserializing JSON.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    /// API error are the errors returned as part of a JSON response body from
    /// the API.
    #[error("API error: {message} ({kind})")]
    Api {
        /// The error message returned by the API.
        message: String,
        /// The kind of error returned by the API.
        kind: ErrorKind,
    },
}

/// Kinds of error returned by the API.
///
/// These errors are not clearly documented by the API, this list is a
/// reverse-engineered list of errors returned by the API.
///
/// [`ErrorKind::Status`] is not returned as part of a JSON response body, but
/// is instead generated when the server returns a 4xx or 5xx status code and
/// we can't parse the response as JSON.
///
/// The API kinds are the error types that the endpoints this client calls
/// (`upload`, `delete`, `info`, `list` and `key`) can return. Other error
/// types parse as [`ErrorKind::Unknown`].
///
/// The server checks every file of an upload before storing any, so an upload
/// error means none of the files in that request were stored.
#[derive(Display, FromStr, Debug, PartialEq)]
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
    /// Server returned a 4xx/5xx status code and we couldn't parse the
    /// response as JSON.
    #[from_str(ignore)]
    Status,
    /// An unknown error occurred.
    #[from_str(ignore)]
    Unknown,
}

/// The result type used by this crate.
pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_uses_snake_case() {
        assert_eq!(ErrorKind::SiteNotFound.to_string(), "site_not_found");
        assert_eq!(ErrorKind::InvalidAuth.to_string(), "invalid_auth");
        assert_eq!(
            ErrorKind::CannotDeleteIndex.to_string(),
            "cannot_delete_index"
        );
        assert_eq!(
            ErrorKind::CannotDeleteSiteDirectory.to_string(),
            "cannot_delete_site_directory"
        );
        assert_eq!(ErrorKind::MissingFiles.to_string(), "missing_files");
        assert_eq!(ErrorKind::MissingFilenames.to_string(), "missing_filenames");
        assert_eq!(ErrorKind::BadFilename.to_string(), "bad_filename");
        assert_eq!(ErrorKind::InvalidFileType.to_string(), "invalid_file_type");
        assert_eq!(ErrorKind::InvalidFilename.to_string(), "invalid_filename");
        assert_eq!(ErrorKind::TooLarge.to_string(), "too_large");
        assert_eq!(ErrorKind::FileTooLarge.to_string(), "file_too_large");
        assert_eq!(ErrorKind::TooManyFiles.to_string(), "too_many_files");
        assert_eq!(ErrorKind::DirectoryExists.to_string(), "directory_exists");
        assert_eq!(ErrorKind::FilePathTooLong.to_string(), "file_path_too_long");
        assert_eq!(ErrorKind::FileNameTooLong.to_string(), "file_name_too_long");
        assert_eq!(ErrorKind::StoreFailed.to_string(), "store_failed");
        assert_eq!(ErrorKind::UploadFailed.to_string(), "upload_failed");
        assert_eq!(ErrorKind::SiteNotAllowed.to_string(), "site_not_allowed");
        assert_eq!(ErrorKind::RateLimited.to_string(), "rate_limited");
        assert_eq!(ErrorKind::NotFound.to_string(), "not_found");
        assert_eq!(ErrorKind::Status.to_string(), "status");
        assert_eq!(ErrorKind::Unknown.to_string(), "unknown");
    }

    #[test]
    fn from_str_round_trip_for_api_kinds() {
        let kinds = [
            ErrorKind::SiteNotFound,
            ErrorKind::InvalidAuth,
            ErrorKind::CannotDeleteIndex,
            ErrorKind::CannotDeleteSiteDirectory,
            ErrorKind::MissingFiles,
            ErrorKind::MissingFilenames,
            ErrorKind::BadFilename,
            ErrorKind::InvalidFileType,
            ErrorKind::InvalidFilename,
            ErrorKind::TooLarge,
            ErrorKind::FileTooLarge,
            ErrorKind::TooManyFiles,
            ErrorKind::DirectoryExists,
            ErrorKind::FilePathTooLong,
            ErrorKind::FileNameTooLong,
            ErrorKind::StoreFailed,
            ErrorKind::UploadFailed,
            ErrorKind::SiteNotAllowed,
            ErrorKind::RateLimited,
            ErrorKind::NotFound,
        ];
        for k in kinds {
            let s = k.to_string();
            let parsed: ErrorKind = s.parse().unwrap();
            assert_eq!(parsed, k);
        }
    }

    #[test]
    fn from_str_ignores_status_and_unknown() {
        // These are marked #[from_str(ignore)] so they must not parse.
        assert!("status".parse::<ErrorKind>().is_err());
        assert!("unknown".parse::<ErrorKind>().is_err());
    }

    #[test]
    fn from_str_unknown_string_errors() {
        assert!("bogus_value_xyz".parse::<ErrorKind>().is_err());
        assert!("".parse::<ErrorKind>().is_err());
    }

    #[test]
    fn api_error_display_format() {
        let e = Error::Api {
            message: "boom".to_owned(),
            kind: ErrorKind::InvalidAuth,
        };
        assert_eq!(e.to_string(), "API error: boom (invalid_auth)");
    }
}
