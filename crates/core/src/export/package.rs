//! One page as a single self-contained document to hand on: its text, its
//! pictures and its attachments inside, wrapped secrets written out when their
//! key is open. The caller seals the document (the window does, with the web
//! engine's cryptography); nothing here writes a file.

use std::fmt::Write;

use serde::{Deserialize, Serialize};

use super::html::{document, escape};
use super::{Targets, render_html};
use crate::crypto::{Keys, WRAP_OPEN, base64_encode};
use crate::{Notebook, NotebookError, PageName};

/// Attachments and pictures together; what does not fit is named and left out.
const MAX_PACKED: u64 = 40 * 1024 * 1024;

/// What the document is made into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageKind {
    /// A web page: the attachments are inside and can be saved.
    Web,
    /// To be printed into a PDF: light colours, attachments only named.
    Pdf,
}

/// Printed documents are light whatever the computer prefers, and keep their footer.
const PRINT_STYLE: &str = "<style>:root{color-scheme:light;--bg:#fff;--text:#1c1917;--soft:#6b6460;--line:#d8d2cd;--accent:#c40812;--code:#f1eeeb;--mark:#fde68a}\
main{max-width:none;padding:0}footer{max-width:none;padding:14px 0 0}@media print{footer{display:block}}</style>\n</head>";

/// Words of the document that are not part of the notes.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageTexts {
    pub language: String,
    pub attachments: String,
    pub footer: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Package {
    /// The readable document, still to be sealed.
    pub html: String,
    /// Attachments inside.
    pub files: usize,
    /// Attachments that did not fit or could not be read.
    pub left_out: Vec<String>,
    /// Wrapped secrets that stay wrapped because the vault is closed.
    pub wrapped: usize,
}

/// A placeholder no page text holds: a private-use character around a number.
fn marker(number: usize) -> String {
    format!("\u{E000}{number}\u{E001}")
}

/// Replaces every wrapped secret the vault opens by a marker. Returns the text,
/// the secrets in the order of the markers and how many stayed wrapped.
fn open_secrets(body: &str, keys: Keys<'_>) -> (String, Vec<String>, usize) {
    let mut text = String::with_capacity(body.len());
    let mut secrets = Vec::new();
    let mut wrapped = 0;
    let mut rest = body.replace(['\u{E000}', '\u{E001}'], "");
    while let Some(start) = rest.find(WRAP_OPEN) {
        let after = &rest[start + WRAP_OPEN.len()..];
        let Some(end) = after.find("}}") else { break };
        let secret = keys
            .vault
            .and_then(|vault| vault.unwrap_secret(&after[..end]).ok());
        let next = start + WRAP_OPEN.len() + end + 2;
        if let Some(secret) = secret {
            text.push_str(&rest[..start]);
            text.push_str(&marker(secrets.len()));
            secrets.push(secret.to_string());
        } else {
            wrapped += 1;
            text.push_str(&rest[..next]);
        }
        rest = rest[next..].to_owned();
    }
    text.push_str(&rest);
    (text, secrets, wrapped)
}

fn media_type(name: &str) -> &'static str {
    match name
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "avif" => "image/avif",
        _ => "application/octet-stream",
    }
}

/// Pictures are embedded; links to pages and files lead nowhere (the files are
/// listed below the text).
struct PackageTargets<'a> {
    notebook: &'a Notebook,
    page: &'a PageName,
    keys: Keys<'a>,
}

impl Targets for PackageTargets<'_> {
    fn picture(&self, source: &str) -> Option<String> {
        let bytes = self
            .notebook
            .read_picture(self.page, source, self.keys)
            .ok()?;
        let kind = media_type(source.split('?').next().unwrap_or(source));
        (kind != "application/octet-stream" && bytes.len() as u64 <= MAX_PACKED)
            .then(|| format!("data:{kind};base64,{}", base64_encode(&bytes)))
    }
}

impl Notebook {
    /// The package of a page; `body` is its text as the editor shows it.
    pub fn package_with<'k>(
        &self,
        page: &PageName,
        body: &str,
        texts: &PackageTexts,
        kind: PackageKind,
        keys: impl Into<Keys<'k>>,
    ) -> Result<Package, NotebookError> {
        let keys = keys.into();
        let (text, secrets, wrapped) = open_secrets(body, keys);
        let targets = PackageTargets {
            notebook: self,
            page,
            keys,
        };
        let mut content = render_html(&text, &targets);
        for (number, secret) in secrets.iter().enumerate() {
            content = content.replace(&marker(number), &format!("<code>{}</code>", escape(secret)));
        }
        let mut list = String::new();
        let (mut files, mut packed, mut left_out) = (0, 0u64, Vec::new());
        for attachment in self.attachments(page)? {
            if kind == PackageKind::Pdf {
                // A picture the text shows is in the document; everything else is only named.
                let shown = media_type(&attachment.name) != "application/octet-stream"
                    && text.contains(&attachment.name);
                if !shown {
                    let _ = writeln!(list, "<li>{}</li>", escape(&attachment.name));
                    left_out.push(attachment.name);
                }
                continue;
            }
            let bytes = self
                .resolve_file(page, &format!("./{}", attachment.name))
                .and_then(|path| self.read_attachment(&path, keys).ok())
                .filter(|bytes| packed + bytes.len() as u64 <= MAX_PACKED);
            let Some(bytes) = bytes else {
                left_out.push(attachment.name);
                continue;
            };
            packed += bytes.len() as u64;
            files += 1;
            let name = escape(&attachment.name);
            let _ = writeln!(
                list,
                "<li><a download=\"{name}\" href=\"data:application/octet-stream;base64,{}\">{name}</a></li>",
                base64_encode(&bytes)
            );
        }
        if !list.is_empty() {
            let _ = writeln!(
                content,
                "<h2>{}</h2>\n<ul>\n{list}</ul>",
                escape(&texts.attachments)
            );
        }
        let footer = format!("<footer>{}</footer>\n", escape(&texts.footer));
        let mut html = document(&texts.language, page.basename(), "", &content, &footer);
        if kind == PackageKind::Pdf {
            html = html.replacen("</head>", PRINT_STYLE, 1);
        }
        Ok(Package {
            html,
            files,
            left_out,
            wrapped,
        })
    }
}
