//! A copy of one page next to it, with the files that belong to it (decision E-056).
//!
//! Sub-pages are not copied. In a notebook with plain names the files are copied byte for byte,
//! so an encrypted page stays encrypted under the same key and password, open or not. A notebook
//! that hides its file names binds every file to its name: there the copy is sealed anew, which
//! needs the open vault.

use std::fs;
use std::io;
use std::path::PathBuf;

use super::attachments::plain_attachment;
use super::store::name_taken;
use crate::crypto::Keys;
use crate::notebook::{
    SaveMode, copy_new_atomically, open_regular, read_dir_if_exists, sealed_variant,
    write_new_atomically,
};
use crate::{Expect, Notebook, NotebookError, PageName};

/// How many copies of one page can lie next to each other.
const MAX_COPIES: u32 = 999;

impl Notebook {
    /// Copies the page and its files to `<name> <word>` (then `<name> <word> 2` and so on) next
    /// to it and returns that name. Nothing that exists is overwritten.
    pub fn copy_page<'k>(
        &self,
        from: &PageName,
        word: &str,
        keys: impl Into<Keys<'k>>,
    ) -> Result<PageName, NotebookError> {
        let keys = keys.into();
        let page = self.read_raw(from)?;
        let files = self.attachments(from)?;
        if page.is_none() && files.is_empty() {
            return Err(NotebookError::not_found("there is nothing to copy"));
        }
        let to = self.free_copy_name(from, word)?;
        // The files this copy made, to take them away again if it cannot be completed.
        let mut made = Vec::new();
        let copied = if self.is_sealed() {
            self.copy_sealed(from, &to, keys, &mut made)
        } else {
            self.copy_plain(from, &to, page.map(|(_, bytes)| bytes), &mut made)
        };
        if let Err(error) = copied {
            for path in &made {
                let _ = fs::remove_file(path);
                self.remove_empty_folders(path.parent());
            }
            return Err(error);
        }
        Ok(to)
    }

    /// The first name for a copy that neither a page nor a folder has.
    fn free_copy_name(&self, from: &PageName, word: &str) -> Result<PageName, NotebookError> {
        for number in 1..=MAX_COPIES {
            let part = if number == 1 {
                format!("{} {word}", from.basename())
            } else {
                format!("{} {word} {number}", from.basename())
            };
            let candidate = from.parent().child(&part)?;
            if !name_taken(&self.page_file(&candidate))
                && !name_taken(&self.page_folder(&candidate))
            {
                return Ok(candidate);
            }
        }
        Err(NotebookError::invalid("too many copies of this page"))
    }

    fn copy_plain(
        &self,
        from: &PageName,
        to: &PageName,
        page: Option<Vec<u8>>,
        made: &mut Vec<PathBuf>,
    ) -> Result<(), NotebookError> {
        let source = self.page_folder(from);
        self.check_path(&source)?;
        if let Some(entries) = read_dir_if_exists(&source)? {
            for file in entries
                .flatten()
                .filter_map(|entry| plain_attachment(&entry))
            {
                let target = self.page_folder(to).join(&file.file_name);
                let _parents = self.guard_parent(&target, true)?;
                self.check_path(&target)?;
                copy_new_atomically(&target, &mut open_regular(&file.path)?)?;
                made.push(target);
            }
        }
        // The page comes last: until it is there, the copy is not a page.
        if let Some(bytes) = page {
            let target = self.page_file(to);
            let _parents = self.guard_parent(&target, true)?;
            self.check_path(&target)?;
            write_new_atomically(&target, &bytes)?;
            made.push(target);
        }
        Ok(())
    }

    fn copy_sealed(
        &self,
        from: &PageName,
        to: &PageName,
        keys: Keys<'_>,
        made: &mut Vec<PathBuf>,
    ) -> Result<(), NotebookError> {
        let vault = keys.vault.ok_or(NotebookError::Locked)?;
        for file in self.attachments(from)? {
            let content = self.read_attachment(&self.attachment_base(from, &file.name), keys)?;
            let stored = self.attach_bytes_sealed(to, &file.name, &content, vault)?;
            made.push(sealed_variant(&self.attachment_base(to, &stored)));
        }
        if let Some(loaded) = self.read_page_with(from, keys)? {
            self.save_page_with(to, &loaded.body, Expect::Missing, keys, SaveMode::Keep)?;
        } else if made.is_empty() {
            return Err(io::Error::other("the page could not be read").into());
        }
        Ok(())
    }
}
