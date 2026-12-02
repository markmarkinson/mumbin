//! Export to HTML and the print view.

use std::io::Write;
use std::path::{Path, PathBuf};

use mumbin_core::export::{
    ExportReport, Package, PackageKind, PackageTexts, PdfError, Texts, check_value, protect_pdf,
};
use tauri::{AppHandle, State};

use super::{choose_folder, first_free_name, open_path, page_or_root};
use crate::e2e;
use crate::error::{CommandError, CommandResult};
use crate::pdf;
use crate::state::AppState;

/// A name for the export folder that Windows accepts.
fn folder_label(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if cleaned.is_empty() {
        "export".to_owned()
    } else {
        cleaned.chars().take(80).collect()
    }
}

/// Writes the notebook, or one page with its sub-pages, as HTML into a new
/// folder inside a folder the person picks. The webview names no path:
/// the folder dialog is shown here, and what is written lies in a new
/// sub-folder, so nothing existing is replaced. `None` when cancelled.
#[tauri::command(async)]
pub fn export_html(
    app: AppHandle,
    state: State<'_, AppState>,
    scope: Option<String>,
    texts: Texts,
) -> CommandResult<Option<ExportReport>> {
    let state = state.read();
    let notebook = state.notebook()?;
    let scope = match scope.as_deref() {
        None | Some("") => None,
        Some(name) => Some(page_or_root(name)?),
    };
    let Some(parent) = choose_folder(&app, texts.contents.clone(), e2e::export_dir()) else {
        return Ok(None);
    };
    if std::fs::canonicalize(&parent).is_ok_and(|folder| folder.starts_with(notebook.folder())) {
        return Err(CommandError::new(
            "export-inside",
            "the export folder must lie outside the notebook",
        ));
    }
    let label = folder_label(
        &scope
            .as_ref()
            .map_or_else(|| notebook.name(), |page| page.basename().to_owned()),
    );
    let destination = first_free_name(&parent, &label, "")?;
    let index = state.index()?;
    let report = index.export_html_with(
        &notebook,
        scope.as_ref(),
        &destination,
        &texts,
        state.open_keys().keys(),
    )?;
    state.set_last_export(PathBuf::from(&report.entry));
    Ok(Some(report))
}

/// Opens the first file of the last export in the default browser.
#[tauri::command(async)]
pub fn export_show(app: AppHandle, state: State<'_, AppState>) -> CommandResult<()> {
    let state = state.read();
    let entry = state
        .last_export()
        .ok_or_else(|| CommandError::new("not-found", "nothing was exported yet"))?;
    if e2e::export_dir().is_some() {
        return Ok(());
    }
    open_path(&app, &entry)
}

/// Makes a print view of the page as shown in the editor (with its pictures
/// inside) and opens it in the default browser, which has the print dialog.
/// Returns the file written.
#[tauri::command(async)]
pub fn page_print(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
    body: String,
    texts: Texts,
) -> CommandResult<String> {
    let state = state.read();
    let notebook = state.notebook()?;
    let page = page_or_root(&name)?;
    let index = state.index()?;
    let html = index.print_html_with(&notebook, &page, &body, &texts, state.open_keys().keys());
    let file = state.private_files.stage(
        Path::new(&format!("{}.html", folder_label(page.basename()))),
        html.as_bytes(),
    )?;
    if e2e::export_dir().is_none() {
        open_path(&app, &file)?;
    }
    Ok(file.to_string_lossy().into_owned())
}

/// The page as one self-contained document for a package; the window seals it.
#[tauri::command(async)]
pub fn package_build(
    state: State<'_, AppState>,
    name: String,
    body: String,
    texts: PackageTexts,
) -> CommandResult<Package> {
    let state = state.read();
    let page = page_or_root(&name)?;
    Ok(state.notebook()?.package_with(
        &page,
        &body,
        &texts,
        PackageKind::Web,
        state.open_keys().keys(),
    )?)
}

/// Writes a sealed package into a folder the person picks, as a new file named
/// after `stem`. Returns its path, `None` when cancelled.
#[tauri::command(async)]
pub fn package_save(
    app: AppHandle,
    state: State<'_, AppState>,
    stem: String,
    file: String,
) -> CommandResult<Option<String>> {
    save_package(&app, &state, &stem, ".html", file.as_bytes())
}

/// A saved PDF package; `code` is its check value, also part of its name.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfPackage {
    path: String,
    code: String,
    left_out: Vec<String>,
    wrapped: usize,
}

/// The page as a PDF that opens with `password` only, saved like a package under
/// `stem` and its check value. `None` when cancelled.
#[tauri::command(async)]
pub fn package_pdf(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
    body: String,
    password: String,
    stem: String,
    texts: PackageTexts,
) -> CommandResult<Option<PdfPackage>> {
    let password = zeroize::Zeroizing::new(password);
    let page = page_or_root(&name)?;
    // The notebook is only held while the document is put together, not while it is printed.
    let package = {
        let state = state.read();
        state.notebook()?.package_with(
            &page,
            &body,
            &texts,
            PackageKind::Pdf,
            state.open_keys().keys(),
        )?
    };
    let printed = pdf::print(&app, package.html)?;
    let file = protect_pdf(&printed, &password).map_err(|error| match error {
        PdfError::Password => CommandError::new("pdf-password", error.to_string()),
        PdfError::Document(_) => CommandError::new("pdf", error.to_string()),
    })?;
    let code = check_value(&file);
    let saved = save_package(&app, &state, &format!("{stem}-{code}"), ".pdf", &file)?;
    Ok(saved.map(|path| PdfPackage {
        path,
        code,
        left_out: package.left_out,
        wrapped: package.wrapped,
    }))
}

/// A new file named after `stem` in a folder the person picks, outside the notebook.
fn save_package(
    app: &AppHandle,
    state: &State<'_, AppState>,
    stem: &str,
    extension: &str,
    file: &[u8],
) -> CommandResult<Option<String>> {
    let state = state.read();
    let notebook = state.notebook()?;
    let Some(folder) = choose_folder(app, stem.to_owned(), e2e::export_dir()) else {
        return Ok(None);
    };
    if std::fs::canonicalize(&folder).is_ok_and(|folder| folder.starts_with(notebook.folder())) {
        return Err(CommandError::new(
            "export-inside",
            "the export folder must lie outside the notebook",
        ));
    }
    let target = first_free_name(&folder, &folder_label(stem), extension)?;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target)
        .and_then(|mut handle| handle.write_all(file))
        .map_err(CommandError::io)?;
    Ok(Some(target.to_string_lossy().into_owned()))
}
