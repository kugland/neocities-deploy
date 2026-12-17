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
use crate::trees::{self, EntryKind};
use anyhow::Result;
use bytesize::ByteSize;
use indexmap::IndexMap;

/// List files on the site(s).
pub fn list(params: &Params, json: bool) -> Result<()> {
    let mut by_site = IndexMap::new();
    for (name, site) in params.sites()? {
        if !json {
            println!("Listing site {name}");
        }
        let client = site.build_client(params.api_url.as_deref())?;
        let mut list = match client.list() {
            Ok(list) => list,
            Err(e) if params.ignore_errors => {
                log::error!("{e}");
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        if json {
            list.sort_by(|a, b| a.path.cmp(&b.path));
            by_site.insert(name, list);
            continue;
        }
        for entry in trees::remote_tree(list)? {
            let (size, suffix) = match entry.kind {
                EntryKind::File { size, .. } => (ByteSize(size).to_string(), ""),
                EntryKind::Directory => (String::new(), "/"),
            };
            println!("{size:>10}  {}{suffix}", entry.path);
        }
    }
    if json {
        print_json(&by_site)?;
    }
    Ok(())
}
