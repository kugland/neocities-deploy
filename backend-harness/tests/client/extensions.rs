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

//! `free_account_extensions` mirrors upstream's `Site::VALID_EXTENSIONS`. An
//! upload can't check the list: the server also accepts any text or JSON
//! file whatever its extension, so this compares against the model instead.

use harness::*;
use neocities_client::free_account_extensions;
use std::collections::BTreeSet;

/// Upstream compares lowercased extensions against its list, so its one
/// mixed-case entry (`resolveHandle`) is lowercased here too. `pub` is our
/// one addition; if upstream adds it, drop the note about it from the docs.
#[test]
fn free_account_extensions_match_upstream_plus_pub() {
    let upstream: BTreeSet<_> = upstream_valid_extensions()
        .iter()
        .map(|e| e.to_ascii_lowercase())
        .collect();
    assert!(upstream.len() > 50, "suspiciously short list: {upstream:?}");
    let ours: BTreeSet<_> = free_account_extensions().iter().copied().collect();
    let missing: Vec<_> = upstream
        .iter()
        .filter(|e| !ours.contains(e.as_str()))
        .collect();
    let extra: Vec<_> = ours.iter().filter(|e| !upstream.contains(**e)).collect();
    assert_eq!((missing, extra), (vec![], vec![&"pub"]), "(missing, extra)");
}
