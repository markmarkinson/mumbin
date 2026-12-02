//! A document as PDF: shown in a window nobody sees and printed by the web engine
//! straight into memory. The readable document is never written to disk.

use std::sync::Mutex;
use std::sync::mpsc;
use std::time::Duration;

use tauri::http::Response;
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Builder, Manager, WebviewUrl, WebviewWindowBuilder, Wry};

use crate::error::{CommandError, CommandResult};
use crate::state::locked;

/// The address under which the hidden window finds the document.
const SCHEME: &str = "mumbinpdf";
const LABEL: &str = "pdf";
const LIMIT: Duration = Duration::from_secs(60);
/// The document may show its own pictures and styles; it runs and loads nothing.
const POLICY: &str = "default-src 'none'; img-src data:; style-src 'unsafe-inline'";

/// The document waiting to be shown, only while one is printed.
#[derive(Default)]
pub struct PdfPage {
    document: Mutex<Option<String>>,
    one_at_a_time: Mutex<()>,
}

/// What the program needs for printing: the place of the waiting document and its address.
pub fn attach(builder: Builder<Wry>) -> Builder<Wry> {
    builder
        .manage(PdfPage::default())
        .register_uri_scheme_protocol(SCHEME, |context, _request| respond(context.app_handle()))
}

/// Answers the hidden window.
fn respond(app: &AppHandle) -> Response<Vec<u8>> {
    let document = locked(&app.state::<PdfPage>().document).clone();
    let status = if document.is_some() { 200 } else { 404 };
    Response::builder()
        .status(status)
        .header("Content-Type", "text/html; charset=utf-8")
        .header("Content-Security-Policy", POLICY)
        .header("Cache-Control", "no-store")
        .body(document.unwrap_or_default().into_bytes())
        .unwrap_or_default()
}

/// The PDF of `html`. Call from a thread that is not the window's own.
pub fn print(app: &AppHandle, html: String) -> CommandResult<Vec<u8>> {
    let page = app.state::<PdfPage>();
    let _turn = locked(&page.one_at_a_time);
    *locked(&page.document) = Some(html);
    let made = show_and_print(app);
    *locked(&page.document) = None;
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.destroy();
    }
    made
}

fn failed(reason: impl std::fmt::Display) -> CommandError {
    CommandError::new("pdf", reason.to_string())
}

#[cfg(windows)]
fn show_and_print(app: &AppHandle) -> CommandResult<Vec<u8>> {
    let (answer, made) = mpsc::channel();
    let address = format!("{SCHEME}://localhost/").parse().map_err(failed)?;
    WebviewWindowBuilder::new(app, LABEL, WebviewUrl::CustomProtocol(address))
        .title("Mumbin")
        .visible(false)
        .focused(false)
        .skip_taskbar(true)
        .data_directory(crate::data_dir().join("webview"))
        .on_page_load(move |window, load| {
            if load.event() != PageLoadEvent::Finished || !load.url().as_str().contains(SCHEME) {
                return;
            }
            let answer = answer.clone();
            let refused = answer.clone();
            let asked = window.with_webview(move |webview| {
                mumbin_webpdf::print_to_pdf(&webview.controller(), &answer);
            });
            if let Err(error) = asked {
                let _ = refused.send(Err(error.to_string()));
            }
        })
        .build()
        .map_err(failed)?;
    made.recv_timeout(LIMIT)
        .map_err(|_| failed("the PDF was not made in time"))?
        .map_err(failed)
}

#[cfg(not(windows))]
fn show_and_print(_app: &AppHandle) -> CommandResult<Vec<u8>> {
    Err(failed("PDF packages need Windows"))
}
