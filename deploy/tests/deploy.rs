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

use mockito::{Matcher, Server};
use sha1::{Digest, Sha1};
use std::fs;

mod common;

fn sha1_hex(s: &[u8]) -> String {
    Sha1::digest(s).iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn test_deploy_uploads_and_deletes() {
    // ----- local tree -----
    let local = tempfile::tempdir().unwrap();
    let keep = b"keep_content\n";
    let changed_local = b"new content for changed\n";
    let new_file = b"brand new file\n";
    fs::write(local.path().join("keep.txt"), keep).unwrap();
    fs::write(local.path().join("changed.txt"), changed_local).unwrap();
    fs::write(local.path().join("new.txt"), new_file).unwrap();

    let keep_sha = sha1_hex(keep);
    let changed_remote_sha = sha1_hex(b"old content for changed\n");

    // ----- mock server -----
    let mut server = Server::new();
    let _info = common::mock_info(&mut server, true);

    let list_body = format!(
        r#"{{
            "result": "success",
            "files": [
                {{ "path": "changed.txt", "is_directory": false, "size": 25,
                   "created_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                   "updated_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                   "sha1_hash": "{changed_remote_sha}" }},
                {{ "path": "gone.txt", "is_directory": false, "size": 5,
                   "created_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                   "updated_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                   "sha1_hash": "00000000000000000000000000000000deadbeef" }},
                {{ "path": "keep.txt", "is_directory": false, "size": 13,
                   "created_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                   "updated_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                   "sha1_hash": "{keep_sha}" }}
            ]
        }}"#
    );
    let list_mock = server
        .mock("GET", "/list")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(list_body)
        .create();

    let upload_changed = server
        .mock("POST", "/upload")
        .match_body(Matcher::Regex("new content for changed".to_owned()))
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(r#"{"result":"success","message":"uploaded"}"#)
        .expect(1)
        .create();

    let upload_new = server
        .mock("POST", "/upload")
        .match_body(Matcher::Regex("brand new file".to_owned()))
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(r#"{"result":"success","message":"uploaded"}"#)
        .expect(1)
        .create();

    let delete_gone = server
        .mock("POST", "/delete")
        .match_body(Matcher::UrlEncoded(
            "filenames[]".to_owned(),
            "gone.txt".to_owned(),
        ))
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(r#"{"result":"success","message":"deleted"}"#)
        .expect(1)
        .create();

    let config = common::config_file("apikeyvalue", local.path());

    let mut cmd = common::command();
    cmd.arg("--api-url")
        .arg(server.url())
        .arg("-v")
        .arg("deploy")
        .arg("--config")
        .arg(config.path());
    cmd.assert().success();

    list_mock.assert();
    upload_changed.assert();
    upload_new.assert();
    delete_gone.assert();
}

#[test]
fn test_deploy_no_changes_no_writes() {
    let local = tempfile::tempdir().unwrap();
    let body = b"hello\n";
    fs::write(local.path().join("only.txt"), body).unwrap();

    let mut server = Server::new();
    let _info = common::mock_info(&mut server, true);
    let list_mock = server
        .mock("GET", "/list")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(format!(
            r#"{{
                "result": "success",
                "files": [
                    {{ "path": "only.txt", "is_directory": false, "size": 6,
                       "created_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                       "updated_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                       "sha1_hash": "{}" }}
                ]
            }}"#,
            sha1_hex(body)
        ))
        .create();
    // No upload/delete mocks: any call would 501 from mockito, failing the
    // run.
    let config = common::config_file("apikeyvalue", local.path());

    let mut cmd = common::command();
    cmd.arg("--api-url")
        .arg(server.url())
        .arg("deploy")
        .arg("--config")
        .arg(config.path());
    cmd.assert().success();
    list_mock.assert();
}

#[test]
fn test_deploy_ignore_errors_continues_to_next_site_after_list_failure() {
    // Two sites: "broken.com" whose /list call fails, and "ok.com" whose
    // /list succeeds. With --ignore-errors, the failure on broken.com must
    // not abort the whole run — ok.com should still get deployed.
    let broken_dir = tempfile::tempdir().unwrap();
    fs::write(broken_dir.path().join("whatever.txt"), b"content\n").unwrap();

    let ok_dir = tempfile::tempdir().unwrap();
    let ok_content = b"brand new file\n";
    fs::write(ok_dir.path().join("new.txt"), ok_content).unwrap();

    let mut server = Server::new();
    let _info = common::mock_info(&mut server, true);

    let broken_list_mock = server
        .mock("GET", "/list")
        .match_header("Authorization", "Basic YnJva2VuOnBhc3N3b3Jk") // broken:password
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(r#"{"result":"error","error_type":"invalid_auth","message":"bad creds"}"#)
        .create();

    let ok_list_mock = server
        .mock("GET", "/list")
        .match_header("Authorization", "Basic b2s6cGFzc3dvcmQ=") // ok:password
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(r#"{"result":"success","files":[]}"#)
        .create();

    let ok_upload_mock = server
        .mock("POST", "/upload")
        .match_header("Authorization", "Basic b2s6cGFzc3dvcmQ=") // ok:password
        .match_body(Matcher::Regex("brand new file".to_owned()))
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(r#"{"result":"success","message":"uploaded"}"#)
        .expect(1)
        .create();

    let config = common::config_file_multi(&[
        ("broken.com", "broken:password", broken_dir.path()),
        ("ok.com", "ok:password", ok_dir.path()),
    ]);

    let mut cmd = common::command();
    cmd.arg("--api-url")
        .arg(server.url())
        .arg("--ignore-errors")
        .arg("deploy")
        .arg("--config")
        .arg(config.path());
    cmd.assert().success();

    broken_list_mock.assert();
    ok_list_mock.assert();
    ok_upload_mock.assert();
}

#[test]
fn test_deploy_ignore_errors_continues_after_action_failure() {
    // A single site whose upload action fails. With --ignore-errors, the
    // failed action must be logged and skipped instead of aborting the
    // deploy.
    let local = tempfile::tempdir().unwrap();
    fs::write(local.path().join("new.txt"), b"brand new file\n").unwrap();

    let mut server = Server::new();
    let _info = common::mock_info(&mut server, true);

    let list_mock = server
        .mock("GET", "/list")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(r#"{"result":"success","files":[]}"#)
        .create();

    let upload_mock = server
        .mock("POST", "/upload")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(r#"{"result":"error","error_type":"invalid_file_type","message":"bad file"}"#)
        .create();

    let config = common::config_file("apikeyvalue", local.path());

    let mut cmd = common::command();
    cmd.arg("--api-url")
        .arg(server.url())
        .arg("--ignore-errors")
        .arg("deploy")
        .arg("--config")
        .arg(config.path());
    cmd.assert().success();

    list_mock.assert();
    upload_mock.assert();
}

#[test]
fn test_deploy_without_ignore_errors_aborts_on_action_failure() {
    // Same setup as above, but without --ignore-errors: the failed upload
    // must abort the deploy with a non-zero exit code.
    let local = tempfile::tempdir().unwrap();
    fs::write(local.path().join("new.txt"), b"brand new file\n").unwrap();

    let mut server = Server::new();
    let _info = common::mock_info(&mut server, true);

    let list_mock = server
        .mock("GET", "/list")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(r#"{"result":"success","files":[]}"#)
        .create();

    let upload_mock = server
        .mock("POST", "/upload")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(r#"{"result":"error","error_type":"invalid_file_type","message":"bad file"}"#)
        .create();

    let config = common::config_file("apikeyvalue", local.path());

    let mut cmd = common::command();
    cmd.arg("--api-url")
        .arg(server.url())
        .arg("deploy")
        .arg("--config")
        .arg(config.path());
    cmd.assert().failure().stderr(predicates::str::contains(
        "API error: bad file (invalid_file_type)",
    ));

    list_mock.assert();
    upload_mock.assert();
}

#[test]
fn test_deploy_no_sites() {
    // Empty config (file exists but no sites): should print and succeed.
    let f = tempfile::NamedTempFile::new().unwrap();
    let mut cmd = common::command();
    cmd.arg("deploy").arg("--config").arg(f.path());
    cmd.assert()
        .success()
        .stderr(predicates::str::contains("No sites to deploy"));
}

/// Run a deploy of a directory with `ok.txt` and `prog.exe` against a server
/// that reports the given `supporter` value, and return the command output.
/// `.txt` is allowed for free accounts, `.exe` is not.
fn deploy_txt_and_exe(supporter: bool, config_extra: &str, expect_exe: bool) -> String {
    let local = tempfile::tempdir().unwrap();
    fs::write(local.path().join("ok.txt"), b"text file\n").unwrap();
    fs::write(local.path().join("prog.exe"), b"binary file\n").unwrap();

    let mut server = Server::new();
    let info = common::mock_info(&mut server, supporter);
    let list = server
        .mock("GET", "/list")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(r#"{"result":"success","files":[]}"#)
        .create();
    let upload_txt = server
        .mock("POST", "/upload")
        .match_body(Matcher::Regex("text file".to_owned()))
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(r#"{"result":"success","message":"uploaded"}"#)
        .expect(1)
        .create();
    // If `.exe` must not be uploaded, any request to this mock fails the
    // assertion below.
    let upload_exe = server
        .mock("POST", "/upload")
        .match_body(Matcher::Regex("binary file".to_owned()))
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(r#"{"result":"success","message":"uploaded"}"#)
        .expect(usize::from(expect_exe))
        .create();

    let config = common::config_file("apikeyvalue", local.path());
    if !config_extra.is_empty() {
        let text = fs::read_to_string(config.path()).unwrap();
        fs::write(config.path(), format!("{text}{config_extra}")).unwrap();
    }

    let mut cmd = common::command();
    cmd.arg("--api-url")
        .arg(server.url())
        .arg("deploy")
        .arg("--config")
        .arg(config.path());
    let output = cmd.assert().success().get_output().clone();

    info.assert();
    list.assert();
    upload_txt.assert();
    upload_exe.assert();
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn test_deploy_free_account_skips_disallowed_extensions() {
    let stderr = deploy_txt_and_exe(false, "", false);
    assert!(!stderr.contains("deprecated"), "{stderr}");
    // The skipped file is reported, and the allowed one is not.
    assert!(stderr.contains("Skipping \"prog.exe\""), "{stderr}");
    assert!(!stderr.contains("Skipping \"ok.txt\""), "{stderr}");
}

#[test]
fn test_deploy_free_account_keeps_remote_copies_of_skipped_files() {
    // A free account whose site already hosts files the client won't upload
    // (e.g. uploaded while the account was a supporter). They still exist
    // locally, so they must not be deleted remotely; a file that is really
    // gone locally must still be deleted.
    let local = tempfile::tempdir().unwrap();
    let exe = b"binary file\n";
    let license = b"license text\n";
    fs::write(local.path().join("prog.exe"), exe).unwrap();
    fs::write(local.path().join("LICENSE"), license).unwrap();

    let mut server = Server::new();
    let info = common::mock_info(&mut server, false);
    let entry = |path: &str, sha: &str| {
        format!(
            r#"{{ "path": "{path}", "is_directory": false, "size": 1,
                  "created_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                  "updated_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                  "sha1_hash": "{sha}" }}"#
        )
    };
    let list = server
        .mock("GET", "/list")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(format!(
            r#"{{"result":"success","files":[{},{},{}]}}"#,
            entry("LICENSE", &sha1_hex(b"old license\n")),
            entry("gone.txt", "00000000000000000000000000000000deadbeef"),
            entry("prog.exe", &sha1_hex(exe)),
        ))
        .create();
    let delete_gone = server
        .mock("POST", "/delete")
        .match_body(Matcher::UrlEncoded(
            "filenames[]".to_owned(),
            "gone.txt".to_owned(),
        ))
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(r#"{"result":"success","message":"deleted"}"#)
        .expect(1)
        .create();
    // Any other delete or upload hits no mock and fails the deploy; these
    // mocks only make the failure point at the culprit.
    let delete_skipped = server
        .mock("POST", "/delete")
        .match_body(Matcher::Regex("prog\\.exe|LICENSE".to_owned()))
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(r#"{"result":"success","message":"deleted"}"#)
        .expect(0)
        .create();

    let config = common::config_file("apikeyvalue", local.path());
    let mut cmd = common::command();
    cmd.arg("--api-url")
        .arg(server.url())
        .arg("deploy")
        .arg("--config")
        .arg(config.path());
    let output = cmd.assert().success().get_output().clone();
    let stderr = String::from_utf8_lossy(&output.stderr);

    info.assert();
    list.assert();
    delete_gone.assert();
    delete_skipped.assert();
    assert!(stderr.contains("Skipping \"prog.exe\""), "{stderr}");
    assert!(stderr.contains("Skipping \"LICENSE\""), "{stderr}");
}

#[test]
fn test_deploy_supporter_uploads_all_extensions() {
    let stderr = deploy_txt_and_exe(true, "", true);
    assert!(!stderr.contains("Skipping"), "{stderr}");
}

#[test]
fn test_deploy_deprecated_free_account_key_is_ignored_and_warned() {
    // `free_account = true` would have hidden `.exe`, but the server says
    // the account is a supporter, so it must be uploaded anyway.
    let stderr = deploy_txt_and_exe(true, "free_account = true\n", true);
    assert!(stderr.contains("free_account"), "{stderr}");
    assert!(stderr.contains("deprecated"), "{stderr}");
}
