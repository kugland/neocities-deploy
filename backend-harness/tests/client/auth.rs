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

use std::collections::BTreeSet;

use harness::*;
use neocities_client::{Auth, ErrorKind};

use crate::api_kind;

#[test]
fn bad_api_key_is_invalid_auth() {
    let r = client_with(Auth::ApiKey("0".repeat(32))).info();
    assert_eq!(api_kind(r), ErrorKind::InvalidAuth);
}

/// The stack clears these counters at boot so password tests don't trip the
/// limit on a warm stack; this catches upstream renaming the keys.
#[test]
fn rate_limit_reset_clears_failed_password_attempts() {
    // Other tests run in parallel, so check only the keys this attempt adds.
    // Its per-account key is always new: the seeded username is unique.
    let pattern = "*non_signin_password_auth:*";
    let before: BTreeSet<String> = redis_keys(pattern).into_iter().collect();
    let site = seed_site(SeedOptions::default());
    let wrong = client_with(Auth::Credentials(site.username.clone(), "wrong".to_owned()));
    assert!(wrong.key().is_err());
    let added: BTreeSet<String> = redis_keys(pattern)
        .into_iter()
        .filter(|k| !before.contains(k))
        .collect();
    assert!(!added.is_empty(), "the failed attempt wasn't recorded");

    reset_rate_limits().unwrap();
    let left: Vec<String> = redis_keys(pattern)
        .into_iter()
        .filter(|k| added.contains(k))
        .collect();
    assert_eq!(left, Vec::<String>::new());
}
