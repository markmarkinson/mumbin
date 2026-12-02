//! A new passphrase brings a new master key (decision E-055): everything the vault sealed is
//! sealed again, the old passphrase and the old vault file open nothing of it, and a change that
//! is cut short loses nothing.

#![allow(clippy::too_many_lines)] // scenarios read top to bottom

use std::fs;
use std::path::Path;

use mumbin_core::crypto::{CryptoError, KdfParams, VAULT_BACKUP, VAULT_FILE, Vault, WRAP_OPEN};
use mumbin_core::crypto::{VaultFile, read_vault_file};
use mumbin_core::notebook::{Expect, Notebook, NotebookError};

mod common;
use common::{
    FAST, new_sealed_notebook, new_vault_notebook, on_disk, page, page_names, read_body,
    save_encrypted, save_keeping, walk,
};

const NEW: &str = "ein ganz anderer langer Satz";

/// The payload of the first wrapped secret in `text`.
fn payload(text: &str) -> String {
    let start = text.find(WRAP_OPEN).unwrap() + WRAP_OPEN.len();
    let end = start + text[start..].find("}}").unwrap();
    text[start..end].to_owned()
}

/// Every file of the notebook with its bytes.
fn snapshot(folder: &Path) -> Vec<(String, Vec<u8>)> {
    walk(folder)
        .into_iter()
        .filter(|relative| folder.join(relative).is_file())
        .map(|relative| {
            let bytes = fs::read(folder.join(&relative)).unwrap();
            (relative, bytes)
        })
        .collect()
}

fn vault_file(notebook: &Notebook) -> VaultFile {
    read_vault_file(notebook.folder()).unwrap().unwrap()
}

#[test]
fn everything_the_vault_sealed_gets_the_new_key() {
    let (_dir, notebook, vault) = new_vault_notebook();
    let secret = vault.wrap_secret("Kaktus 7").unwrap();
    save_encrypted(
        &notebook,
        &vault,
        "Geheim",
        &format!("Konto 4711 {secret}\n"),
    );
    notebook
        .save_page(
            &page("Offen"),
            &format!("Router: {secret}\n"),
            Expect::Missing,
        )
        .unwrap();
    notebook
        .save_page(&page("Klar"), "nichts Geheimes\n", Expect::Missing)
        .unwrap();
    let stored = notebook
        .attach_bytes_sealed(&page("Geheim"), "bild.bin", &[1, 2, 3], &vault)
        .unwrap();
    // A page with a password of its own, with a wrapped secret inside.
    notebook
        .save_page(
            &page("Eigen"),
            &format!("meins {secret}\n"),
            Expect::Missing,
        )
        .unwrap();
    let own = notebook
        .protect_page(&page("Eigen"), "Seitenpasswort", FAST)
        .unwrap()
        .key;
    let own_file = on_disk(&notebook, "Eigen");
    let clear_file = on_disk(&notebook, "Klar");
    let old_page = on_disk(&notebook, "Geheim");
    let old_vault_file = vault_file(&notebook);
    let attachment = notebook.page_folder(&page("Geheim")).join(&stored);
    let old_attachment = fs::read(attachment.with_extension("bin.swenc")).unwrap();

    let change = notebook.change_passphrase("pw", NEW, FAST).unwrap();
    assert!(change.skipped.is_empty(), "{:?}", change.skipped);
    assert!(!notebook.key_change_pending());

    // The new passphrase opens a vault that reads everything.
    assert!(matches!(
        notebook.unlock_vault("pw"),
        Err(NotebookError::Crypto(CryptoError::WrongPassphrase))
    ));
    let new = notebook.unlock_vault(NEW).unwrap();
    let body = read_body(&notebook, &new, "Geheim").unwrap();
    assert!(body.starts_with("Konto 4711 "), "{body}");
    assert_eq!(
        new.unwrap_secret(&payload(&body)).unwrap().as_str(),
        "Kaktus 7"
    );
    assert_eq!(
        notebook.read_attachment(&attachment, &new).unwrap(),
        [1, 2, 3]
    );

    // The old vault file with the old passphrase opens nothing of what is there now.
    let old = Vault::unlock(&old_vault_file, "pw").unwrap();
    let now = on_disk(&notebook, "Geheim");
    assert_ne!(now, old_page);
    assert!(old.open_text(&now[now.find("SWENC1").unwrap()..]).is_err());
    let now_attachment = fs::read(attachment.with_extension("bin.swenc")).unwrap();
    assert_ne!(now_attachment, old_attachment);
    assert!(old.open_file(&now_attachment).is_err());
    let open_page = on_disk(&notebook, "Offen");
    assert!(open_page.contains("Router: {{wrap:"), "{open_page}");
    assert!(old.unwrap_secret(&payload(&open_page)).is_err());
    assert_eq!(
        new.unwrap_secret(&payload(&open_page)).unwrap().as_str(),
        "Kaktus 7"
    );

    // What was not the vault's to change is byte for byte as before, and its secret still opens.
    assert_eq!(on_disk(&notebook, "Eigen"), own_file);
    assert_eq!(on_disk(&notebook, "Klar"), clear_file);
    let inside = own
        .open_text(&own_file[own_file.find("SWENC3").unwrap()..])
        .unwrap();
    assert_eq!(
        new.unwrap_secret(&payload(&inside)).unwrap().as_str(),
        "Kaktus 7"
    );
    // Copies from before, put back by hand, still open with the present vault.
    assert!(
        new.open_text(&old_page[old_page.find("SWENC1").unwrap()..])
            .is_ok()
    );
    assert!(new.open_file(&old_attachment).is_ok());

    // And once more: the key of two changes ago is remembered too.
    let change = notebook
        .change_passphrase(NEW, "noch ein dritter Satz", FAST)
        .unwrap();
    assert!(change.skipped.is_empty());
    assert!(change.vault.open_file(&old_attachment).is_ok());
    assert!(change.vault.unwrap_secret(&payload(&inside)).is_ok());
    assert_eq!(vault_file(&notebook).retired_keys.len(), 2);
}

#[test]
fn the_list_of_earlier_keys_stays_short() {
    let (_dir, notebook, _) = new_vault_notebook();
    let mut passphrase = "pw".to_owned();
    for round in 0..20 {
        let next = format!("Satz Nummer {round}");
        notebook
            .change_passphrase(&passphrase, &next, FAST)
            .unwrap();
        passphrase = next;
    }
    assert_eq!(vault_file(&notebook).retired_keys.len(), 16);
    notebook.unlock_vault(&passphrase).unwrap();
}

#[test]
fn a_wrong_passphrase_or_a_damaged_page_changes_nothing_else() {
    let (_dir, notebook, vault) = new_vault_notebook();
    save_encrypted(&notebook, &vault, "Gut", "gut\n");
    save_encrypted(&notebook, &vault, "Kaputt", "kaputt\n");
    let path = notebook.page_file(&page("Kaputt"));
    let mut text = fs::read_to_string(&path).unwrap();
    let at = text.find("SWENC1").unwrap() + 20;
    let flipped = if text.as_bytes()[at] == b'A' {
        "B"
    } else {
        "A"
    };
    text.replace_range(at..=at, flipped);
    fs::write(&path, &text).unwrap();

    let before = snapshot(notebook.folder());
    assert!(matches!(
        notebook.change_passphrase("falsch", NEW, FAST),
        Err(NotebookError::Crypto(CryptoError::WrongPassphrase))
    ));
    assert_eq!(snapshot(notebook.folder()), before);

    // The damaged page is named and stays; everything else gets the new key.
    let change = notebook.change_passphrase("pw", NEW, FAST).unwrap();
    assert_eq!(change.skipped, ["Kaputt.txt"]);
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
    assert_eq!(read_body(&notebook, &change.vault, "Gut").unwrap(), "gut\n");
}

#[test]
fn a_notebook_with_hidden_names_gets_new_names_for_everything() {
    let (dir, notebook, vault) = new_sealed_notebook("Geheimbuch", "pw");
    let secret = vault.wrap_secret("Kaktus 7").unwrap();
    save_keeping(&notebook, &vault, "Projekte:Garten:Beet", "Tomaten\n");
    save_keeping(
        &notebook,
        &vault,
        "Projekte",
        &format!("Übersicht {secret}\n"),
    );
    notebook
        .attach_bytes_sealed(
            &page("Projekte:Garten:Beet"),
            "Skizze ä.png",
            &[1, 254],
            &vault,
        )
        .unwrap();
    notebook
        .attach_bytes_sealed(&page("Nur:Anhang"), "a.txt", b"eine Datei", &vault)
        .unwrap();
    let names_before = page_names(&notebook);
    let old_vault_file = vault_file(&notebook);
    let tokens = |folder: &Path| -> Vec<String> {
        walk(folder)
            .into_iter()
            .filter(|path| {
                let name = path.rsplit('/').next().unwrap();
                name.len() >= 26 && !name.starts_with('.')
            })
            .collect()
    };
    let before = tokens(dir.path());

    let change = notebook.change_passphrase("pw", NEW, FAST).unwrap();
    assert!(change.skipped.is_empty(), "{:?}", change.skipped);
    let after = tokens(dir.path());
    assert_eq!(after.len(), before.len(), "{before:?}\n{after:?}");
    assert!(
        after.iter().all(|name| !before.contains(name)),
        "an old name is left: {before:?}\n{after:?}"
    );
    assert!(!notebook.key_change_pending());

    let again = Notebook::open(dir.path()).unwrap();
    assert!(again.is_sealed());
    let new = again.unlock_vault(NEW).unwrap();
    assert_eq!(page_names(&again), names_before);
    assert_eq!(
        read_body(&again, &new, "Projekte:Garten:Beet").unwrap(),
        "Tomaten\n"
    );
    let overview = read_body(&again, &new, "Projekte").unwrap();
    assert_eq!(
        new.unwrap_secret(&payload(&overview)).unwrap().as_str(),
        "Kaktus 7"
    );
    for (name, file, content) in [
        ("Projekte:Garten:Beet", "Skizze ä.png", &[1_u8, 254][..]),
        ("Nur:Anhang", "a.txt", &b"eine Datei"[..]),
    ] {
        let path = again.attachment_base(&page(name), file);
        assert_eq!(again.read_attachment(&path, &new).unwrap(), content);
    }
    // The old key cannot even list the names any more.
    let old = Vault::unlock(&old_vault_file, "pw").unwrap();
    let stranger = Notebook::open(dir.path()).unwrap();
    stranger.attach_vault(&old);
    assert!(page_names(&stranger).is_empty());
}

#[test]
fn a_change_cut_short_before_the_list_is_thrown_away() {
    let (_dir, notebook, vault) = new_vault_notebook();
    save_encrypted(&notebook, &vault, "Geheim", "bleibt\n");
    let before = snapshot(notebook.folder());
    drop(notebook.prepare_key_change("pw", NEW, FAST).unwrap());
    // As if the program had stopped before the list was written.
    fs::remove_file(notebook.folder().join(".mumbin-rekey/commit.json")).unwrap();
    assert!(notebook.key_change_pending());
    let vault = notebook.unlock_vault("pw").unwrap();
    assert!(!notebook.key_change_pending());
    assert_eq!(snapshot(notebook.folder()), before);
    assert_eq!(read_body(&notebook, &vault, "Geheim").unwrap(), "bleibt\n");
}

#[test]
fn a_change_cut_short_anywhere_after_the_list_is_finished() {
    for sealed in [false, true] {
        // Stop after 0, 1, 2 … files have taken their place.
        for moved in 0..6 {
            let (_dir, notebook, vault) = if sealed {
                new_sealed_notebook("Geheimbuch", "pw")
            } else {
                new_vault_notebook()
            };
            for name in ["Eins", "Zwei:Unter"] {
                if sealed {
                    save_keeping(&notebook, &vault, name, name);
                } else {
                    save_encrypted(&notebook, &vault, name, name);
                }
            }
            drop(notebook.prepare_key_change("pw", NEW, FAST).unwrap());
            let staging = notebook.folder().join(".mumbin-rekey/new");
            for relative in walk(&staging)
                .into_iter()
                .filter(|relative| staging.join(relative).is_file())
                .take(moved)
            {
                let target = notebook.folder().join(&relative);
                fs::create_dir_all(target.parent().unwrap()).unwrap();
                fs::rename(staging.join(&relative), target).unwrap();
            }
            let reopened = Notebook::open(notebook.folder()).unwrap();
            let new = reopened.unlock_vault(NEW).unwrap();
            assert!(!reopened.key_change_pending());
            for name in ["Eins", "Zwei:Unter"] {
                assert_eq!(
                    read_body(&reopened, &new, name).unwrap().trim_end(),
                    name,
                    "sealed {sealed}, after {moved} files"
                );
            }
            assert!(reopened.unlock_vault("pw").is_err());
        }
    }
}

#[test]
fn a_page_changed_by_another_program_during_the_change_keeps_its_text() {
    let (_dir, notebook, _) = new_vault_notebook();
    notebook
        .save_page(&page("Offen"), "x\n", Expect::Missing)
        .unwrap();
    let vault = notebook.unlock_vault("pw").unwrap();
    let secret = vault.wrap_secret("Kaktus").unwrap();
    notebook
        .save_page(&page("Offen"), &format!("{secret}\n"), Expect::Anything)
        .unwrap();
    drop(notebook.prepare_key_change("pw", NEW, FAST).unwrap());
    let path = notebook.page_file(&page("Offen"));
    let edited = format!(
        "{}nachtraeglich geschrieben\r\n",
        on_disk(&notebook, "Offen")
    );
    fs::write(&path, &edited).unwrap();
    notebook.finish_key_change().unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), edited);
    // Its secret is still the old one, which the new vault remembers.
    let new = notebook.unlock_vault(NEW).unwrap();
    assert!(new.unwrap_secret(&payload(&edited)).is_ok());
}

#[test]
fn a_planted_list_cannot_write_outside_the_notebook() {
    let (dir, notebook, _) = new_vault_notebook();
    let outside = dir
        .path()
        .parent()
        .unwrap()
        .join(format!("mumbin-outside-{}", std::process::id()));
    fs::write(&outside, b"unberuehrt").unwrap();
    let name = outside.file_name().unwrap().to_str().unwrap();
    let staging = notebook.folder().join(".mumbin-rekey");
    for bad in [
        format!("../{name}"),
        outside.to_string_lossy().replace('\\', "/"),
        format!("a/../../{name}"),
        ".mumbin-rekey/x".to_owned(),
    ] {
        fs::create_dir_all(staging.join("new")).unwrap();
        let list = serde_json::json!({
            "replace": [],
            "remove": [{ "path": bad, "was": { "size": 10, "modified": 0 } }],
        });
        fs::write(staging.join("commit.json"), list.to_string()).unwrap();
        assert!(notebook.finish_key_change().is_err(), "{bad}");
        assert_eq!(fs::read(&outside).unwrap(), b"unberuehrt");
        fs::remove_dir_all(&staging).unwrap();
    }
    fs::remove_file(&outside).unwrap();
    for file in [VAULT_FILE, VAULT_BACKUP] {
        assert!(notebook.folder().join(file).is_file());
    }
}

#[test]
fn the_change_takes_the_present_settings_for_the_passphrase() {
    let (_dir, notebook, _) = new_vault_notebook();
    let stronger = KdfParams {
        iterations: 2,
        ..FAST
    };
    notebook.change_passphrase("pw", NEW, stronger).unwrap();
    assert_eq!(vault_file(&notebook).params, stronger);
    assert_eq!(KdfParams::default().memory_kib, 128 * 1024);
}
