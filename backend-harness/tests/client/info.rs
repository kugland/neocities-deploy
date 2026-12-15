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

#[test]
fn sitename_is_seed_username() {
    let site = seed_site(SeedOptions::default());
    assert_eq!(site.client().info().unwrap().sitename, site.username);
}

#[test]
#[allow(deprecated)]
fn free_site_reports_every_field() {
    let site = seed_site(SeedOptions::default());
    let info = site.client().info().unwrap();
    assert!(!info.supporter);
    assert_eq!(info.domain, None);
    assert_eq!(info.tags, Vec::<String>::new());
    assert!(!info.created_at.is_empty());
    // The seed sets `site_updated_at`, so a fresh seed site has one.
    assert!(info.last_updated.is_some());
    assert_eq!(info.latest_ipfs_hash, None);
}

#[test]
fn supporter_site_reports_supporter() {
    let site = seed_site(SeedOptions {
        supporter: true,
        ..Default::default()
    });
    assert!(site.client().info().unwrap().supporter);
}
