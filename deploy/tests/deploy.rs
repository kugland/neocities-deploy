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

use common::{Api, Config, Reply, dir, file, listing};
use mockito::Matcher;
use neocities_client::MAX_UPLOAD_SIZE;
use std::fs;

mod common;

/// Matches a `/delete` request for `path`.
fn deleting(path: &str) -> Matcher {
    Matcher::UrlEncoded("filenames[]".to_owned(), path.to_owned())
}

/// Matches a request whose body matches `regex`.
fn body(regex: &str) -> Matcher {
    Matcher::Regex(regex.to_owned())
}

#[test]
fn test_deploy_uploads_and_deletes() {
    let local = tempfile::tempdir().unwrap();
    let keep = b"keep_content\n";
    fs::write(local.path().join("keep.txt"), keep).unwrap();
    fs::write(
        local.path().join("changed.txt"),
        b"new content for changed\n",
    )
    .unwrap();
    fs::create_dir(local.path().join("sub")).unwrap();
    fs::write(
        local.path().join("sub").join("new.txt"),
        b"brand new file\n",
    )
    .unwrap();

    let mut api = Api::new();
    let list = api
        .mock("GET", "/list")
        .json(&listing([
            file("changed.txt", b"old content for changed\n"),
            file("gone.txt", b"gone\n"),
            file("keep.txt", keep),
        ]))
        .create();
    let upload_changed = api
        .mock("POST", "/upload")
        .match_body(body("new content for changed"))
        .succeeds()
        .expect(1)
        .create();
    // A nested file is uploaded under its path relative to the site root.
    let upload_new = api
        .mock("POST", "/upload")
        .match_body(body(r#"(?s)name="sub/new\.txt".*brand new file"#))
        .succeeds()
        .expect(1)
        .create();
    let delete_gone = api
        .mock("POST", "/delete")
        .match_body(deleting("gone.txt"))
        .succeeds()
        .expect(1)
        .create();

    let config = Config::new()
        .site("lorem.com", "apikey", local.path())
        .write();
    api.run(&config, &["-v", "deploy"]).success();

    list.assert();
    upload_changed.assert();
    upload_new.assert();
    delete_gone.assert();
}

#[test]
fn test_deploy_no_changes_no_writes() {
    let local = tempfile::tempdir().unwrap();
    let content = b"hello\n";
    fs::write(local.path().join("only.txt"), content).unwrap();

    let mut api = Api::new();
    let list = api
        .mock("GET", "/list")
        .json(&listing([file("only.txt", content)]))
        .create();
    // No upload/delete mocks: any call would 501 from mockito, failing the
    // run.
    let config = Config::new()
        .site("lorem.com", "apikey", local.path())
        .write();
    api.run(&config, &["deploy"]).success();

    list.assert();
}

#[test]
fn test_deploy_no_default_ignores_uploads_git_and_env() {
    let local = tempfile::tempdir().unwrap();
    fs::write(local.path().join(".env"), "SECRET=1\n").unwrap();
    fs::create_dir(local.path().join(".git")).unwrap();
    fs::write(local.path().join(".git").join("HEAD"), "ref: main\n").unwrap();

    let mut api = Api::new();
    let list = api.mock("GET", "/list").json(&listing([])).create();
    let mut upload = |regex: &str| {
        api.mock("POST", "/upload")
            .match_body(body(regex))
            .succeeds()
            .expect(1)
            .create()
    };
    let upload_env = upload(r#"(?s)name="\.env".*SECRET=1"#);
    let upload_head = upload(r#"(?s)name="\.git/HEAD".*ref: main"#);

    let config = Config::new()
        .site("lorem.com", "apikey", local.path())
        .write();
    api.run(&config, &["deploy", "--no-default-ignores"])
        .success();

    list.assert();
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
    fs::write(ok_dir.path().join("new.txt"), b"brand new file\n").unwrap();

    let mut api = Api::new();
    let broken_list = api
        .mock("GET", "/list")
        .match_header("Authorization", "Bearer broken-key")
        .api_error("invalid_auth", "bad creds")
        .create();
    let ok_list = api
        .mock("GET", "/list")
        .match_header("Authorization", "Bearer ok-key")
        .json(&listing([]))
        .create();
    let ok_upload = api
        .mock("POST", "/upload")
        .match_header("Authorization", "Bearer ok-key")
        .match_body(body("brand new file"))
        .succeeds()
        .expect(1)
        .create();

    let config = Config::new()
        .site("broken.com", "broken-key", broken_dir.path())
        .site("ok.com", "ok-key", ok_dir.path())
        .write();
    api.run(&config, &["--ignore-errors", "deploy"]).success();

    broken_list.assert();
    ok_list.assert();
    ok_upload.assert();
}

#[test]
fn test_deploy_ignore_errors_continues_after_action_failure() {
    // A single site whose upload fails with an error that doesn't just
    // reject the file (the site is out of space). With --ignore-errors, the
    // failed action must be logged and skipped instead of aborting the
    // deploy.
    let local = tempfile::tempdir().unwrap();
    fs::write(local.path().join("new.txt"), b"brand new file\n").unwrap();

    let mut api = Api::new();
    let list = api.mock("GET", "/list").json(&listing([])).create();
    let upload = api
        .mock("POST", "/upload")
        .api_error("too_large", "no space")
        .create();

    let config = Config::new()
        .site("lorem.com", "apikey", local.path())
        .write();
    api.run(&config, &["--ignore-errors", "deploy"]).success();

    list.assert();
    upload.assert();
}

#[test]
fn test_deploy_without_ignore_errors_aborts_on_action_failure() {
    // Same setup as above, but without --ignore-errors: the failed upload
    // must abort the deploy with a non-zero exit code. Unlike rejections of
    // single files, running out of space stops the deploy.
    let local = tempfile::tempdir().unwrap();
    fs::write(local.path().join("new.txt"), b"brand new file\n").unwrap();

    let mut api = Api::new();
    let list = api.mock("GET", "/list").json(&listing([])).create();
    let upload = api
        .mock("POST", "/upload")
        .api_error("too_large", "no space")
        .create();

    let config = Config::new()
        .site("lorem.com", "apikey", local.path())
        .write();
    api.run(&config, &["deploy"])
        .failure()
        .stderr(predicates::str::contains("API error: no space (too_large)"));

    list.assert();
    upload.assert();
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

    let mut api = Api::new();
    let list = api
        .mock("GET", "/list")
        .json(&listing([
            file("big.bin", b"old big file\n"),
            file("gone.txt", b"gone\n"),
            file("prog.exe", b"old binary file\n"),
        ]))
        .create();
    let upload_txt = api
        .mock("POST", "/upload")
        .match_body(body("text file"))
        .succeeds()
        .expect(1)
        .create();
    let upload_exe = api
        .mock("POST", "/upload")
        .match_body(body("binary file"))
        .api_error(
            "invalid_file_type",
            "prog.exe is not an allowed file type for free sites, supporter required",
        )
        .expect(1)
        .create();
    let upload_big = api
        .mock("POST", "/upload")
        .match_body(body(r"big\.bin"))
        .expect(0)
        .create();
    let delete_gone = api
        .mock("POST", "/delete")
        .match_body(deleting("gone.txt"))
        .succeeds()
        .expect(1)
        .create();
    let delete_rejected = api
        .mock("POST", "/delete")
        .match_body(body(r"prog\.exe|big\.bin"))
        .succeeds()
        .expect(0)
        .create();

    let config = Config::new()
        .site("lorem.com", "apikey", local.path())
        .write();
    let output = api.run(&config, &["deploy"]).success();
    let stderr = String::from_utf8_lossy(&output.get_output().stderr);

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

    let mut api = Api::new();
    let _list = api
        .mock("GET", "/list")
        .json(&listing([dir("docs")]))
        .create();
    let delete_dir = api
        .mock("POST", "/delete")
        .match_body(deleting("docs"))
        .succeeds()
        .expect(1)
        .create();
    let upload = api
        .mock("POST", "/upload")
        .api_error("invalid_file_type", "bad type")
        .expect(1)
        .create();

    let config = Config::new()
        .site("lorem.com", "apikey", local.path())
        .write();
    let output = api.run(&config, &["deploy"]).success();
    let stderr = String::from_utf8_lossy(&output.get_output().stderr);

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

    let mut api = Api::new();
    let _list = api
        .mock("GET", "/list")
        .json(&listing([dir("docs")]))
        .create();
    let delete_dir = api
        .mock("POST", "/delete")
        .with_status(500)
        .expect(1)
        .create();
    let upload = api
        .mock("POST", "/upload")
        .api_error("invalid_file_type", "bad type")
        .expect(1)
        .create();

    let config = Config::new()
        .site("lorem.com", "apikey", local.path())
        .write();
    let output = api.run(&config, &["--ignore-errors", "deploy"]).success();
    let stderr = String::from_utf8_lossy(&output.get_output().stderr);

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

    let mut api = Api::new();
    let _list = api.mock("GET", "/list").json(&listing([])).create();
    let upload_exe = api
        .mock("POST", "/upload")
        .match_body(body("binary file"))
        .succeeds()
        .expect(1)
        .create();

    let config = Config::new()
        .site("lorem.com", "apikey", local.path())
        .with("free_account", true)
        .write();
    let output = api.run(&config, &["deploy"]).success();
    let stderr = String::from_utf8_lossy(&output.get_output().stderr);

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

    let mut api = Api::new();
    let list = api
        .mock("GET", "/list")
        .json(&listing([
            file("index.html", b"remote index\n"),
            file("not_found.html", b"remote 404\n"),
        ]))
        .create();
    // The server never lets a site delete it, so it isn't even asked.
    let delete_index = api
        .mock("POST", "/delete")
        .match_body(deleting("index.html"))
        .expect(0)
        .create();
    let delete_not_found = api
        .mock("POST", "/delete")
        .match_body(deleting("not_found.html"))
        .succeeds()
        .expect(1)
        .create();
    let upload_page = api
        .mock("POST", "/upload")
        .match_body(body("page"))
        .succeeds()
        .expect(1)
        .create();

    let config = Config::new()
        .site("lorem.com", "apikey", local.path())
        .write();
    let output = api.run(&config, &["deploy"]).success();
    let stderr = String::from_utf8_lossy(&output.get_output().stderr);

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

    let mut api = Api::new();
    let list = api
        .mock("GET", "/list")
        .json(&listing([file("index.html", b"remote index\n")]))
        .create();
    // The server never lets a site delete it, so it isn't even asked.
    let delete_index = api
        .mock("POST", "/delete")
        .match_body(deleting("index.html"))
        .expect(0)
        .create();
    let upload_under_index = api
        .mock("POST", "/upload")
        .match_body(body("under index"))
        .expect(0)
        .create();
    let upload_after = api
        .mock("POST", "/upload")
        .match_body(body("after index"))
        .succeeds()
        .expect(1)
        .create();

    let config = Config::new()
        .site("lorem.com", "apikey", local.path())
        .write();
    let output = api.run(&config, &["deploy"]).success();
    let stderr = String::from_utf8_lossy(&output.get_output().stderr);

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
