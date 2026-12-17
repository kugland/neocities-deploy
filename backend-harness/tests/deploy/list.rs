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

use crate::cli::SiteConfig;

/// The server's data is the client tests' concern; the CLI must print what
/// the client reports, sorted by path, under the site's name.
#[test]
fn list_json_matches_client() {
    let site = seed_site(SeedOptions::default());
    let client = site.client();
    // A directory, whose `size` and `sha1_hash` are null.
    client
        .upload(&[("sub/page.html", b"<p>a page</p>")])
        .unwrap();
    // The server lists by the database's `en_US` collation, `a.html` before
    // `B.html`; the CLI sorts by bytes, `B.html` first.
    client
        .upload(&[("a.html", b"<p>a</p>"), ("B.html", b"<p>B</p>")])
        .unwrap();

    let json = SiteConfig::api_key(&site).run_json(&["list", "--json"]);
    let entries: Vec<_> = remote_entries(&client).into_values().collect();
    assert_eq!(
        json[&site.username],
        serde_json::to_value(entries).unwrap(),
        "{json}"
    );
}
