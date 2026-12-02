//! Standalone desktop entry point.

use eframe::egui;
use std::path::PathBuf;

/// Run `Tonwerft` in a native desktop window, optionally opening a rack path.
///
/// # Errors
///
/// Returns an error for multiple arguments or when the native window fails to open.
pub fn run_desktop() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args_os().skip(1);
    let rack_path = arguments.next().map(PathBuf::from);
    if arguments.next().is_some() {
        return Err("Usage: tonwerft [rack.twf]".into());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1120.0, 780.0])
            .with_min_inner_size([560.0, 420.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Tonwerft",
        options,
        Box::new(move |cc| {
            crate::presentation::configure(&cc.egui_ctx);
            let app = crate::app::TonwerftApp::open(&cc.egui_ctx, rack_path.as_deref());
            Ok(Box::new(app))
        }),
    )?;
    Ok(())
}
