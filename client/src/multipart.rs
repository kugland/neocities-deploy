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

//! Encoding of upload requests as `multipart/form-data`.

/// Whether the given path can be sent as a multipart field name and is
/// accepted by Neocities.
///
/// Neocities takes the remote path from the `name` parameter of each part,
/// and rejects control characters (which also cannot be carried in a
/// multipart header) and backslashes. Rejecting them here gives a clear error
/// instead of a confusing `missing_files` response.
pub(crate) fn is_valid_upload_path(path: &str) -> bool {
    !path.is_empty() && !path.chars().any(|c| c < ' ' || c == '\\')
}

/// Encode the given files as a `multipart/form-data` body, with one part per
/// file.
///
/// The paths must satisfy [`is_valid_upload_path`].
///
/// Returns the value for the `Content-Type` header (which carries the
/// randomly generated boundary) and the encoded body.
pub(crate) fn encode_multipart_form(files: &[(&str, &[u8])]) -> (String, Vec<u8>) {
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
    fn multipart_boundary_differs_between_calls() {
        let boundaries: std::collections::HashSet<_> =
            (0..100).map(|_| encode_multipart_form(&[]).0).collect();
        assert_eq!(boundaries.len(), 100);
    }
}
