//! A page handed on as one document: text, picture and attachments inside, wrapped
//! secrets written out only with the vault open, everything from the page escaped.

use std::fs;

use mumbin_core::crypto::{KdfParams, Keys, PageKeys};
use mumbin_core::export::{PackageKind, PackageTexts, check_value, protect_pdf};
use mumbin_core::{Expect, Notebook};

mod common;
use common::{page, save_encrypted};

fn texts() -> PackageTexts {
    PackageTexts {
        language: "de".into(),
        attachments: "Anhänge".into(),
        footer: "Erstellt mit Mumbin".into(),
    }
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nnot really a picture";

#[test]
fn a_package_holds_the_page_with_its_files_and_opens_secrets_with_the_vault_only() {
    for sealed_names in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let notebook = Notebook::create(&dir.path().join("nb"), "Pakete").unwrap();
        let params = KdfParams::MINIMUM;
        let vault = if sealed_names {
            notebook
                .create_sealed_vault("lange Passphrase", params)
                .unwrap()
        } else {
            notebook.create_vault("lange Passphrase", params).unwrap()
        };
        let token = vault.wrap_secret("<b>Kaktus</b> & 7").unwrap();
        let body = format!(
            "====== Haus ======\n<script>alert(1)</script> WLAN: {token}\n{{{{./bild.png}}}}\nSiehe [[./plan.txt]] und [[Andere Seite]].\n"
        );
        let name = page("Haus");
        let none = PageKeys::default();
        let keys = Keys::new(Some(&vault), &none);
        if sealed_names {
            save_encrypted(&notebook, &vault, "Haus", &body);
        } else {
            notebook.save_page(&name, &body, Expect::Missing).unwrap();
        }
        let staging = dir.path().join("von");
        fs::create_dir_all(&staging).unwrap();
        for (file, bytes) in [("bild.png", PNG), ("plan.txt", b"Der Plan".as_slice())] {
            if sealed_names {
                notebook
                    .attach_bytes_sealed(&name, file, bytes, &vault)
                    .unwrap();
            } else {
                let folder = notebook.page_folder(&name);
                fs::create_dir_all(&folder).unwrap();
                fs::write(folder.join(file), bytes).unwrap();
            }
        }
        let open = notebook
            .package_with(&name, &body, &texts(), PackageKind::Web, keys)
            .unwrap();
        assert_eq!((open.files, open.wrapped), (2, 0), "{:?}", open.left_out);
        assert!(
            open.html
                .contains("<code>&lt;b&gt;Kaktus&lt;/b&gt; &amp; 7</code>"),
            "{}",
            open.html
        );
        assert!(!open.html.contains("<script>") && !open.html.contains("wrap:"));
        assert!(
            open.html.contains("src=\"data:image/png;base64,"),
            "{}",
            open.html
        );
        assert!(open.html.contains("download=\"plan.txt\"") && open.html.contains("RGVyIFBsYW4="));
        assert!(open.html.contains("Erstellt mit Mumbin"));
        // For a PDF: the shown picture stays, other files are only named.
        let printed = notebook
            .package_with(&name, &body, &texts(), PackageKind::Pdf, keys)
            .unwrap();
        assert_eq!(
            (printed.files, printed.left_out),
            (0, vec!["plan.txt".to_owned()])
        );
        assert!(
            printed.html.contains("<li>plan.txt</li>") && !printed.html.contains("RGVyIFBsYW4=")
        );
        assert!(
            printed.html.contains("data:image/png;base64,")
                && printed.html.contains("color-scheme:light;")
        );
        if !sealed_names {
            let none = PageKeys::default();
            let shut = Keys::new(None, &none);
            let closed = notebook
                .package_with(&name, &body, &texts(), PackageKind::Web, shut)
                .unwrap();
            assert_eq!(closed.wrapped, 1);
            assert!(!closed.html.contains("Kaktus"));
        }
    }
}

/// The smallest PDF with one line of text and a title.
fn small_pdf() -> Vec<u8> {
    use lopdf::content::{Content, Operation};
    use lopdf::{Document, Object, Stream, dictionary};
    let mut document = Document::with_version("1.4");
    let pages = document.new_object_id();
    let font = document.add_object(
        dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" },
    );
    let content = Content {
        operations: vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 12.into()]),
            Operation::new("Td", vec![72.into(), 720.into()]),
            Operation::new("Tj", vec![Object::string_literal("Kaktus-Inhalt")]),
            Operation::new("ET", vec![]),
        ],
    };
    let stream = document.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
    let page = document.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages, "Contents" => stream,
        "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
    });
    document.objects.insert(
        pages,
        Object::Dictionary(
            dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 },
        ),
    );
    let catalog = document.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    let info =
        document.add_object(dictionary! { "Title" => Object::string_literal("Geheimer Titel") });
    document.trailer.set("Root", catalog);
    document.trailer.set("Info", info);
    let mut out = Vec::new();
    document.save_to(&mut out).unwrap();
    out
}

fn contains(bytes: &[u8], words: &str) -> bool {
    bytes
        .windows(words.len())
        .any(|part| part == words.as_bytes())
}

#[test]
fn a_protected_pdf_opens_with_its_password_only_and_shows_nothing_without() {
    let plain = small_pdf();
    assert!(contains(&plain, "Kaktus-Inhalt") && contains(&plain, "Geheimer Titel"));
    let locked = protect_pdf(&plain, "  ein Kännchen voll Tee  ").unwrap();
    assert!(!contains(&locked, "Kaktus-Inhalt") && !contains(&locked, "Geheimer Titel"));
    assert!(contains(&locked, "/Encrypt") && contains(&locked, "/AESV3"));
    assert_ne!(
        locked,
        protect_pdf(&plain, "ein Kännchen voll Tee").unwrap(),
        "no fresh keys"
    );
    let open = |password: &str| {
        lopdf::Document::load_mem_with_options(&locked, lopdf::LoadOptions::with_password(password))
    };
    // Without the password the pages cannot even be found.
    let shut = lopdf::Document::load_mem(&locked).unwrap();
    assert!(shut.is_encrypted() && shut.extract_text(&[1]).is_err());
    assert!(open("ein falsches Passwort").is_err());
    // Typed with a combining accent it is the same password.
    let right = open("ein Ka\u{308}nnchen voll Tee").unwrap();
    assert!(right.extract_text(&[1]).unwrap().contains("Kaktus-Inhalt"));
    assert!(
        protect_pdf(&plain, "   ").is_err()
            && protect_pdf(b"no pdf", "ein Kännchen voll Tee").is_err()
    );
}

#[test]
fn the_check_value_is_the_beginning_of_the_sha256() {
    assert_eq!(
        check_value(b"abc"),
        "BA78-16BF-8F01-CFEA-4141-40DE-5DAE-2223"
    );
}
