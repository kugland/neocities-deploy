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

use std::net::TcpListener;
use std::time::Duration;

use harness::*;
use neocities_client::{Auth, Client, Error, ErrorKind, ureq};

use crate::api_kind;

/// A harness client with a key the server doesn't know.
fn bad_key_client() -> Client {
    client_with(Auth::ApiKey("0".repeat(32)))
}

/// The server echoes neither setting back, so this only shows that a client
/// built with both still talks to the API.
#[test]
fn custom_user_agent_and_agent_still_work() {
    let site = seed_site(SeedOptions::default());
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .into();
    let client = client_with(Auth::ApiKey(site.api_key.clone()))
        .with_user_agent("live-tests/1.0")
        .with_agent(agent);
    assert_eq!(client.info().unwrap().sitename, site.username);
}

/// A caller's agent keeps ureq's default of turning 4xx/5xx statuses into
/// errors; the server's JSON error must still come through.
#[test]
fn custom_agent_still_reports_api_errors() {
    let agent = ureq::Agent::config_builder()
        .http_status_as_error(true)
        .build()
        .into();
    let r = bad_key_client().with_agent(agent).info();
    assert_eq!(api_kind(r), ErrorKind::InvalidAuth);
}

#[test]
fn unknown_api_call_is_not_found() {
    let r = bad_key_client()
        .with_base_url(format!("{}/v9", api_url()))
        .info();
    assert_eq!(api_kind(r), ErrorKind::NotFound);
}

/// Outside `/api` the server answers 404 with an HTML page.
#[test]
fn non_json_error_is_status() {
    let site_root = api_url().trim_end_matches("/api").to_owned();
    let r = bad_key_client().with_base_url(site_root).info();
    assert!(matches!(r, Err(Error::Status { code: 404 })), "{r:?}");
}

#[test]
fn closed_port_is_transport_error() {
    let port = TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .unwrap()
        .port();
    let r = bad_key_client()
        .with_base_url(format!("http://127.0.0.1:{port}/api"))
        .info();
    assert!(matches!(r, Err(Error::Transport(_))), "{r:?}");
}
