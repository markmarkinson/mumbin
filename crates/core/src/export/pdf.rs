//! Locking a PDF behind a password: AES-256 as PDF 2.0 defines it (revision 6),
//! which every current PDF program opens. What describes the document (title,
//! program, dates) is removed first.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::Arc;

use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
use lopdf::{Document, EncryptionState, EncryptionVersion, Object, Permissions, StringFormat};
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;
use zeroize::Zeroizing;

#[derive(Debug, thiserror::Error)]
pub enum PdfError {
    #[error("the PDF cannot be processed: {0}")]
    Document(String),
    #[error("this password cannot be used for a PDF")]
    Password,
}

fn document_error(error: impl std::fmt::Display) -> PdfError {
    PdfError::Document(error.to_string())
}

/// The PDF so that it opens with `password` only.
pub fn protect_pdf(pdf: &[u8], password: &str) -> Result<Vec<u8>, PdfError> {
    // The same password however it was typed, as for the web page package.
    let password = Zeroizing::new(password.nfc().collect::<String>().trim().to_owned());
    if password.is_empty() {
        return Err(PdfError::Password);
    }
    let mut document = Document::load_mem(pdf).map_err(document_error)?;
    if let Ok(info) = document.trailer.get(b"Info").and_then(Object::as_reference) {
        document.objects.remove(&info);
    }
    document.trailer.remove(b"Info");

    // 32 bytes file key, 32 for an owner password that nobody ever learns, 16 for the file ID.
    let mut random = Zeroizing::new([0_u8; 80]);
    getrandom::fill(random.as_mut_slice()).map_err(document_error)?;
    let owner = Zeroizing::new(hex(&random[32..64]));
    let id = Object::String(random[64..].to_vec(), StringFormat::Hexadecimal);
    document
        .trailer
        .set("ID", Object::Array(vec![id.clone(), id]));

    let filter: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
    let state = EncryptionState::try_from(EncryptionVersion::V5 {
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filter)]),
        file_encryption_key: &random[..32],
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: &owner,
        user_password: &password,
        permissions: Permissions::all(),
    })
    .map_err(|_| PdfError::Password)?;
    document.encrypt(&state).map_err(document_error)?;
    "1.7".clone_into(&mut document.version);
    let mut locked = Vec::new();
    document.save_to(&mut locked).map_err(document_error)?;
    Ok(locked)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02X}");
        out
    })
}

/// The check value of a package file: the first 128 bits of its SHA-256, the first
/// 32 characters `Get-FileHash` shows, in groups of four.
pub fn check_value(file: &[u8]) -> String {
    let digest = Sha256::digest(file);
    digest[..16]
        .chunks(2)
        .map(hex)
        .collect::<Vec<_>>()
        .join("-")
}
