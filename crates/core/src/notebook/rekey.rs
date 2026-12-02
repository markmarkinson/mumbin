//! A new passphrase brings a new master key (decision E-055): everything the vault sealed is
//! sealed again, so that the old passphrase opens nothing of the notebook as it is afterwards.
//!
//! Nothing of the notebook is touched until every new file is written. They are made in the hidden
//! folder `.mumbin-rekey`; then the list `commit.json` is written there, and only then do the new
//! files take the places of the old ones. A change that is cut short before the list exists is
//! thrown away. One that is cut short after it is finished the next time the notebook is used.
//!
//! Pages with a password of their own and their files are not the vault's and stay as they are.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use super::files::{is_link, linked_path_error, read_if_exists};
use super::pages::parse_page;
use super::{
    CONFIG_FILE, MAX_PAGE_BYTES, Notebook, NotebookError, PAGE_EXTENSION, SEALED_SUFFIX, is_hidden,
    is_page_file, read_bounded, read_dir_if_exists, write_atomically, write_new_atomically,
};
use crate::crypto::names::{DIR_NAME_FILE, LayoutKeys, MAX_NAME, NameKind, named_file_overhead};
use crate::crypto::{
    FILE_MAGIC3, FILE_OVERHEAD, KdfParams, MAX_SEALED, VAULT_BACKUP, VAULT_FILE, Vault, WRAP_OPEN,
    write_vault_file,
};

/// Where the new files wait until all of them are written.
const REKEY_FOLDER: &str = ".mumbin-rekey";
const STAGED: &str = "new";
const COMMIT: &str = "commit.json";
const MAX_COMMIT: u64 = 16 * 1024 * 1024;

/// What a change of the passphrase did.
#[derive(Debug)]
pub struct KeyChange {
    /// The open vault with the new master key.
    pub vault: Vault,
    /// Files that could not be sealed again (damaged, or not of this vault) and stay as they were.
    pub skipped: Vec<String>,
}

/// A file as it was when it was read: its size and the time it was changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Seen {
    size: u64,
    modified: u64,
}

/// A staged file that takes its place at `path`; `was` is the file it replaces.
#[derive(Debug, Serialize, Deserialize)]
struct Replace {
    path: String,
    was: Option<Seen>,
}

/// A file under its old name that goes away.
#[derive(Debug, Serialize, Deserialize)]
struct Remove {
    path: String,
    was: Seen,
}

/// What is left to do once every new file is written. Paths are relative, with `/`.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Commit {
    replace: Vec<Replace>,
    remove: Vec<Remove>,
}

fn seen(path: &Path) -> Option<Seen> {
    let metadata = fs::symlink_metadata(path).ok()?;
    let modified = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .and_then(|age| u64::try_from(age.as_nanos()).ok())
        .unwrap_or(0);
    Some(Seen {
        size: metadata.len(),
        modified,
    })
}

fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_owned()
    } else {
        format!("{folder}/{name}")
    }
}

/// A path of the commit list, which comes from disk: plain names below the notebook folder only.
fn inside(folder: &Path, relative: &str) -> Result<PathBuf, NotebookError> {
    let mut path = folder.to_owned();
    for (position, part) in relative.split('/').enumerate() {
        let usable = !part.is_empty()
            && part != "."
            && part != ".."
            && !part.contains(['\\', ':', '\0'])
            && !(position == 0 && part.eq_ignore_ascii_case(REKEY_FOLDER));
        if !usable {
            return Err(NotebookError::invalid(
                "the list of the passphrase change is damaged",
            ));
        }
        path.push(part);
    }
    Ok(path)
}

/// `text` with every wrapped secret that opens with `old` wrapped again with `new`. What does not
/// open stays as it is.
fn rewrap(text: &str, old: &Vault, new: &Vault) -> Result<String, NotebookError> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(WRAP_OPEN) {
        let after = &rest[start + WRAP_OPEN.len()..];
        let Some(end) = after.find("}}") else { break };
        if let Ok(secret) = old.unwrap_secret(&after[..end]) {
            out.push_str(&rest[..start]);
            out.push_str(&new.wrap_secret(&secret)?);
            rest = &after[end + 2..];
        } else {
            out.push_str(&rest[..start + WRAP_OPEN.len()]);
            rest = after;
        }
    }
    out.push_str(rest);
    Ok(out)
}

/// One change at work: reads the notebook and writes the new files into the staging folder.
struct Job<'a> {
    notebook: &'a Notebook,
    old: Vault,
    new: &'a Vault,
    staged: PathBuf,
    commit: Commit,
    skipped: Vec<String>,
}

impl Job<'_> {
    /// Stages the new content of a file: in the same place, or under a new name.
    fn put(
        &mut self,
        from: &str,
        to: String,
        was: Seen,
        bytes: &[u8],
    ) -> Result<(), NotebookError> {
        let target = self.staged.join(&to);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        write_new_atomically(&target, bytes)?;
        if from == to {
            self.commit.replace.push(Replace {
                path: to,
                was: Some(was),
            });
        } else {
            self.commit.replace.push(Replace {
                path: to,
                was: None,
            });
            self.commit.remove.push(Remove {
                path: from.to_owned(),
                was,
            });
        }
        Ok(())
    }

    /// The entries of a folder that belong to the notebook: nothing hidden, no links.
    fn entries(&self, folder: &Path) -> Result<Vec<(String, PathBuf, bool)>, NotebookError> {
        self.notebook.check_path(folder)?;
        let mut found = Vec::new();
        let Some(entries) = read_dir_if_exists(folder)? else {
            return Ok(found);
        };
        for entry in entries {
            let entry = entry?;
            let path = entry.path();
            let metadata = fs::symlink_metadata(&path)?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if !is_hidden(&name) && !is_link(&metadata) {
                found.push((name, path, metadata.is_dir()));
            }
        }
        found.sort();
        Ok(found)
    }

    /// A notebook with plain names: only the contents change.
    fn plain(&mut self, folder: &Path, relative: &str) -> Result<(), NotebookError> {
        for (name, path, is_dir) in self.entries(folder)? {
            let here = join(relative, &name);
            if is_dir {
                self.plain(&path, &here)?;
                continue;
            }
            let Some(was) = seen(&path) else { continue };
            let lower = name.to_lowercase();
            if lower.ends_with(SEALED_SUFFIX) {
                let bytes = read_bounded(&path, MAX_SEALED as u64 + FILE_OVERHEAD)?;
                if bytes.starts_with(FILE_MAGIC3) {
                    continue; // belongs to a page with its own password
                }
                match self.old.open_file(&bytes) {
                    Ok(content) => {
                        let sealed = self.new.seal_file(&content)?;
                        self.put(&here, here.clone(), was, &sealed)?;
                    }
                    Err(_) => self.skipped.push(here),
                }
            } else if lower.ends_with(PAGE_EXTENSION) && is_page_file(&path) {
                self.plain_page(&path, &here, was)?;
            }
        }
        Ok(())
    }

    fn plain_page(&mut self, path: &Path, here: &str, was: Seen) -> Result<(), NotebookError> {
        let bytes = read_bounded(path, MAX_PAGE_BYTES)?;
        let Ok(mut page) = parse_page(path, &bytes) else {
            self.skipped.push(here.to_owned());
            return Ok(());
        };
        if page.is_own_password() {
            return Ok(());
        }
        if !page.is_encrypted() {
            // Only the wrapped secrets change; every other byte of the file stays.
            let text = String::from_utf8_lossy(&bytes);
            let changed = rewrap(&text, &self.old, self.new)?;
            if changed != text {
                self.put(here, here.to_owned(), was, changed.as_bytes())?;
            }
            return Ok(());
        }
        match self.old.open_text(&page.body) {
            Ok(text) => {
                page.body = self.new.seal_text(&rewrap(&text, &self.old, self.new)?)?;
                let bytes = page.serialise(self.notebook.end_of_line());
                self.put(here, here.to_owned(), was, bytes.as_bytes())?;
            }
            Err(_) => self.skipped.push(here.to_owned()),
        }
        Ok(())
    }

    /// A notebook that hides its file names: every name on disk is made with the key, so every
    /// folder and file moves. What the old key does not know was never listed and stays.
    fn sealed(
        &mut self,
        folder: &Path,
        from: &str,
        to: &str,
        keys: &(LayoutKeys, LayoutKeys),
    ) -> Result<(), NotebookError> {
        let (old_keys, new_keys) = keys;
        for (name, path, is_dir) in self.entries(folder)? {
            let here = join(from, &name);
            if is_dir {
                let name_file = path.join(DIR_NAME_FILE);
                let real = read_if_exists(&name_file, 1024)?
                    .and_then(|block| old_keys.open_name(NameKind::Dir, &block))
                    .filter(|real| old_keys.token(NameKind::Dir, real) == name);
                let (Some(real), Some(was)) = (real, seen(&name_file)) else {
                    self.skipped.push(here);
                    continue;
                };
                let new_here = join(to, &new_keys.token(NameKind::Dir, &real));
                let block = new_keys.seal_name(NameKind::Dir, &real)?;
                self.put(
                    &join(&here, DIR_NAME_FILE),
                    join(&new_here, DIR_NAME_FILE),
                    was,
                    &block,
                )?;
                self.sealed(&path, &here, &new_here, keys)?;
                continue;
            }
            if name == CONFIG_FILE {
                continue;
            }
            let Some(was) = seen(&path) else { continue };
            if let Some(stem) = name.strip_suffix(PAGE_EXTENSION) {
                let bytes = read_bounded(&path, MAX_PAGE_BYTES)?;
                let opened = parse_page(&path, &bytes).ok().and_then(|page| {
                    let (real, text) = self.old.open_named_text(&page.body).ok()?;
                    (old_keys.token(NameKind::Page, &real) == stem).then_some((page, real, text))
                });
                let Some((mut page, real, text)) = opened else {
                    self.skipped.push(here);
                    continue;
                };
                let text = rewrap(&text, &self.old, self.new)?;
                page.body = self.new.seal_named_text(&real, &text)?;
                let token = new_keys.token(NameKind::Page, &real);
                let new_here = join(to, &format!("{token}{PAGE_EXTENSION}"));
                let bytes = page.serialise(self.notebook.end_of_line());
                self.put(&here, new_here, was, bytes.as_bytes())?;
            } else if let Some(stem) = name.strip_suffix(SEALED_SUFFIX) {
                let limit = MAX_SEALED as u64 + named_file_overhead(MAX_NAME);
                let bytes = read_bounded(&path, limit)?;
                let opened = self
                    .old
                    .open_named_file(&bytes)
                    .ok()
                    .filter(|(real, _)| old_keys.token(NameKind::File, real) == stem);
                let Some((real, content)) = opened else {
                    self.skipped.push(here);
                    continue;
                };
                let token = new_keys.token(NameKind::File, &real);
                let new_here = join(to, &format!("{token}{SEALED_SUFFIX}"));
                let sealed = self.new.seal_named_file(&real, &content)?;
                self.put(&here, new_here, was, &sealed)?;
            } else {
                self.skipped.push(here);
            }
        }
        Ok(())
    }
}

impl Notebook {
    /// A change of the passphrase was written down but is not finished.
    pub fn key_change_pending(&self) -> bool {
        fs::symlink_metadata(self.folder.join(REKEY_FOLDER)).is_ok()
    }

    /// Changes the passphrase and with it the master key: everything the vault sealed is sealed
    /// again. The old passphrase must be right. When this fails and
    /// [`Notebook::key_change_pending`] is false, nothing was changed; when it is true, the new
    /// passphrase counts once [`Notebook::finish_key_change`] has succeeded.
    pub fn change_passphrase(
        &self,
        old_passphrase: &str,
        new_passphrase: &str,
        params: KdfParams,
    ) -> Result<KeyChange, NotebookError> {
        let change = self.prepare_key_change(old_passphrase, new_passphrase, params)?;
        self.finish_key_change()?;
        self.attach_vault(&change.vault);
        Ok(change)
    }

    /// The first half of [`Notebook::change_passphrase`]: writes every new file and the list of
    /// what is to be done with them, and changes nothing else.
    pub fn prepare_key_change(
        &self,
        old_passphrase: &str,
        new_passphrase: &str,
        params: KdfParams,
    ) -> Result<KeyChange, NotebookError> {
        // Opens the vault (and finishes a change that was cut short).
        let old = self.unlock_vault(old_passphrase)?;
        let sealed_names = self.is_sealed();
        let new = old.successor()?;
        let mut file = new.wrap(new_passphrase, params)?;
        file.sealed_names = sealed_names;

        let staging = self.folder.join(REKEY_FOLDER);
        self.check_path(&staging)?;
        fs::create_dir(&staging)?;
        let mut job = Job {
            notebook: self,
            old,
            new: &new,
            staged: staging.join(STAGED),
            commit: Commit::default(),
            skipped: Vec::new(),
        };
        let written = self.stage(&mut job, sealed_names, &file, &staging);
        let skipped = std::mem::take(&mut job.skipped);
        drop(job);
        if let Err(error) = written {
            // Nothing of the notebook was touched; what was made for it goes.
            let _ = fs::remove_dir_all(&staging);
            return Err(error);
        }
        Ok(KeyChange {
            vault: new,
            skipped,
        })
    }

    fn stage(
        &self,
        job: &mut Job<'_>,
        sealed_names: bool,
        file: &crate::crypto::VaultFile,
        staging: &Path,
    ) -> Result<(), NotebookError> {
        fs::create_dir(&job.staged)?;
        if sealed_names {
            let keys = (job.old.layout_keys(), job.new.layout_keys());
            job.sealed(&self.folder, "", "", &keys)?;
        } else {
            job.plain(&self.folder, "")?;
        }
        // The vault file takes its place last.
        write_vault_file(&job.staged, file)?;
        for name in [VAULT_BACKUP, VAULT_FILE] {
            job.commit.replace.push(Replace {
                path: name.to_owned(),
                was: seen(&self.folder.join(name)),
            });
        }
        // Another program may have written in the meantime: then this change is worth nothing.
        let unchanged = job
            .commit
            .replace
            .iter()
            .filter_map(|entry| entry.was.map(|was| (&entry.path, was)))
            .chain(
                job.commit
                    .remove
                    .iter()
                    .map(|entry| (&entry.path, entry.was)),
            )
            .all(|(path, was)| seen(&self.folder.join(path)) == Some(was));
        if !unchanged {
            return Err(NotebookError::Conflict);
        }
        let list = serde_json::to_vec(&job.commit).map_err(io::Error::other)?;
        write_atomically(&staging.join(COMMIT), &list)?;
        Ok(())
    }

    /// Finishes a change of the passphrase that was written down: the new files take their places.
    /// Without a list the staging folder is only cleared away. True when files were moved.
    /// Repeating this after any interruption leads to the same result.
    pub fn finish_key_change(&self) -> Result<bool, NotebookError> {
        let staging = self.folder.join(REKEY_FOLDER);
        match fs::symlink_metadata(&staging) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(error.into()),
            Ok(metadata) if !metadata.is_dir() || is_link(&metadata) => {
                return Err(linked_path_error(&staging));
            }
            Ok(_) => {}
        }
        let Some(list) = read_if_exists(&staging.join(COMMIT), MAX_COMMIT)? else {
            fs::remove_dir_all(&staging)?;
            return Ok(false);
        };
        let commit: Commit = serde_json::from_slice(&list)
            .map_err(|_| NotebookError::invalid("the list of the passphrase change is damaged"))?;
        let staged = staging.join(STAGED);
        for entry in &commit.replace {
            let target = inside(&self.folder, &entry.path)?;
            let source = staged.join(&entry.path);
            if fs::symlink_metadata(&source).is_err() {
                continue; // done before the interruption
            }
            self.check_path(&source)?;
            let _parents = self.guard_parent(&target, true)?;
            self.check_path(&target)?;
            // A file another program changed since it was read keeps that version.
            let now = seen(&target);
            if now.is_some() && entry.was.is_some() && now != entry.was {
                continue;
            }
            fs::rename(&source, &target)?;
        }
        for entry in &commit.remove {
            let target = inside(&self.folder, &entry.path)?;
            self.check_path(&target)?;
            if seen(&target) == Some(entry.was) {
                fs::remove_file(&target)?;
            }
            self.remove_empty_folders(target.parent());
        }
        fs::remove_dir_all(&staging)?;
        Ok(true)
    }
}
