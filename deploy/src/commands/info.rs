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

use super::print_json;
use crate::params::Params;
use anyhow::Result;
use indexmap::IndexMap;
use neocities_client::response::Info;

/// Show information about the site(s).
pub fn info(params: &Params, json: bool) -> Result<()> {
    let mut by_site = IndexMap::new();
    for (name, site) in params.sites()? {
        let client = site.build_client(params.api_url.as_deref())?;
        let info = match client.info() {
            Ok(info) => info,
            Err(e) if params.ignore_errors => {
                log::error!("{e}");
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        if json {
            by_site.insert(name, info);
        } else {
            print_info(&name, &info);
        }
    }
    if json {
        print_json(&by_site)?;
    }
    Ok(())
}

fn print_info(name: &str, info: &Info) {
    let yes_no = |b: bool| if b { "yes" } else { "no" };
    let or_none = |s: Option<&str>| s.unwrap_or("none").to_owned();
    let tags = if info.tags.is_empty() {
        "none".to_owned()
    } else {
        info.tags.join(", ")
    };
    println!("Info for site {name}");
    for (label, value) in [
        ("Site name", info.sitename.clone()),
        ("Views", info.views.to_string()),
        ("Hits", info.hits.to_string()),
        ("Created", info.created_at.clone()),
        ("Last updated", or_none(info.last_updated.as_deref())),
        ("Domain", or_none(info.domain.as_deref())),
        ("Supporter", yes_no(info.supporter).to_owned()),
        ("Tags", tags),
    ] {
        println!("  {:<14}{value}", format!("{label}:"));
    }
}
