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

//! File extensions free accounts can host.

/// File extensions free accounts can host, lowercase and without the dot.
///
/// Mirrors `Site::VALID_EXTENSIONS` in `models/site.rb` of
/// <https://github.com/neocities/neocities>, plus `pub`. The server also
/// accepts any file it detects as text or JSON, whatever its extension, so a
/// file whose extension is missing here may still be accepted: to find out
/// for sure, upload it and check for [`ErrorKind::InvalidFileType`].
///
/// The server matches extensions case-insensitively, and so should callers:
///
/// ```
/// # use neocities_client::free_account_extensions;
/// # use std::path::Path;
/// let hostable = |path: &str| {
///     Path::new(path)
///         .extension()
///         .and_then(|ext| ext.to_str())
///         .is_some_and(|ext| free_account_extensions().contains(&&*ext.to_ascii_lowercase()))
/// };
/// assert!(hostable("images/CAT.PNG"));
/// assert!(!hostable("setup.exe"));
/// assert!(!hostable(".gitignore"));
/// ```
///
/// For more information, see <https://neocities.org/site_files/allowed_types>.
///
/// [`ErrorKind::InvalidFileType`]: crate::ErrorKind::InvalidFileType
#[must_use]
pub fn free_account_extensions() -> &'static [&'static str] {
    FREE_ACCOUNT_EXTENSIONS
}

/// See [`free_account_extensions`]. `pub` files are almost always text, so
/// the server accepts them anyway.
const FREE_ACCOUNT_EXTENSIONS: &[&str] = &[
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_are_lowercase_sorted_and_unique() {
        for ext in FREE_ACCOUNT_EXTENSIONS {
            assert_eq!(*ext, ext.to_ascii_lowercase());
        }
        assert!(
            FREE_ACCOUNT_EXTENSIONS.is_sorted_by(|a, b| a < b),
            "not strictly sorted"
        );
    }
}
