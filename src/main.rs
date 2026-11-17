//! Uji-Bridge: the jobs, customers and quotes of the print shop suite. The
//! records are on the job server folder (the NAS); `shop-job` reads and
//! writes them.
#![forbid(unsafe_code)]
// Hide the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod customers;
mod email;
mod forms;
mod jobs;
mod list;
mod pdf;
mod quote_pdf;
mod quotes;
mod settings;
mod setup;
mod shop_settings;
mod sync;
mod theme;

use eframe::egui;

const USAGE: &str =
    "Use: Uji-Bridge [--server <folder>] [--job <number> [--quotes]] [--shop-settings]

  --server <folder>  use this job server folder (for this start only)
  --job <number>     open this job
  --quotes           open the quotes of that job
  --shop-settings    open the Shop Settings window
  --version          write the version and stop
  --help             write this text and stop";

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version") {
        println!("Uji-Bridge {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return Ok(());
    }
    let server = args
        .iter()
        .position(|a| a == "--server")
        .and_then(|i| args.get(i + 1))
        .map(std::path::PathBuf::from);
    let start = app::Start {
        job: args
            .iter()
            .position(|a| a == "--job")
            .and_then(|i| args.get(i + 1))
            .and_then(|n| n.parse().ok()),
        quotes: args.iter().any(|a| a == "--quotes"),
        shop_settings: args.iter().any(|a| a == "--shop-settings"),
    };
    let viewport = egui::ViewportBuilder::default()
        .with_title(format!("Uji-Bridge {}", env!("CARGO_PKG_VERSION")))
        .with_app_id("uji-bridge")
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size([860.0, 540.0])
        .with_icon(theme::window_icon());
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "Uji-Bridge",
        options,
        Box::new(move |cc| Ok(Box::new(app::UjiApp::new(cc, server, start)))),
    )
}
