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

use neocities_client::{Error, ErrorKind};

/// The API error kind of a failed call; panics on success or a non-API error.
fn api_kind<T: std::fmt::Debug>(r: neocities_client::Result<T>) -> ErrorKind {
    match r {
        Err(Error::Api { kind, .. }) => kind,
        other => panic!("expected an API error, got {other:?}"),
    }
}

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

    #[test]
    fn entries_report_directories_sizes_and_sha1() {
        use sha1::{Digest, Sha1};

        let site = seed_site(SeedOptions::default());
        let client = site.client();
        let content = b"hello live\n";
        client.upload(&[("d/x.txt", content)]).unwrap();

        let entries = client.list().unwrap();
        let find = |p: &str| {
            entries
                .iter()
                .find(|e| e.path.trim_start_matches('/') == p)
                .unwrap_or_else(|| panic!("{p} not listed: {entries:?}"))
        };
        let dir = find("d");
        assert!(dir.is_directory);
        assert_eq!(dir.size, None);
        let file = find("d/x.txt");
        let sha1: String = Sha1::digest(content)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(file.size, Some(11));
        assert_eq!(file.sha1_hash.as_deref(), Some(sha1.as_str()));
    }
}

mod upload {
    use super::api_kind;
    use crate::fixture::*;
    use neocities_client::ErrorKind;

    #[test]
    fn mixed_batch_is_rejected_whole() {
        let site = seed_site(SeedOptions::default());
        let client = site.client();
        let r = client.upload(&[("ok.html", b"<p>ok</p>"), NOT_HOSTABLE_ON_FREE]);
        assert_eq!(api_kind(r), ErrorKind::InvalidFileType);
        assert_eq!(remote_paths(&client), default_files());
    }
}

mod delete {
    use super::api_kind;
    use crate::fixture::*;
    use neocities_client::ErrorKind;

    #[test]
    fn missing_file_is_missing_files() {
        let site = seed_site(SeedOptions::default());
        let r = site.client().delete(&["no-such-file.html"]);
        assert_eq!(api_kind(r), ErrorKind::MissingFiles);
    }

    #[test]
    fn index_html_cannot_be_deleted() {
        let site = seed_site(SeedOptions::default());
        let client = site.client();
        assert_eq!(
            api_kind(client.delete(&["index.html"])),
            ErrorKind::CannotDeleteIndex
        );
        assert!(remote_paths(&client).contains("index.html"));
    }

    #[test]
    fn directory_is_deleted_recursively() {
        let site = seed_site(SeedOptions::default());
        let client = site.client();
        client
            .upload(&[("dir/a.html", b"<p>a</p>"), ("dir/b/c.html", b"<p>c</p>")])
            .unwrap();
        client.delete(&["dir"]).unwrap();
        let left = remote_paths(&client);
        assert!(
            !left.iter().any(|p| p == "dir" || p.starts_with("dir/")),
            "{left:?}"
        );
    }
}

mod auth {
    use super::api_kind;
    use crate::fixture::*;
    use neocities_client::{Auth, ErrorKind};

    #[test]
    fn bad_api_key_is_invalid_auth() {
        let r = client_with(Auth::ApiKey("0".repeat(32))).info();
        assert_eq!(api_kind(r), ErrorKind::InvalidAuth);
    }
}

mod key {
    use super::api_kind;
    use crate::fixture::*;
    use neocities_client::ErrorKind;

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
}
