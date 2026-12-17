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

//! This module contains the types used to deserialize the JSON responses from
//! the Neocities API.

use crate::{Error, ErrorKind, Result};
use serde::de::{DeserializeOwned, Error as SerdeError};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use ureq::{Body, http::Response};

/// Type for the response of the `/api/info` endpoint.
#[derive(Deserialize, Serialize, Debug, Clone, PartialEq, Eq)]
pub struct Info {
    /// Name of the site
    pub sitename: String,
    /// Number of views
    pub views: u64,
    /// Number of hits
    pub hits: u64,
    /// Date and time of the creation of the site
    pub created_at: String,
    /// Date and time of the last update of the site (*`null` if never
    /// updated*)
    pub last_updated: Option<String>,
    /// Optional custom domain (*only for paid accounts*)
    pub domain: Option<String>,
    /// Whether the site belongs to a paid (supporter) account
    pub supporter: bool,
    /// List of tags
    pub tags: Vec<String>,
    /// Latest IPFS hash
    ///
    /// IPFS archiving has been removed from Neocities and the server no
    /// longer sends this field, so it is always `None`.
    #[deprecated(note = "the Neocities API no longer returns this field")]
    #[serde(skip_serializing)]
    pub latest_ipfs_hash: Option<String>,
}

/// Type for an item of the array for the response of the `/api/list`
/// endpoint.
///
/// *Note:* This represents a directory entry, which can be either a file or a
/// directory. For files, all fields should be present; for directories,
/// `size` and `sha1_hash` will be absent.
#[derive(Deserialize, Serialize, Debug, Clone, PartialEq, Eq)]
pub struct ListEntry {
    /// Path of the file
    pub path: String,
    /// True if the file is a directory, false otherwise
    pub is_directory: bool,
    /// Date and time of the creation of the file
    pub created_at: String,
    /// Date and time of the last update of the file
    pub updated_at: String,
    /// Size of the file in bytes (*not present for directories*)
    pub size: Option<u64>,
    /// Hash of the file (*not present for directories*)
    pub sha1_hash: Option<String>,
}

/// Turn the outcome of an API request into the value of the response's
/// `field`, logging any error at debug level.
///
/// If `field` is absent, `T` is deserialized from `null`, so an `Option`
/// comes out as `None`; any other `T` gives a missing-field error.
pub(crate) fn parse_response<T>(
    field: &'static str,
    response: std::result::Result<Response<Body>, ureq::Error>,
) -> Result<T>
where
    T: DeserializeOwned,
{
    /// The structure every API response shares: `result` tells success from
    /// error, and an error carries its kind and message.
    #[derive(Deserialize)]
    #[serde(tag = "result", rename_all = "lowercase")]
    enum Envelope {
        Success(Map<String, Value>),
        Error {
            error_type: Option<ErrorKind>,
            message: Option<String>,
        },
    }

    let read = || -> Result<T> {
        let mut response = response?;
        let code = response.status().as_u16();
        let envelope = serde_json::from_reader(response.body_mut().as_reader());
        match envelope {
            Ok(Envelope::Success(mut fields)) => {
                let value = fields.remove(field);
                let missing = value.is_none();
                serde_json::from_value(value.unwrap_or(Value::Null)).map_err(|e| {
                    if missing {
                        Error::Json(SerdeError::missing_field(field))
                    } else {
                        Error::Json(e)
                    }
                })
            }
            Ok(Envelope::Error {
                error_type,
                message,
            }) => Err(Error::Api {
                kind: error_type.unwrap_or(ErrorKind::Other(String::new())),
                message: message.unwrap_or_else(|| "No error message provided".to_owned()),
            }),
            // The body isn't an API response; for an error status, the
            // status says more than the JSON error.
            Err(_) if (400..=599).contains(&code) => Err(Error::Status { code }),
            Err(e) => Err(Error::Json(e)),
        }
    };
    read().inspect_err(|e| log::debug!("{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_response(status: u16, body: &'static str) -> Response<Body> {
        let body = Body::builder().mime_type("application/json").data(body);
        ureq::http::Response::builder()
            .status(status)
            .body(body)
            .unwrap()
    }

    #[test]
    fn parse_success() {
        #[derive(Deserialize)]
        struct Foobar {
            foo: String,
            bar: String,
        }
        let res = make_response(
            200,
            r#"
                {
                    "result": "success",
                    "foobar": {
                        "foo": "qux",
                        "bar": "baz"
                    },
                    "we": ["don't", "care", "about", "other", "fields"]
                }
            "#,
        );
        let foo = parse_response::<Foobar>("foobar", Ok(res)).unwrap();
        assert_eq!(foo.foo, "qux");
        assert_eq!(foo.bar, "baz");
    }

    #[test]
    fn parse_error() {
        // Here we should get an `Error::Api` with `kind` set to
        // `ErrorKind::InvalidAuth`, since even though we are getting a 401
        // status code, the response is still a valid JSON object.
        let res = make_response(
            401,
            r#"
                {
                    "result": "error",
                    "error_type": "invalid_auth",
                    "message": "Invalid API key"
                }
            "#,
        );
        let err = parse_response::<String>("foobar", Ok(res)).unwrap_err();
        assert!(matches!(
            err,
            Error::Api {
                kind: ErrorKind::InvalidAuth,
                ..
            }
        ));
    }

    #[test]
    fn parse_invalid_json() {
        // Here we should get an `Error::Json`, since the response is not a
        // valid JSON object, and the status code is not 4xx or 5xx.
        let res = make_response(200, "not json");
        let err = parse_response::<String>("foobar", Ok(res)).unwrap_err();
        assert!(matches!(err, Error::Json(_)));
    }

    #[test]
    fn parse_invalid_json_error() {
        // The status is an error and the body isn't JSON, so the status is
        // all there is to report.
        let res = make_response(401, "not json");
        let err = parse_response::<String>("foobar", Ok(res)).unwrap_err();
        assert!(matches!(err, Error::Status { code: 401 }), "{err:?}");
    }

    #[test]
    fn parse_missing_result_field() {
        // No "result" field at all → JSON deserialization of OuterResponse
        // fails.
        let res = make_response(200, r#"{ "foobar": "baz" }"#);
        let err = parse_response::<String>("foobar", Ok(res)).unwrap_err();
        assert!(matches!(err, Error::Json(_)));
    }

    #[test]
    fn parse_missing_inner_field() {
        // result=success but the requested field is absent.
        let res = make_response(200, r#"{ "result": "success", "other_field": "hello" }"#);
        let err = parse_response::<String>("foobar", Ok(res)).unwrap_err();
        let Error::Json(err) = err else {
            panic!("Expected Error::Json, got {err:?}");
        };
        assert_eq!(err.to_string(), "missing field `foobar`");
    }

    #[test]
    fn parse_missing_optional_field_is_none() {
        // Upload and delete read `message` only to log it, so its absence
        // must not turn a success into an error.
        let res = make_response(200, r#"{ "result": "success" }"#);
        let message = parse_response::<Option<String>>("message", Ok(res)).unwrap();
        assert_eq!(message, None);
    }

    #[test]
    fn parse_error_with_missing_error_type_and_message() {
        // result=error but neither error_type nor message present →
        // an empty `Other` kind and a default message.
        let res = make_response(200, r#"{ "result": "error" }"#);
        let err = parse_response::<String>("foobar", Ok(res)).unwrap_err();
        let Error::Api { message, kind } = err else {
            panic!("Expected Error::Api, got {err:?}");
        };
        assert_eq!(kind, ErrorKind::Other(String::new()));
        assert_eq!(message, "No error message provided");
    }

    #[test]
    fn parse_error_with_unknown_error_type() {
        // An unknown error_type is kept as it was sent.
        let res = make_response(
            200,
            r#"{ "result": "error", "error_type": "made_up", "message": "hi" }"#,
        );
        let err = parse_response::<String>("foobar", Ok(res)).unwrap_err();
        let Error::Api { message, kind } = err else {
            panic!("Expected Error::Api, got {err:?}");
        };
        assert_eq!(kind, ErrorKind::Other("made_up".to_owned()));
        assert_eq!(message, "hi");
    }

    #[test]
    fn parse_transport_error() {
        let err = parse_response::<String>("foobar", Err(ureq::Error::ConnectionFailed));
        let Err(Error::Transport(err)) = err else {
            panic!("Expected Error::Transport, got {err:?}");
        };
        assert!(matches!(*err, ureq::Error::ConnectionFailed), "{err:?}");
    }
}
