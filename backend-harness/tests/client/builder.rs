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

fn client_at(base_url: String) -> Client {
    Client::builder()
        .base_url(base_url)
        .auth(Auth::ApiKey("0".repeat(32)))
        .build()
        .unwrap()
}

/// The server echoes neither setting back, so this only shows that a client
/// built with both still talks to the API.
#[test]
fn custom_user_agent_and_agent_still_work() {
    let site = seed_site(SeedOptions::default());
    let agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .into();
    let client = Client::builder()
        .base_url(api_url())
        .user_agent("live-tests/1.0".to_owned())
        .ureq_agent(agent)
        .auth(Auth::ApiKey(site.api_key.clone()))
        .build()
        .unwrap();
    assert_eq!(client.info().unwrap().sitename, site.username);
}

#[test]
fn unknown_api_call_is_not_found() {
    let r = client_at(format!("{}/v9", api_url())).info();
    assert_eq!(api_kind(r), ErrorKind::NotFound);
}

/// Outside `/api` the server answers 404 with an HTML page.
#[test]
fn non_json_error_is_status() {
    let site_root = api_url().trim_end_matches("/api").to_owned();
    assert_eq!(api_kind(client_at(site_root).info()), ErrorKind::Status);
}

#[test]
fn closed_port_is_transport_error() {
    let port = TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .unwrap()
        .port();
    let r = client_at(format!("http://127.0.0.1:{port}/api")).info();
    assert!(matches!(r, Err(Error::Transport(_))), "{r:?}");
}
