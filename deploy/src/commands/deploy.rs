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

use crate::trees::Entry;
use crate::{
    params::{Params, Site},
    trees,
};
use anyhow::Result;
use bytesize::ByteSize;
use itertools::{
    EitherOrBoth::{Both, Left, Right},
    Itertools,
};
use neocities_client::{Client, ErrorKind, MAX_UPLOAD_SIZE};
use parse_display::Display;
use std::collections::HashSet;
use std::fs;

/// Deploy local files to the site(s).
pub fn deploy(params: &Params) -> Result<()> {
    let sites = params.sites()?;
    if sites.is_empty() {
        eprintln!("No sites to deploy");
        return Ok(());
    }
    for (name, site) in sites {
        deploy_site(params, &name, &site).or_else(|e| {
            if params.ignore_errors {
                log::error!("{e}");
                Ok(())
            } else {
                Err(e)
            }
        })?;
    }
    log::info!("Deployment complete");
    Ok(())
}

/// Deploy a single site, stopping at its first error.
///
/// Some files are not uploaded, but are not errors either: files over
/// [`MAX_UPLOAD_SIZE`], which are never sent, and files the server rejects
/// (see [`rejection`]). They are reported with a warning, and the deploy goes
/// on. Since they still exist locally, their remote copies, if any, are left
/// untouched, except for a remote directory at the same path, which is
/// deleted before the upload is tried.
///
/// Likewise, the server never lets a site delete its `index.html`, so when
/// the local tree has none, the remote one is left in place with a warning.
/// If the local `index.html` is a directory, its files are skipped too: the
/// remote file is in their way.
fn deploy_site(params: &Params, name: &str, site: &Site) -> Result<()> {
    log::info!("Deploying site: {name}");
    if site.free_account.is_some() {
        log::warn!(
            "Site {name}: `free_account` is deprecated and ignored; files the server rejects are \
             now reported as warnings. You can remove it from the configuration file."
        );
    }
    let client = site.build_client(params.api_url.as_deref())?;
    let local = trees::local_tree(&site.path, !params.no_default_ignores)?;
    let list = client.list()?;
    let remote = trees::remote_tree(&list)?;
    let mut skipped = Skipped::default();
    // Path of the remote directory the previous action deleted, if any. A
    // local file replacing a remote directory is uploaded right after it.
    let mut deleted_dir: Option<String> = None;
    // Set once the server refuses to delete `index.html`: the file stays, so
    // nothing can be uploaded under `index.html/`.
    let mut index_kept = false;
    for action in Action::make_strategy(local, remote) {
        let remote_note = if deleted_dir.take().as_deref() == Some(action.path()) {
            "the remote directory at its path had already been deleted"
        } else {
            "its remote copy, if any, was left untouched"
        };
        if index_kept && action.path().starts_with("index.html/") {
            log::warn!(
                "Skipping {:?}: the site's index.html file is in its way, and the server can't \
                 delete it",
                action.path()
            );
            skipped.under_index += 1;
            continue;
        }
        if let Some(size) = action.oversize() {
            log::warn!(
                "Skipping {:?}: it is {}, over the server's {} limit; {}",
                action.path(),
                ByteSize(size).display().si(),
                ByteSize(MAX_UPLOAD_SIZE).display().si(),
                remote_note
            );
            skipped.too_large += 1;
            continue;
        }
        match action.apply(&client) {
            Ok(()) => {
                if let Action::DeleteRemote(entry) = &action
                    && !entry.is_file()
                {
                    deleted_dir = Some(entry.path.clone());
                }
            }
            Err(e) => match rejection(&e) {
                Some(Rejection::FileType(message)) => {
                    log::warn!(
                        "Server rejected {:?}: {}; {}",
                        action.path(),
                        message,
                        remote_note
                    );
                    skipped.file_type += 1;
                }
                Some(Rejection::IndexDeletion(message)) => {
                    log::warn!(
                        "Server refused to delete {:?}: {}; it was left in place",
                        action.path(),
                        message
                    );
                    index_kept = true;
                }
                None if params.ignore_errors => log::error!("{e}"),
                None => return Err(e),
            },
        }
    }
    if let Some(summary) = skipped.summary() {
        log::warn!("Site {name}: not uploaded: {summary}");
    }
    Ok(())
}

/// A server refusal that concerns a single action and says nothing about the
/// rest of the deploy. Each variant holds the server's message.
#[derive(Debug, PartialEq)]
enum Rejection<'a> {
    /// The uploaded file's type is not allowed for the account (most likely
    /// a free account, or a supporter plan that lapsed).
    FileType(&'a str),
    /// The action tried to delete the site's `index.html`, which the server
    /// never allows.
    IndexDeletion(&'a str),
}

/// If the error is a [`Rejection`], return it.
///
/// Files over the size limit are never sent (see [`Action::oversize`]), so a
/// [`ErrorKind::TooLarge`] means the site is out of space, which stops the
/// deploy.
fn rejection(error: &anyhow::Error) -> Option<Rejection<'_>> {
    match error.downcast_ref::<neocities_client::Error>()? {
        neocities_client::Error::Api { kind, message } => match kind {
            ErrorKind::InvalidFileType => Some(Rejection::FileType(message)),
            ErrorKind::CannotDeleteIndex => Some(Rejection::IndexDeletion(message)),
            _ => None,
        },
        _ => None,
    }
}

/// Count of the files that were not uploaded, by reason.
#[derive(Default)]
struct Skipped {
    /// Files the server rejected because the account can't host their type.
    file_type: usize,
    /// Files over [`MAX_UPLOAD_SIZE`], which were never sent.
    too_large: usize,
    /// Files under a local `index.html` directory, which were never sent:
    /// the site's `index.html` file, which the server can't delete, is in
    /// their way.
    under_index: usize,
}

impl Skipped {
    /// Describe the skipped files, or return `None` if there were none.
    fn summary(&self) -> Option<String> {
        let files = |n: usize| {
            if n == 1 {
                "1 file".to_owned()
            } else {
                format!("{n} files")
            }
        };
        let mut parts = Vec::new();
        if self.file_type > 0 {
            let n = self.file_type;
            let verb = if n == 1 { "whose type" } else { "whose types" };
            parts.push(format!("{} {verb} free accounts can't host", files(n)));
        }
        if self.too_large > 0 {
            parts.push(format!("{} over the size limit", files(self.too_large)));
        }
        if self.under_index > 0 {
            parts.push(format!(
                "{} under index.html, which the server can't delete",
                files(self.under_index)
            ));
        }
        (!parts.is_empty()).then(|| parts.join(", "))
    }
}

#[derive(Clone, Debug, PartialEq, Display)]
/// Actions to deploy the local tree to the site.
pub enum Action {
    /// Upload a file to the remote entry.
    #[display("upload {0.path}")]
    Upload(Entry),
    /// Delete a remote entry.
    #[display("delete remote {0.path}")]
    DeleteRemote(Entry),
}

impl Action {
    /// Path of the entry the action applies to.
    fn path(&self) -> &str {
        match self {
            Action::Upload(entry) | Action::DeleteRemote(entry) => &entry.path,
        }
    }

    /// If the action uploads a file over [`MAX_UPLOAD_SIZE`], return its
    /// size.
    ///
    /// The server would reject such a file only after receiving all of it,
    /// and with an error it also uses for a site that is out of space.
    fn oversize(&self) -> Option<u64> {
        match self {
            Action::Upload(Entry {
                info: Some(info), ..
            }) if info.size > MAX_UPLOAD_SIZE => Some(info.size),
            _ => None,
        }
    }

    /// Apply the action to the client.
    fn apply(&self, client: &Client) -> Result<()> {
        log::info!("Action: {self}");
        match self {
            Action::Upload(entry) => {
                let local_path = entry.local_path.as_ref().expect("local_path not set");
                let file = fs::read(local_path)?;
                client.upload(&[(&entry.path, &file)])?;
                Ok(())
            }
            Action::DeleteRemote(entry) => {
                client.delete(&[&entry.path])?;
                Ok(())
            }
        }
    }

    /// Compare two file trees and create a strategy to deploy them.
    ///
    /// **Note:** This function assumes that the two trees are sorted by path.
    /// Both `local_tree` and `remote_tree` return sorted trees, so this
    /// should be a safe assumption.
    fn make_strategy(local: Vec<Entry>, remote: Vec<Entry>) -> Vec<Action> {
        use Action::{DeleteRemote, Upload};

        // Remote directories already marked for deletion.
        let mut deleted_dirs = HashSet::new();
        local
            .into_iter()
            .merge_join_by(remote, |a, b| a.path.cmp(&b.path))
            .flat_map(|pair| match pair {
                // Local is a file, remote has no entry: upload.
                Left(l) if l.is_file() => vec![Upload(l)],
                // Local is a directory, remote has no entry: do nothing.
                Left(_) => vec![],
                // Local has no entry, remote is either a file or a directory:
                // delete remote.
                Right(r) => vec![DeleteRemote(r)],
                // Now for the cases where we have both local and remote
                // entries:
                Both(l, r) => match (l.is_file(), r.is_file(), l.is_same(&r)) {
                    // Remote is a file, local is a directory: delete remote.
                    (false, true, _) => vec![DeleteRemote(r)],
                    // Local is a file, remote is a directory: delete remote,
                    // upload.
                    (true, false, _) => vec![DeleteRemote(r), Upload(l)],
                    // Both are files, but different: upload.
                    (true, true, false) => vec![Upload(l)],
                    // Otherwise, do nothing.
                    _ => vec![],
                },
            })
            .filter(|action| {
                // After the deletion of a directory, skip the deletion of
                // anything under it; otherwise, we would get errors because
                // those entries would already be gone when we try to delete
                // them. They don't always come right after the directory:
                // siblings such as `a-b` and `a.txt` sort between `a` and
                // `a/…`.
                let DeleteRemote(entry) = action else {
                    return true;
                };
                let under_deleted_dir = entry
                    .path
                    .match_indices('/')
                    .any(|(i, _)| deleted_dirs.contains(&entry.path[..i]));
                if under_deleted_dir {
                    return false;
                }
                if !entry.is_file() {
                    deleted_dirs.insert(entry.path.clone());
                }
                true
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trees::FileInfo;
    use std::path::PathBuf;

    fn file(path: &str, sha: &str) -> Entry {
        Entry {
            path: path.to_owned(),
            info: Some(FileInfo {
                size: 1,
                sha1_sum: sha.to_owned(),
            }),
            local_path: Some(PathBuf::from(path)),
        }
    }

    fn dir(path: &str) -> Entry {
        Entry {
            path: path.to_owned(),
            info: None,
            local_path: Some(PathBuf::from(path)),
        }
    }

    #[test]
    fn strategy_local_only_file() {
        let local = vec![file("a.txt", "h1")];
        assert_eq!(
            Action::make_strategy(local.clone(), vec![]),
            vec![Action::Upload(local[0].clone())]
        );
    }

    #[test]
    fn strategy_local_only_dir_does_nothing() {
        let local = vec![dir("subdir")];
        assert_eq!(Action::make_strategy(local, vec![]), vec![]);
    }

    #[test]
    fn strategy_remote_only_file() {
        let remote = vec![file("a.txt", "h1")];
        assert_eq!(
            Action::make_strategy(vec![], remote.clone()),
            vec![Action::DeleteRemote(remote[0].clone())]
        );
    }

    #[test]
    fn strategy_remote_only_dir() {
        let remote = vec![dir("subdir")];
        assert_eq!(
            Action::make_strategy(vec![], remote.clone()),
            vec![Action::DeleteRemote(remote[0].clone())]
        );
    }

    #[test]
    fn strategy_same_file_no_action() {
        let local = vec![file("a.txt", "h1")];
        let remote = vec![file("a.txt", "h1")];
        assert_eq!(Action::make_strategy(local, remote), vec![]);
    }

    #[test]
    fn strategy_diff_file_uploads() {
        let local = vec![file("a.txt", "h1")];
        let remote = vec![file("a.txt", "h2")];
        assert_eq!(
            Action::make_strategy(local.clone(), remote),
            vec![Action::Upload(local[0].clone())]
        );
    }

    #[test]
    fn strategy_local_file_remote_dir() {
        let local = vec![file("x", "h1")];
        let remote = vec![dir("x")];
        assert_eq!(
            Action::make_strategy(local.clone(), remote.clone()),
            vec![
                Action::DeleteRemote(remote[0].clone()),
                Action::Upload(local[0].clone()),
            ]
        );
    }

    #[test]
    fn strategy_local_dir_remote_file() {
        let local = vec![dir("x")];
        let remote = vec![file("x", "h1")];
        assert_eq!(
            Action::make_strategy(local, remote.clone()),
            vec![Action::DeleteRemote(remote[0].clone())]
        );
    }

    #[test]
    fn strategy_dedup_children_of_deleted_dir() {
        let remote = vec![
            dir("subdir"),
            file("subdir/a.txt", "h1"),
            file("subdir/nested/b.txt", "h2"),
        ];
        // Local empty: subdir, subdir/a.txt, subdir/nested/b.txt all marked
        // for deletion, but only the parent delete should remain.
        assert_eq!(
            Action::make_strategy(vec![], remote.clone()),
            vec![Action::DeleteRemote(remote[0].clone())]
        );
    }

    #[test]
    fn strategy_dedup_only_when_real_child_path() {
        // "foo" then "foobar" — NOT a child, must not be suppressed.
        let remote = vec![dir("foo"), file("foobar", "h1")];
        assert_eq!(
            Action::make_strategy(vec![], remote.clone()),
            vec![
                Action::DeleteRemote(remote[0].clone()),
                Action::DeleteRemote(remote[1].clone()),
            ]
        );
    }

    #[test]
    fn strategy_dedup_children_sorted_after_a_sibling() {
        // '-' and '.' sort before '/', so siblings of a deleted directory can
        // come between it and its children. Deleting a child that is already
        // gone fails with `missing_files` and aborts the deploy.
        let remote = vec![
            dir("a"),
            file("a-b", "h1"),
            dir("a.d"),
            file("a.d/x", "h2"),
            file("a/c", "h3"),
            file("a/d/e", "h4"),
        ];
        assert_eq!(
            Action::make_strategy(vec![], remote.clone()),
            vec![
                Action::DeleteRemote(remote[0].clone()),
                Action::DeleteRemote(remote[1].clone()),
                Action::DeleteRemote(remote[2].clone()),
            ]
        );
    }

    #[test]
    fn strategy_dedup_children_of_dir_replaced_by_local_file() {
        let local = vec![file("x", "h1")];
        let remote = vec![dir("x"), file("x/y", "h2")];
        assert_eq!(
            Action::make_strategy(local.clone(), remote.clone()),
            vec![
                Action::DeleteRemote(remote[0].clone()),
                Action::Upload(local[0].clone()),
            ]
        );
    }

    #[test]
    fn strategy_mixed() {
        let local = vec![
            file("keep.txt", "h_keep"),
            file("modified.txt", "h_new"),
            file("new.txt", "h_new2"),
            dir("shared_dir"),
            file("shared_dir/inside.txt", "h_inside"),
        ];
        let remote = vec![
            dir("gone_dir"),
            file("gone_dir/orphan.txt", "h_orphan"),
            file("keep.txt", "h_keep"),
            file("modified.txt", "h_old"),
            dir("shared_dir"),
            file("shared_dir/inside.txt", "h_inside"),
        ];
        let expected = vec![
            Action::DeleteRemote(remote[0].clone()), // gone_dir; orphan child suppressed
            Action::Upload(local[1].clone()),        // modified.txt
            Action::Upload(local[2].clone()),        // new.txt
        ];
        assert_eq!(Action::make_strategy(local, remote), expected);
    }

    #[test]
    fn skipped_summary() {
        let mut s = Skipped::default();
        assert_eq!(s.summary(), None);
        s.file_type = 1;
        assert_eq!(
            s.summary().unwrap(),
            "1 file whose type free accounts can't host"
        );
        s.file_type = 2;
        s.too_large = 2;
        assert_eq!(
            s.summary().unwrap(),
            "2 files whose types free accounts can't host, 2 files over the size limit"
        );
        s.under_index = 1;
        assert!(
            s.summary()
                .unwrap()
                .ends_with(", 1 file under index.html, which the server can't delete"),
        );
    }

    #[test]
    fn rejection_only_for_single_action_refusals() {
        let api = |kind| {
            anyhow::Error::from(neocities_client::Error::Api {
                message: "msg".to_owned(),
                kind,
            })
        };
        assert_eq!(
            rejection(&api(ErrorKind::InvalidFileType)),
            Some(Rejection::FileType("msg"))
        );
        assert_eq!(
            rejection(&api(ErrorKind::CannotDeleteIndex)),
            Some(Rejection::IndexDeletion("msg"))
        );
        // Out of space: every later upload would fail too.
        assert!(rejection(&api(ErrorKind::TooLarge)).is_none());
        assert!(rejection(&api(ErrorKind::InvalidAuth)).is_none());
        assert!(rejection(&anyhow::anyhow!("io error")).is_none());
    }

    #[test]
    fn oversize_only_for_uploads_over_the_limit() {
        let sized = |size| Entry {
            info: Some(FileInfo {
                size,
                sha1_sum: "h".to_owned(),
            }),
            ..file("big.bin", "h")
        };
        let limit = MAX_UPLOAD_SIZE;
        assert_eq!(Action::Upload(sized(limit + 1)).oversize(), Some(limit + 1));
        // The server accepts exactly the limit.
        assert_eq!(Action::Upload(sized(limit)).oversize(), None);
        assert_eq!(Action::DeleteRemote(sized(limit + 1)).oversize(), None);
    }
}
