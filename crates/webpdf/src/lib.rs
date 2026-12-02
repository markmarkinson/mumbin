//! Printing the page a WebView2 shows into PDF bytes. WebView2 is reached through
//! COM, which Rust only allows as `unsafe`; this crate holds exactly that and
//! nothing else, so the rest of the program stays free of it (E-048). Nothing is
//! written to disk: the PDF arrives as a stream in memory.

#![cfg(windows)]

use std::sync::mpsc::Sender;

use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2_2, ICoreWebView2_16, ICoreWebView2Controller, ICoreWebView2Environment6,
};
use webview2_com::PrintToPdfStreamCompletedHandler;
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::System::Com::IStream;
use windows_core::Interface;

/// The PDF, or why there is none.
pub type Answer = Result<Vec<u8>, String>;

/// A4 in inches, with a margin of about 15 mm.
const WIDTH: f64 = 8.27;
const HEIGHT: f64 = 11.69;
const MARGIN: f64 = 0.6;

/// Starts printing the page of `controller`; the answer arrives on `answer` later.
/// Must be called on the thread that owns the webview.
pub fn print_to_pdf(controller: &ICoreWebView2Controller, answer: &Sender<Answer>) {
    if let Err(error) = start(controller, answer.clone()) {
        let _ = answer.send(Err(error.to_string()));
    }
}

fn start(controller: &ICoreWebView2Controller, answer: Sender<Answer>) -> windows_core::Result<()> {
    // SAFETY: `controller` is a live WebView2 controller and we are on its thread; every call
    // passes values owned here, and the handler keeps what it needs alive by itself.
    unsafe {
        let view = controller.CoreWebView2()?;
        let settings = view
            .cast::<ICoreWebView2_2>()?
            .Environment()?
            .cast::<ICoreWebView2Environment6>()?
            .CreatePrintSettings()?;
        settings.SetPageWidth(WIDTH)?;
        settings.SetPageHeight(HEIGHT)?;
        settings.SetMarginTop(MARGIN)?;
        settings.SetMarginBottom(MARGIN)?;
        settings.SetMarginLeft(MARGIN)?;
        settings.SetMarginRight(MARGIN)?;
        settings.SetShouldPrintBackgrounds(true)?;
        settings.SetShouldPrintHeaderAndFooter(false)?;
        let handler = PrintToPdfStreamCompletedHandler::create(Box::new(move |result, stream| {
            let made = result.and_then(|()| read(stream));
            let _ = answer.send(made.map_err(|error| error.to_string()));
            Ok(())
        }));
        view.cast::<ICoreWebView2_16>()?
            .PrintToPdfStream(&settings, &handler)
    }
}

fn read(stream: Option<IStream>) -> windows_core::Result<Vec<u8>> {
    let stream = stream.ok_or_else(|| windows_core::Error::from(E_FAIL))?;
    let mut all = Vec::new();
    let mut chunk = vec![0_u8; 64 * 1024];
    loop {
        let mut got = 0_u32;
        let size = u32::try_from(chunk.len()).unwrap_or(u32::MAX);
        // SAFETY: `chunk` is writable for `size` bytes and `got` receives how many were written.
        unsafe { stream.Read(chunk.as_mut_ptr().cast(), size, Some(&raw mut got)) }.ok()?;
        if got == 0 {
            return Ok(all);
        }
        all.extend_from_slice(&chunk[..got as usize]);
    }
}
