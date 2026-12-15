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

use harness::*;
use neocities_client::{Auth, ErrorKind};

use crate::api_kind;

#[test]
fn stale_site_password_is_invalid_auth() {
    let site = seed_site(SeedOptions {
        stale: true,
        ..Default::default()
    });
    assert_eq!(
        api_kind(site.password_client().key()),
        ErrorKind::InvalidAuth
    );
}

#[test]
fn password_auth_returns_a_working_key() {
    let site = seed_site(SeedOptions::default());
    let auth = Auth::from(format!("{}:{}", site.username, site.password));
    let key = client_with(auth).key().unwrap();
    let info = client_with(Auth::from(key)).info().unwrap();
    assert_eq!(info.sitename, site.username);
}

#[test]
fn api_key_auth_returns_the_same_key() {
    let site = seed_site(SeedOptions::default());
    let key = client_with(Auth::from(site.api_key.as_str()))
        .key()
        .unwrap();
    assert_eq!(key, site.api_key);
}
