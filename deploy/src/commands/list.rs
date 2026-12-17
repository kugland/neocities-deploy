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
use neocities_client::response::ListEntry;

/// List files on the site(s).
pub fn list(params: &Params, json: bool) -> Result<()> {
    let config = params.config()?;
    if json {
        let by_site = params.each_site(&config, "list", |_, _, client| {
            let mut list = client.list()?;
            list.sort_by(|a, b| a.path.cmp(&b.path));
            Ok(list)
        })?;
        return print_json(&by_site);
    }
    params.each_site(&config, "list", |name, _, client| {
        println!("Listing site {name}");
        print_list(client.list()?)
    })?;
    Ok(())
}

/// Print a site's files and directories, one per line, sorted by path.
fn print_list(list: Vec<ListEntry>) -> Result<()> {
    for entry in trees::remote_tree(list)? {
        let (size, suffix) = match entry.kind {
            EntryKind::File { size, .. } => (ByteSize(size).to_string(), ""),
            EntryKind::Directory => (String::new(), "/"),
        };
        println!("{size:>10}  {}{suffix}", entry.path);
    }
    Ok(())
}
