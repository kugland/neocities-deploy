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

//! Per-endpoint contract checks: the client against the real API.

mod info {
    use crate::fixture::*;

    #[test]
    fn sitename_is_seed_username() {
        let site = seed_site(SeedOptions::default());
        assert_eq!(site.client().info().unwrap().sitename, site.username);
    }
}

mod list {
    use crate::fixture::*;

    #[test]
    fn fresh_site_lists_default_files() {
        let site = seed_site(SeedOptions::default());
        assert_eq!(remote_paths(&site.client()), default_files());
    }
}
