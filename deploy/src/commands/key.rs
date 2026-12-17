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

use crate::params::Params;
use anyhow::Result;
use neocities_client::Auth;

/// Replace credentials with API keys in the config file.
pub fn key(params: &Params) -> Result<()> {
    let mut config = params.config()?;
    let keys = params.each_site_where(
        &config,
        "get API keys for",
        |site| matches!(site.auth, Auth::Credentials(..)),
        |name, _, client| {
            println!("Getting API key for site {name}");
            Ok(client.key()?)
        },
    )?;
    if keys.is_empty() {
        return Ok(());
    }
    for (name, key) in keys {
        config.sites[&name].auth = Auth::ApiKey(key);
    }
    config.save(params.config_file())
}
