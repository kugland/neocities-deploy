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

//! Client tests: `neocities-client` against the live API, one module per
//! endpoint, plus `builder` (client configuration and transport errors) and
//! `extensions` (the free-site extension list). See
//! backend-harness/README.md.
//!
//! Every public function is covered where the server can confirm it. Error
//! kinds left out on purpose:
//!
//! - `TooLarge` (and `MAX_UPLOAD_SIZE`): both triggers need 100 MB or more.
//! - `TooManyFiles`: needs 15,000 files on a free site.
//! - `FileTooLarge`: the server checks the total size first, so it can't
//!   currently send it.
//! - `StoreFailed`, `UploadFailed`: server-side storage faults.
//! - `SiteNotFound`, `SiteNotAllowed`: only for `sitename`, which the client
//!   never sends.
//! - `RateLimited`: upstream also counts failures per IP, and every test
//!   shares one IP, so tripping it would fail unrelated tests in parallel.

mod auth;
mod builder;
mod delete;
mod extensions;
mod info;
mod key;
mod list;
mod upload;

use neocities_client::{Error, ErrorKind};

/// The API error kind of a failed call; panics on success or a non-API error.
fn api_kind<T: std::fmt::Debug>(r: neocities_client::Result<T>) -> ErrorKind {
    match r {
        Err(Error::Api { kind, .. }) => kind,
        other => panic!("expected an API error, got {other:?}"),
    }
}
