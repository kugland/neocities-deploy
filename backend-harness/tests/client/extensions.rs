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

//! `Client::has_allowed_extension` mirrors upstream's
//! `Site::VALID_EXTENSIONS`. An upload can't check the list: the server also
//! accepts any text or JSON file whatever its extension, so this compares
//! against the model instead.

#![allow(deprecated)]

use harness::*;
use neocities_client::Client;

/// Upstream compares lowercased extensions against its list, so its one
/// mixed-case entry (`resolveHandle`) is lowercased here too.
#[test]
fn every_upstream_extension_is_allowed_for_free_sites() {
    let upstream = upstream_valid_extensions();
    assert!(upstream.len() > 50, "suspiciously short list: {upstream:?}");
    let rejected: Vec<_> = upstream
        .iter()
        .map(|e| e.to_ascii_lowercase())
        .filter(|e| !Client::has_allowed_extension(true, &format!("f.{e}")))
        .collect();
    assert_eq!(rejected, Vec::<String>::new());
}

#[test]
fn extensions_upstream_lacks_are_refused_for_free_sites() {
    let upstream = upstream_valid_extensions();
    for ext in ["exe", "php", "zip", "mp4", "wasm"] {
        assert!(
            !upstream.iter().any(|e| e == ext),
            "upstream now allows {ext}"
        );
        assert!(!Client::has_allowed_extension(true, &format!("f.{ext}")));
    }
}
