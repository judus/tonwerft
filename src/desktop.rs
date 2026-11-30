//! Standalone desktop entry point.

use eframe::egui;

/// Run `MadSynth` in a native desktop window.
///
/// # Errors
///
/// Returns an error when an audio stream or window cannot be opened.
pub fn run_desktop() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args_os().nth(1).is_some() {
        return Err("Usage: madsynth".into());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1120.0, 780.0])
            .with_min_inner_size([560.0, 420.0]),
        ..Default::default()
    };

    eframe::run_native(
        "MadSynth",
        options,
        Box::new(|cc| {
            crate::presentation::configure(&cc.egui_ctx);
            let app = crate::app::MadSynthApp::open(
                #[cfg(target_os = "linux")]
                &cc.egui_ctx,
            )?;
            Ok(Box::new(app))
        }),
    )?;
    Ok(())
}
