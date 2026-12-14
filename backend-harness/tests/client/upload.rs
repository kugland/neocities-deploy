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

use neocities_client::ErrorKind;

use crate::api_kind;
use crate::stack::*;

#[test]
fn mixed_batch_is_rejected_whole() {
    let site = seed_site(SeedOptions::default());
    let client = site.client();
    let r = client.upload(&[("ok.html", b"<p>ok</p>"), NOT_HOSTABLE_ON_FREE]);
    assert_eq!(api_kind(r), ErrorKind::InvalidFileType);
    assert_eq!(remote_paths(&client), default_files());
}
