//! A copy of a page and its files (decision E-056).

use std::fs;

use mumbin_core::crypto::{PageKeys, Vault};
use mumbin_core::notebook::{Expect, NotebookError};

mod common;
use common::{
    FAST, new_notebook, new_sealed_notebook, new_vault_notebook, on_disk, page, page_names,
    read_body, save_encrypted, save_keeping,
};

#[test]
fn a_copy_takes_the_text_and_the_files_but_no_sub_pages() {
    let (_dir, notebook) = new_notebook("Kopien");
    for (name, text) in [
        ("Ordner:Plan", "Plan\n{{./bild.png}}\n"),
        ("Ordner:Plan:Unter", "unten\n"),
    ] {
        notebook
            .save_page(&page(name), text, Expect::Missing)
            .unwrap();
    }
    notebook
        .attach_bytes(&page("Ordner:Plan"), "bild.png", &[1, 2, 3])
        .unwrap();

    let copy = notebook
        .copy_page(&page("Ordner:Plan"), "Kopie", None::<&Vault>)
        .unwrap();
    assert_eq!(copy.to_string(), "Ordner:Plan Kopie");
    assert_eq!(
        on_disk(&notebook, "Ordner:Plan Kopie"),
        on_disk(&notebook, "Ordner:Plan")
    );
    assert_eq!(
        fs::read(notebook.page_folder(&copy).join("bild.png")).unwrap(),
        [1, 2, 3]
    );
    assert!(!page_names(&notebook).contains(&"Ordner:Plan Kopie:Unter".to_owned()));
    // The next copy gets a number; nothing is overwritten.
    fs::write(
        notebook.page_file(&copy),
        on_disk(&notebook, "Ordner:Plan").replace("Plan", "anders"),
    )
    .unwrap();
    let second = notebook
        .copy_page(&page("Ordner:Plan"), "Kopie", None::<&Vault>)
        .unwrap();
    assert_eq!(second.to_string(), "Ordner:Plan Kopie 2");
    assert!(on_disk(&notebook, "Ordner:Plan Kopie").contains("anders"));
}

#[test]
fn nothing_to_copy_and_a_word_that_cannot_be_a_name_are_refused() {
    let (_dir, notebook) = new_notebook("Kopien");
    assert!(
        notebook
            .copy_page(&page("Leer"), "Kopie", None::<&Vault>)
            .is_err()
    );
    notebook
        .save_page(&page("Voll"), "x\n", Expect::Missing)
        .unwrap();
    for word in ["a/b", "a:b", "was?"] {
        assert!(
            notebook
                .copy_page(&page("Voll"), word, None::<&Vault>)
                .is_err(),
            "{word}"
        );
    }
    assert_eq!(page_names(&notebook), ["Voll"]);
}

#[test]
fn an_encrypted_page_stays_encrypted_in_the_copy() {
    let (_dir, notebook, vault) = new_vault_notebook();
    save_encrypted(&notebook, &vault, "Geheim", "Konto 4711\n");
    notebook
        .attach_bytes_sealed(&page("Geheim"), "bild.png", &[9, 8], &vault)
        .unwrap();
    // Also with the vault closed: the files are copied as they are.
    let copy = notebook
        .copy_page(&page("Geheim"), "Kopie", None::<&Vault>)
        .unwrap();
    let text = on_disk(&notebook, "Geheim Kopie");
    assert!(
        text.contains("Encrypted: swenc1") && !text.contains("4711"),
        "{text}"
    );
    assert_eq!(
        read_body(&notebook, &vault, "Geheim Kopie").unwrap(),
        "Konto 4711\n"
    );
    let picture = notebook.page_folder(&copy).join("bild.png");
    assert!(!picture.exists());
    assert_eq!(notebook.read_attachment(&picture, &vault).unwrap(), [9, 8]);
}

#[test]
fn a_page_with_its_own_password_is_copied_with_the_same_one() {
    let (_dir, notebook) = new_notebook("Kopien");
    notebook
        .save_page(&page("Eigen"), "meins\n", Expect::Missing)
        .unwrap();
    notebook
        .attach_bytes(&page("Eigen"), "a.bin", &[7])
        .unwrap();
    notebook
        .protect_page(&page("Eigen"), "Seitenpasswort", FAST)
        .unwrap();
    let copy = notebook
        .copy_page(&page("Eigen"), "Kopie", None::<&Vault>)
        .unwrap();
    let key = notebook.unlock_page(&copy, "Seitenpasswort").unwrap();
    let mut keys = PageKeys::default();
    keys.insert(&copy, key);
    let keys = mumbin_core::crypto::Keys::new(None, &keys);
    assert_eq!(
        notebook.read_page_with(&copy, keys).unwrap().unwrap().body,
        "meins\n"
    );
    let file = notebook.page_folder(&copy).join("a.bin");
    assert_eq!(notebook.read_attachment(&file, keys).unwrap(), [7]);
}

#[test]
fn a_notebook_with_hidden_names_seals_the_copy_under_its_new_name() {
    let (_dir, notebook, vault) = new_sealed_notebook("Geheimbuch", "pw");
    save_keeping(&notebook, &vault, "Akte", "geheim\n");
    notebook
        .attach_bytes_sealed(&page("Akte"), "scan.pdf", b"PDF", &vault)
        .unwrap();
    let copy = notebook.copy_page(&page("Akte"), "Kopie", &vault).unwrap();
    assert_eq!(copy.to_string(), "Akte Kopie");
    assert_eq!(page_names(&notebook), ["Akte", "Akte Kopie"]);
    assert_eq!(
        read_body(&notebook, &vault, "Akte Kopie").unwrap(),
        "geheim\n"
    );
    let file = notebook.attachment_base(&copy, "scan.pdf");
    assert_eq!(notebook.read_attachment(&file, &vault).unwrap(), b"PDF");
    notebook.detach_vault();
    assert!(matches!(
        notebook.copy_page(&page("Akte"), "Kopie", None::<&Vault>),
        Err(NotebookError::Locked)
    ));
}
