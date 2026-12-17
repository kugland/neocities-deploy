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

use crate::trees::{Entry, EntryKind};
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
use std::path::Path;

/// The file the server never lets a site delete.
const INDEX: &str = "index.html";

/// Deploy local files to the site(s).
pub fn deploy(params: &Params) -> Result<()> {
    let deployed = params.each_site(&params.config()?, "deploy", |name, site, client| {
        deploy_site(params, name, site, client)
    })?;
    if !deployed.is_empty() {
        log::info!("Deployment complete");
    }
    Ok(())
}

/// Deploy a single site, following its [`plan`], and stopping at its first
/// error.
///
/// Steps the plan skips are reported with a warning, and so are files the
/// server rejects for their type (see [`rejected_file_type`]). Neither stops
/// the deploy.
fn deploy_site(params: &Params, name: &str, site: &Site, client: &Client) -> Result<()> {
    log::info!("Deploying site: {name}");
    let local = trees::local_tree(&site.path, !params.no_default_ignores)?;
    let remote = trees::remote_tree(client.list()?)?;
    let mut skipped = Skipped::default();
    // Whether the step before deleted a remote entry. A step that replaces a
    // remote directory comes right after the step that deletes it, which may
    // have failed under `--ignore-errors`.
    let mut deleted = false;
    for step in plan(local, remote) {
        let dir_gone = step.replaces_dir() && deleted;
        deleted = false;
        if let Step::Skip(entry, reason) = &step {
            warn_skipped(entry, reason, dir_gone);
            skipped.count(reason);
            continue;
        }
        log::info!("Action: {step}");
        match step.apply(client, &site.path) {
            Ok(None) => deleted = matches!(step, Step::DeleteRemote(_)),
            Ok(Some(message)) => {
                log::warn!(
                    "Server rejected {:?}: {message}; {}",
                    step.path(),
                    remote_note(dir_gone)
                );
                skipped.file_type += 1;
            }
            Err(e) if params.ignore_errors => log::error!("{e}"),
            Err(e) => return Err(e),
        }
    }
    if let Some(summary) = skipped.summary() {
        log::warn!("Site {name}: not uploaded: {summary}");
    }
    Ok(())
}

/// What became of the remote copy of a file that was not uploaded, given
/// whether the remote directory at its path was deleted.
fn remote_note(dir_gone: bool) -> &'static str {
    if dir_gone {
        "the remote directory at its path had already been deleted"
    } else {
        "its remote copy, if any, was left untouched"
    }
}

/// Log a warning for an entry the plan skips. `dir_gone` tells whether the
/// remote directory at its path was deleted.
fn warn_skipped(entry: &Entry, reason: &SkipReason, dir_gone: bool) {
    let path = &entry.path;
    match reason {
        SkipReason::TooLarge { size, .. } => log::warn!(
            "Skipping {path:?}: it is {}, over the server's {} limit; {}",
            ByteSize(*size).display().si(),
            ByteSize(MAX_UPLOAD_SIZE).display().si(),
            remote_note(dir_gone)
        ),
        SkipReason::UnderIndex => log::warn!(
            "Skipping {path:?}: the site's {INDEX} file is in its way, and the server can't \
             delete it"
        ),
        SkipReason::IndexUndeletable => log::warn!(
            "Not deleting {path:?}: the server never lets a site delete its {INDEX}; it was left \
             in place"
        ),
    }
}

/// If the server rejected an upload because the account can't host the
/// file's type (most likely a free account, or a supporter plan that
/// lapsed), return the server's message.
///
/// Such a rejection concerns that file only. Other errors stop the deploy:
/// files over the size limit are never sent (see [`plan`]), so
/// [`ErrorKind::TooLarge`], for instance, means the site is out of space.
fn rejected_file_type(error: &neocities_client::Error) -> Option<&str> {
    match error {
        neocities_client::Error::Api {
            kind: ErrorKind::InvalidFileType,
            message,
        } => Some(message),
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
    /// Count a step the plan skipped, if it skipped an upload.
    fn count(&mut self, reason: &SkipReason) {
        match reason {
            SkipReason::TooLarge { .. } => self.too_large += 1,
            SkipReason::UnderIndex => self.under_index += 1,
            SkipReason::IndexUndeletable => {}
        }
    }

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
                "{} under {INDEX}, which the server can't delete",
                files(self.under_index)
            ));
        }
        (!parts.is_empty()).then(|| parts.join(", "))
    }
}

/// One step of a deploy [`plan`].
#[derive(Clone, Debug, PartialEq, Display)]
enum Step {
    /// Upload a local file.
    #[display("upload {entry.path}")]
    Upload {
        /// The local file.
        entry: Entry,
        /// Whether the step before deletes the remote directory at the
        /// file's path.
        replaces_dir: bool,
    },
    /// Delete a remote entry.
    #[display("delete remote {0.path}")]
    DeleteRemote(Entry),
    /// Leave an entry as it is, though local and remote differ.
    #[display("skip {0.path}")]
    Skip(Entry, SkipReason),
}

/// Why a [`Step::Skip`] leaves an entry as it is.
#[derive(Clone, Debug, PartialEq)]
enum SkipReason {
    /// The local file is over [`MAX_UPLOAD_SIZE`], so it is not uploaded.
    ///
    /// The server would reject it only after receiving all of it, and with
    /// an error it also uses for a site that is out of space.
    TooLarge {
        /// Size of the file, in bytes.
        size: u64,
        /// Whether the step before deletes the remote directory at the
        /// file's path.
        replaces_dir: bool,
    },
    /// The local file is under a local `index.html` directory, but the
    /// remote `index.html` file, which can't be deleted, is in its way.
    UnderIndex,
    /// The remote entry is the site's `index.html`, which the server never
    /// lets a site delete.
    IndexUndeletable,
}

impl Step {
    /// Path of the entry the step applies to.
    fn path(&self) -> &str {
        match self {
            Step::Upload { entry, .. } | Step::DeleteRemote(entry) | Step::Skip(entry, _) => {
                &entry.path
            }
        }
    }

    /// Whether the step before deletes the remote directory at this step's
    /// path.
    fn replaces_dir(&self) -> bool {
        matches!(
            self,
            Step::Upload {
                replaces_dir: true,
                ..
            } | Step::Skip(
                _,
                SkipReason::TooLarge {
                    replaces_dir: true,
                    ..
                }
            )
        )
    }

    /// Apply the step with the client, reading uploads from the local tree
    /// at `root`.
    ///
    /// If the server rejects the file for its type, the server's message is
    /// returned (see [`rejected_file_type`]). A [`Step::Skip`] does nothing.
    fn apply(&self, client: &Client, root: &Path) -> Result<Option<String>> {
        let result = match self {
            Step::Upload { entry, .. } => {
                let file = fs::read(root.join(&entry.path))?;
                client.upload(&[(&entry.path, &file)])
            }
            Step::DeleteRemote(entry) => client.delete(&[&entry.path]),
            Step::Skip(..) => Ok(()),
        };
        match result {
            Ok(()) => Ok(None),
            Err(e) => match rejected_file_type(&e) {
                Some(message) => Ok(Some(message.to_owned())),
                None => Err(e.into()),
            },
        }
    }
}

/// Compare the local and remote trees, and plan the steps that make the
/// remote tree match the local one.
///
/// Deleting a remote directory deletes everything under it, so the entries
/// under it are not deleted again. A local file that replaces a remote
/// directory is uploaded right after the directory is deleted.
///
/// Some differences are skipped instead (see [`SkipReason`]): files over
/// [`MAX_UPLOAD_SIZE`], and the site's `index.html`, which the server never
/// lets a site delete, along with, if it is a directory locally, the files
/// under it. The remote copies of the skipped files, if any, are left
/// untouched, except for a remote directory at the same path, which is
/// still deleted.
///
/// **Note:** This function assumes that the two trees are sorted by path.
/// Both `local_tree` and `remote_tree` return sorted trees, so this should
/// be a safe assumption.
fn plan(local: Vec<Entry>, remote: Vec<Entry>) -> Vec<Step> {
    // Remote directories already planned for deletion.
    let mut deleted_dirs = HashSet::new();
    // Whether the remote `index.html` stays though the local one is not a
    // file, in which case nothing can be uploaded under `index.html/`.
    let mut index_kept = false;
    let mut steps = Vec::new();
    for pair in local
        .into_iter()
        .merge_join_by(remote, |a, b| a.path.cmp(&b.path))
    {
        let (upload, delete) = match pair {
            // Local is a file, remote has no entry: upload. A local
            // directory needs nothing: its files are uploaded.
            Left(l) => (l.is_file().then_some(l), None),
            // Local has no entry: delete remote.
            Right(r) => (None, Some(r)),
            Both(l, r) => match (l.is_file(), r.is_file()) {
                // Local is a directory, remote is a file: delete remote.
                (false, true) => (None, Some(r)),
                // Local is a file, remote is a directory: delete remote,
                // upload.
                (true, false) => (Some(l), Some(r)),
                // Both are files, but different: upload.
                (true, true) if l.kind != r.kind => (Some(l), None),
                // Otherwise, do nothing.
                _ => (None, None),
            },
        };

        let mut replaces_dir = false;
        if let Some(r) = delete {
            // Entries under a deleted directory are already gone. They don't
            // always come right after it: siblings such as `a-b` and `a.txt`
            // sort between `a` and `a/…`.
            let under_deleted_dir = r
                .path
                .match_indices('/')
                .any(|(i, _)| deleted_dirs.contains(&r.path[..i]));
            if r.path == INDEX {
                index_kept = true;
                steps.push(Step::Skip(r, SkipReason::IndexUndeletable));
            } else if !under_deleted_dir {
                if !r.is_file() {
                    deleted_dirs.insert(r.path.clone());
                    replaces_dir = true;
                }
                steps.push(Step::DeleteRemote(r));
            }
        }

        if let Some(l) = upload {
            let under_index = l
                .path
                .strip_prefix(INDEX)
                .is_some_and(|rest| rest.starts_with('/'));
            steps.push(match l.kind {
                _ if index_kept && under_index => Step::Skip(l, SkipReason::UnderIndex),
                EntryKind::File { size, .. } if size > MAX_UPLOAD_SIZE => {
                    Step::Skip(l, SkipReason::TooLarge { size, replaces_dir })
                }
                _ => Step::Upload {
                    entry: l,
                    replaces_dir,
                },
            });
        }
    }
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sized_file(path: &str, size: u64, sha: &str) -> Entry {
        Entry {
            path: path.to_owned(),
            kind: EntryKind::File {
                size,
                sha1_hash: sha.to_owned(),
            },
        }
    }

    fn file(path: &str, sha: &str) -> Entry {
        sized_file(path, 1, sha)
    }

    fn dir(path: &str) -> Entry {
        Entry {
            path: path.to_owned(),
            kind: EntryKind::Directory,
        }
    }

    fn upload(entry: &Entry) -> Step {
        Step::Upload {
            entry: entry.clone(),
            replaces_dir: false,
        }
    }

    fn delete(entry: &Entry) -> Step {
        Step::DeleteRemote(entry.clone())
    }

    fn skip(entry: &Entry, reason: SkipReason) -> Step {
        Step::Skip(entry.clone(), reason)
    }

    #[test]
    fn plan_local_only_file() {
        let local = vec![file("a.txt", "h1")];
        assert_eq!(plan(local.clone(), vec![]), vec![upload(&local[0])]);
    }

    #[test]
    fn plan_local_only_dir_does_nothing() {
        let local = vec![dir("subdir")];
        assert_eq!(plan(local, vec![]), vec![]);
    }

    #[test]
    fn plan_remote_only_file() {
        let remote = vec![file("a.txt", "h1")];
        assert_eq!(plan(vec![], remote.clone()), vec![delete(&remote[0])]);
    }

    #[test]
    fn plan_remote_only_dir() {
        let remote = vec![dir("subdir")];
        assert_eq!(plan(vec![], remote.clone()), vec![delete(&remote[0])]);
    }

    #[test]
    fn plan_same_file_no_action() {
        let local = vec![file("a.txt", "h1")];
        let remote = vec![file("a.txt", "h1")];
        assert_eq!(plan(local, remote), vec![]);
    }

    #[test]
    fn plan_diff_file_uploads() {
        let local = vec![file("a.txt", "h1")];
        let remote = vec![file("a.txt", "h2")];
        assert_eq!(plan(local.clone(), remote), vec![upload(&local[0])]);
    }

    #[test]
    fn plan_local_file_remote_dir_replaces_it() {
        let local = vec![file("x", "h1")];
        let remote = vec![dir("x")];
        assert_eq!(
            plan(local.clone(), remote.clone()),
            vec![
                delete(&remote[0]),
                Step::Upload {
                    entry: local[0].clone(),
                    replaces_dir: true,
                },
            ]
        );
    }

    #[test]
    fn plan_local_dir_remote_file() {
        let local = vec![dir("x")];
        let remote = vec![file("x", "h1")];
        assert_eq!(plan(local, remote.clone()), vec![delete(&remote[0])]);
    }

    #[test]
    fn plan_dedup_children_of_deleted_dir() {
        let remote = vec![
            dir("subdir"),
            file("subdir/a.txt", "h1"),
            file("subdir/nested/b.txt", "h2"),
        ];
        // Local empty: subdir, subdir/a.txt, subdir/nested/b.txt all marked
        // for deletion, but only the parent delete should remain.
        assert_eq!(plan(vec![], remote.clone()), vec![delete(&remote[0])]);
    }

    #[test]
    fn plan_dedup_only_when_real_child_path() {
        // "foo" then "foobar" — NOT a child, must not be suppressed.
        let remote = vec![dir("foo"), file("foobar", "h1")];
        assert_eq!(
            plan(vec![], remote.clone()),
            vec![delete(&remote[0]), delete(&remote[1])]
        );
    }

    #[test]
    fn plan_dedup_children_sorted_after_a_sibling() {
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
            plan(vec![], remote.clone()),
            vec![delete(&remote[0]), delete(&remote[1]), delete(&remote[2])]
        );
    }

    #[test]
    fn plan_dedup_children_of_dir_replaced_by_local_file() {
        let local = vec![file("x", "h1")];
        let remote = vec![dir("x"), file("x/y", "h2")];
        assert_eq!(
            plan(local.clone(), remote.clone()),
            vec![
                delete(&remote[0]),
                Step::Upload {
                    entry: local[0].clone(),
                    replaces_dir: true,
                },
            ]
        );
    }

    #[test]
    fn plan_mixed() {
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
            delete(&remote[0]), // gone_dir; orphan child suppressed
            upload(&local[1]),  // modified.txt
            upload(&local[2]),  // new.txt
        ];
        assert_eq!(plan(local, remote), expected);
    }

    #[test]
    fn plan_skips_files_over_the_size_limit() {
        let limit = MAX_UPLOAD_SIZE;
        let local = vec![
            sized_file("big.bin", limit + 1, "h1"),
            // The server accepts exactly the limit.
            sized_file("edge.bin", limit, "h2"),
        ];
        // Its remote copy stays, though it is outdated.
        let remote = vec![file("big.bin", "h0")];
        assert_eq!(
            plan(local.clone(), remote),
            vec![
                skip(
                    &local[0],
                    SkipReason::TooLarge {
                        size: limit + 1,
                        replaces_dir: false,
                    }
                ),
                upload(&local[1]),
            ]
        );
    }

    #[test]
    fn plan_still_deletes_a_remote_dir_replaced_by_a_file_over_the_size_limit() {
        let local = vec![sized_file("x", MAX_UPLOAD_SIZE + 1, "h1")];
        let remote = vec![dir("x")];
        assert_eq!(
            plan(local.clone(), remote.clone()),
            vec![
                delete(&remote[0]),
                skip(
                    &local[0],
                    SkipReason::TooLarge {
                        size: MAX_UPLOAD_SIZE + 1,
                        replaces_dir: true,
                    }
                ),
            ]
        );
    }

    #[test]
    fn plan_never_deletes_the_index() {
        let remote = vec![file("index.html", "h1"), file("not_found.html", "h2")];
        assert_eq!(
            plan(vec![], remote.clone()),
            vec![
                skip(&remote[0], SkipReason::IndexUndeletable),
                delete(&remote[1]),
            ]
        );
    }

    #[test]
    fn plan_skips_uploads_under_a_kept_index() {
        let local = vec![
            dir("index.html"),
            file("index.html/a.html", "h1"),
            file("index.html2", "h2"),
            file("zz.html", "h3"),
        ];
        let remote = vec![file("index.html", "h0")];
        assert_eq!(
            plan(local.clone(), remote.clone()),
            vec![
                skip(&remote[0], SkipReason::IndexUndeletable),
                skip(&local[1], SkipReason::UnderIndex),
                upload(&local[2]),
                upload(&local[3]),
            ]
        );
    }

    #[test]
    fn plan_uploads_under_a_local_index_dir_with_no_remote_index() {
        let local = vec![dir("index.html"), file("index.html/a.html", "h1")];
        assert_eq!(plan(local.clone(), vec![]), vec![upload(&local[1])]);
    }

    #[test]
    fn plan_deletes_index_html_files_below_the_root() {
        let remote = vec![dir("sub"), file("sub/index.html", "h1")];
        assert_eq!(plan(vec![], remote.clone()), vec![delete(&remote[0])]);
        let remote = vec![file("sub/index.html", "h1")];
        assert_eq!(plan(vec![], remote.clone()), vec![delete(&remote[0])]);
    }

    #[test]
    fn skipped_summary() {
        let mut s = Skipped::default();
        assert_eq!(s.summary(), None);
        s.count(&SkipReason::IndexUndeletable);
        assert_eq!(s.summary(), None);
        s.file_type = 1;
        assert_eq!(
            s.summary().unwrap(),
            "1 file whose type free accounts can't host"
        );
        s.file_type = 2;
        s.count(&SkipReason::TooLarge {
            size: 0,
            replaces_dir: false,
        });
        s.count(&SkipReason::TooLarge {
            size: 0,
            replaces_dir: true,
        });
        assert_eq!(
            s.summary().unwrap(),
            "2 files whose types free accounts can't host, 2 files over the size limit"
        );
        s.count(&SkipReason::UnderIndex);
        assert!(
            s.summary()
                .unwrap()
                .ends_with(", 1 file under index.html, which the server can't delete"),
        );
    }

    #[test]
    fn rejected_file_type_only_for_invalid_file_type() {
        let api = |kind| neocities_client::Error::Api {
            message: "msg".to_owned(),
            kind,
        };
        assert_eq!(
            rejected_file_type(&api(ErrorKind::InvalidFileType)),
            Some("msg")
        );
        // Out of space: every later upload would fail too.
        assert_eq!(rejected_file_type(&api(ErrorKind::TooLarge)), None);
        assert_eq!(rejected_file_type(&api(ErrorKind::InvalidAuth)), None);
        let status = neocities_client::Error::Status { code: 500 };
        assert_eq!(rejected_file_type(&status), None);
    }
}
