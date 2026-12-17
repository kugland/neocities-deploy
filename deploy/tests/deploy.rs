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
use neocities_client::MAX_UPLOAD_SIZE;
use sha1::{Digest, Sha1};
use std::fmt::Write;
use std::fs;

mod common;

fn sha1_hex(s: &[u8]) -> String {
    Sha1::digest(s).iter().fold(String::new(), |mut hex, b| {
        let _ = write!(hex, "{b:02x}");
        hex
    })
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
    fs::create_dir(local.path().join("sub")).unwrap();
    fs::write(local.path().join("sub").join("new.txt"), new_file).unwrap();

    let keep_sha = sha1_hex(keep);
    let changed_remote_sha = sha1_hex(b"old content for changed\n");

    // ----- mock server -----
    let mut server = Server::new();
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

    // A nested file is uploaded under its path relative to the site root.
    let upload_new = server
        .mock("POST", "/upload")
        .match_body(Matcher::Regex(
            r#"(?s)name="sub/new\.txt".*brand new file"#.to_owned(),
        ))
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
fn test_deploy_no_default_ignores_uploads_git_and_env() {
    let local = tempfile::tempdir().unwrap();
    fs::write(local.path().join(".env"), "SECRET=1\n").unwrap();
    fs::create_dir(local.path().join(".git")).unwrap();
    fs::write(local.path().join(".git").join("HEAD"), "ref: main\n").unwrap();

    let mut server = Server::new();
    let list_mock = server
        .mock("GET", "/list")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(r#"{"result":"success","files":[]}"#)
        .create();
    let mut upload = |body: &str| {
        server
            .mock("POST", "/upload")
            .match_body(Matcher::Regex(body.to_owned()))
            .with_status(200)
            .with_header("Content-Type", "application/json")
            .with_body(r#"{"result":"success","message":"uploaded"}"#)
            .expect(1)
            .create()
    };
    let upload_env = upload(r#"(?s)name="\.env".*SECRET=1"#);
    let upload_head = upload(r#"(?s)name="\.git/HEAD".*ref: main"#);
    let config = common::config_file("apikeyvalue", local.path());

    let mut cmd = common::command();
    cmd.arg("--api-url")
        .arg(server.url())
        .arg("deploy")
        .arg("--no-default-ignores")
        .arg("--config")
        .arg(config.path());
    cmd.assert().success();
    list_mock.assert();
    upload_env.assert();
    upload_head.assert();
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
    // A single site whose upload fails with an error that doesn't just
    // reject the file (the site is out of space). With --ignore-errors, the
    // failed action must be logged and skipped instead of aborting the
    // deploy.
    let local = tempfile::tempdir().unwrap();
    fs::write(local.path().join("new.txt"), b"brand new file\n").unwrap();

    let mut server = Server::new();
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
        .with_body(r#"{"result":"error","error_type":"too_large","message":"no space"}"#)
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
    // must abort the deploy with a non-zero exit code. Unlike rejections of
    // single files, running out of space stops the deploy.
    let local = tempfile::tempdir().unwrap();
    fs::write(local.path().join("new.txt"), b"brand new file\n").unwrap();

    let mut server = Server::new();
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
        .with_body(r#"{"result":"error","error_type":"too_large","message":"no space"}"#)
        .create();

    let config = common::config_file("apikeyvalue", local.path());

    let mut cmd = common::command();
    cmd.arg("--api-url")
        .arg(server.url())
        .arg("deploy")
        .arg("--config")
        .arg(config.path());
    cmd.assert()
        .failure()
        .stderr(predicates::str::contains("API error: no space (too_large)"));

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
        .stderr(predicates::str::contains("No sites to deploy."));
}

/// A `/list` response body with the given `(path, sha1)` file entries.
fn list_body(files: &[(&str, &str)]) -> String {
    let entries = files
        .iter()
        .map(|(path, sha)| {
            format!(
                r#"{{ "path": "{path}", "is_directory": false, "size": 1,
                      "created_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                      "updated_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                      "sha1_hash": "{sha}" }}"#
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    format!(r#"{{"result":"success","files":[{entries}]}}"#)
}

#[test]
fn test_deploy_warns_and_keeps_remote_copies_of_rejected_files() {
    // The server rejects `prog.exe` (a free site can't host its type), and
    // `big.bin` is over the size limit, so it is never sent. Both still exist
    // locally, so their outdated remote copies must stay, and the deploy must
    // go on and succeed, even without --ignore-errors. A file that is really
    // gone locally must still be deleted.
    let local = tempfile::tempdir().unwrap();
    fs::write(local.path().join("ok.txt"), b"text file\n").unwrap();
    fs::write(local.path().join("prog.exe"), b"binary file\n").unwrap();
    // Sparse, so it takes no disk space.
    fs::File::create(local.path().join("big.bin"))
        .unwrap()
        .set_len(MAX_UPLOAD_SIZE + 1_000_000)
        .unwrap();

    let mut server = Server::new();
    let list = server
        .mock("GET", "/list")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(list_body(&[
            ("big.bin", "00000000000000000000000000000000000b1b1b"),
            ("gone.txt", "00000000000000000000000000000000deadbeef"),
            ("prog.exe", &sha1_hex(b"old binary file\n")),
        ]))
        .create();
    let upload_txt = server
        .mock("POST", "/upload")
        .match_body(Matcher::Regex("text file".to_owned()))
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(r#"{"result":"success","message":"uploaded"}"#)
        .expect(1)
        .create();
    let upload_exe = server
        .mock("POST", "/upload")
        .match_body(Matcher::Regex("binary file".to_owned()))
        .with_status(400)
        .with_header("Content-Type", "application/json")
        .with_body(
            r#"{"result":"error","error_type":"invalid_file_type",
                "message":"prog.exe is not an allowed file type for free sites, supporter required"}"#,
        )
        .expect(1)
        .create();
    let upload_big = server
        .mock("POST", "/upload")
        .match_body(Matcher::Regex("big\\.bin".to_owned()))
        .expect(0)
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
    let delete_rejected = server
        .mock("POST", "/delete")
        .match_body(Matcher::Regex("prog\\.exe|big\\.bin".to_owned()))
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

    list.assert();
    upload_txt.assert();
    upload_exe.assert();
    upload_big.assert();
    delete_gone.assert();
    delete_rejected.assert();
    assert!(
        stderr.contains("Server rejected \"prog.exe\": prog.exe is not an allowed file type"),
        "{stderr}"
    );
    assert!(
        stderr.contains(
            "Skipping \"big.bin\": it is 101.0 MB, over the server's 100.0 MB limit; its remote \
             copy, if any, was left untouched"
        ),
        "{stderr}"
    );
    assert!(!stderr.contains("Server rejected \"ok.txt\""), "{stderr}");
    assert!(
        stderr.contains(
            "Site lorem.com: not uploaded: 1 file whose type free accounts can't host, 1 file \
             over the size limit"
        ),
        "{stderr}"
    );
}

#[test]
fn test_deploy_warns_when_a_rejected_file_replaced_a_remote_directory() {
    // Locally `docs` is a file; remotely it is a directory. The directory is
    // deleted before the upload, so when the server rejects the file, the
    // warning must not claim the remote copy was left untouched.
    let local = tempfile::tempdir().unwrap();
    fs::write(local.path().join("docs"), b"binary file\n").unwrap();

    let mut server = Server::new();
    let _list = server
        .mock("GET", "/list")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(
            r#"{"result":"success","files":[
                { "path": "docs", "is_directory": true,
                  "created_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                  "updated_at": "Sat, 13 Feb 2016 03:04:00 -0000" }
            ]}"#,
        )
        .create();
    let delete_dir = server
        .mock("POST", "/delete")
        .match_body(Matcher::UrlEncoded(
            "filenames[]".to_owned(),
            "docs".to_owned(),
        ))
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(r#"{"result":"success","message":"deleted"}"#)
        .expect(1)
        .create();
    let upload = server
        .mock("POST", "/upload")
        .with_status(400)
        .with_header("Content-Type", "application/json")
        .with_body(r#"{"result":"error","error_type":"invalid_file_type","message":"bad type"}"#)
        .expect(1)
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

    delete_dir.assert();
    upload.assert();
    assert!(
        stderr.contains(
            "Server rejected \"docs\": bad type; the remote directory at its path had already \
             been deleted"
        ),
        "{stderr}"
    );
}

#[test]
fn test_deploy_warns_when_a_rejected_file_failed_to_replace_a_remote_directory() {
    // As above, but deleting the directory fails, and --ignore-errors goes
    // on to the upload: the directory is still there, so the warning must
    // not claim it was deleted.
    let local = tempfile::tempdir().unwrap();
    fs::write(local.path().join("docs"), b"binary file\n").unwrap();

    let mut server = Server::new();
    let _list = server
        .mock("GET", "/list")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(
            r#"{"result":"success","files":[
                { "path": "docs", "is_directory": true,
                  "created_at": "Sat, 13 Feb 2016 03:04:00 -0000",
                  "updated_at": "Sat, 13 Feb 2016 03:04:00 -0000" }
            ]}"#,
        )
        .create();
    let delete_dir = server
        .mock("POST", "/delete")
        .with_status(500)
        .expect(1)
        .create();
    let upload = server
        .mock("POST", "/upload")
        .with_status(400)
        .with_header("Content-Type", "application/json")
        .with_body(r#"{"result":"error","error_type":"invalid_file_type","message":"bad type"}"#)
        .expect(1)
        .create();

    let config = common::config_file("apikeyvalue", local.path());
    let mut cmd = common::command();
    cmd.arg("--api-url")
        .arg(server.url())
        .arg("--ignore-errors")
        .arg("deploy")
        .arg("--config")
        .arg(config.path());
    let output = cmd.assert().success().get_output().clone();
    let stderr = String::from_utf8_lossy(&output.stderr);

    delete_dir.assert();
    upload.assert();
    assert!(
        stderr.contains(
            "Server rejected \"docs\": bad type; its remote copy, if any, was left untouched"
        ),
        "{stderr}"
    );
}

#[test]
fn test_deploy_deprecated_free_account_key_is_ignored_and_warned() {
    // `free_account = true` used to hide `.exe` files; now every file is
    // offered to the server.
    let local = tempfile::tempdir().unwrap();
    fs::write(local.path().join("prog.exe"), b"binary file\n").unwrap();

    let mut server = Server::new();
    let _list = server
        .mock("GET", "/list")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(list_body(&[]))
        .create();
    let upload_exe = server
        .mock("POST", "/upload")
        .match_body(Matcher::Regex("binary file".to_owned()))
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(r#"{"result":"success","message":"uploaded"}"#)
        .expect(1)
        .create();

    let config = common::config_file("apikeyvalue", local.path());
    let text = fs::read_to_string(config.path()).unwrap();
    fs::write(config.path(), format!("{text}free_account = true\n")).unwrap();

    let mut cmd = common::command();
    cmd.arg("--api-url")
        .arg(server.url())
        .arg("deploy")
        .arg("--config")
        .arg(config.path());
    let output = cmd.assert().success().get_output().clone();
    let stderr = String::from_utf8_lossy(&output.stderr);

    upload_exe.assert();
    assert!(
        stderr.contains("`free_account` is deprecated and ignored"),
        "{stderr}"
    );
}

#[test]
fn test_deploy_without_local_index_keeps_remote_index_and_goes_on() {
    // The server never lets a site delete `index.html`. The deploy must warn
    // and go on to the actions after it (`not_found.html` sorts after it),
    // and succeed even without --ignore-errors.
    let local = tempfile::tempdir().unwrap();
    fs::write(local.path().join("page.html"), b"page\n").unwrap();

    let mut server = Server::new();
    let list = server
        .mock("GET", "/list")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(list_body(&[
            ("index.html", "00000000000000000000000000000000000001de"),
            ("not_found.html", "000000000000000000000000000000000000404f"),
        ]))
        .create();
    // The server never lets a site delete it, so it isn't even asked.
    let delete_index = server
        .mock("POST", "/delete")
        .match_body(Matcher::UrlEncoded(
            "filenames[]".to_owned(),
            "index.html".to_owned(),
        ))
        .expect(0)
        .create();
    let delete_not_found = server
        .mock("POST", "/delete")
        .match_body(Matcher::UrlEncoded(
            "filenames[]".to_owned(),
            "not_found.html".to_owned(),
        ))
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(r#"{"result":"success","message":"deleted"}"#)
        .expect(1)
        .create();
    let upload_page = server
        .mock("POST", "/upload")
        .match_body(Matcher::Regex("page".to_owned()))
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(r#"{"result":"success","message":"uploaded"}"#)
        .expect(1)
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

    list.assert();
    delete_index.assert();
    delete_not_found.assert();
    upload_page.assert();
    assert!(
        stderr.contains(
            "Not deleting \"index.html\": the server never lets a site delete its index.html; \
             it was left in place"
        ),
        "{stderr}"
    );
    // It isn't an upload, so it isn't in the "not uploaded" summary.
    assert!(!stderr.contains("not uploaded"), "{stderr}");
}

#[test]
fn test_deploy_skips_uploads_under_a_kept_index() {
    // Locally `index.html` is a directory; remotely it is a file, which the
    // server never lets a site delete. Nothing can then be stored under
    // `index.html/`, so those uploads must be skipped, not sent, and the
    // deploy must go on and succeed.
    let local = tempfile::tempdir().unwrap();
    fs::create_dir(local.path().join("index.html")).unwrap();
    fs::write(
        local.path().join("index.html").join("a.html"),
        b"under index\n",
    )
    .unwrap();
    fs::write(local.path().join("zz.html"), b"after index\n").unwrap();

    let mut server = Server::new();
    let list = server
        .mock("GET", "/list")
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(list_body(&[(
            "index.html",
            "00000000000000000000000000000000000001de",
        )]))
        .create();
    // The server never lets a site delete it, so it isn't even asked.
    let delete_index = server
        .mock("POST", "/delete")
        .match_body(Matcher::UrlEncoded(
            "filenames[]".to_owned(),
            "index.html".to_owned(),
        ))
        .expect(0)
        .create();
    let upload_under_index = server
        .mock("POST", "/upload")
        .match_body(Matcher::Regex("under index".to_owned()))
        .expect(0)
        .create();
    let upload_after = server
        .mock("POST", "/upload")
        .match_body(Matcher::Regex("after index".to_owned()))
        .with_status(200)
        .with_header("Content-Type", "application/json")
        .with_body(r#"{"result":"success","message":"uploaded"}"#)
        .expect(1)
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

    list.assert();
    delete_index.assert();
    upload_under_index.assert();
    upload_after.assert();
    assert!(
        stderr.contains(
            "Skipping \"index.html/a.html\": the site's index.html file is in its way, and the \
             server can't delete it"
        ),
        "{stderr}"
    );
    assert!(
        stderr.contains("Site lorem.com: not uploaded: 1 file under index.html"),
        "{stderr}"
    );
}
