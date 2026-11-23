//! Uji-Bridge: the jobs, customers, quotes and parts of the print shop suite. The
//! records are on the job server folder (the NAS); `shop-job` reads and
//! writes them.
#![forbid(unsafe_code)]
// Hide the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod customers;
mod email;
mod forms;
mod garments;
mod invoice_pdf;
mod invoices;
mod job_files;
mod jobs;
mod list;
mod mockup_pdf;
mod mockup_render;
mod mockups;
mod parts;
mod paypal;
mod pdf;
mod preview;
mod quote_pdf;
mod quotes;
mod repeat;
mod requests;
mod settings;
mod setup;
mod sheet_pdf;
mod sheet_view;
mod shop_settings;
mod sync;
#[cfg(test)]
mod tests_mockups;
#[cfg(test)]
mod tests_u4;
#[cfg(test)]
mod tests_u5;
mod theme;

use eframe::egui;

const USAGE: &str =
    "Use: Uji-Bridge [--server <folder>] [--job <number> [--parts | --mockups | --quotes | --files | --notes]] [--shop-settings]

  --server <folder>  use this job server folder (for this start only)
  --job <number>     open this job
  --parts, --mockups, --quotes, --invoices, --files, --notes
                     open that page of the job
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
        page: if args.iter().any(|a| a == "--parts") {
            Some(app::JobView::Parts)
        } else if args.iter().any(|a| a == "--mockups") {
            Some(app::JobView::Mockups)
        } else if args.iter().any(|a| a == "--quotes") {
            Some(app::JobView::Quotes)
        } else if args.iter().any(|a| a == "--invoices") {
            Some(app::JobView::Invoices)
        } else if args.iter().any(|a| a == "--files") {
            Some(app::JobView::Files)
        } else if args.iter().any(|a| a == "--notes") {
            Some(app::JobView::Notes)
        } else {
            None
        },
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
        wgpu_options: graphics(),
        ..Default::default()
    };
    eframe::run_native(
        "Uji-Bridge",
        options,
        Box::new(move |cc| Ok(Box::new(app::UjiApp::new(cc, server, start)))),
    )
}

/// The graphics setup. On Windows the window draws with DirectX 12 (OpenGL
/// if DirectX 12 fails), not Vulkan: some Intel Vulkan drivers crash at the
/// start. The environment variable `WGPU_BACKEND` (for example `vulkan`)
/// still chooses another one.
fn graphics() -> eframe::WgpuConfiguration {
    #[allow(unused_mut)]
    let mut config = eframe::WgpuConfiguration::default();
    #[cfg(windows)]
    if std::env::var_os("WGPU_BACKEND").is_none()
        && let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut config.wgpu_setup
    {
        setup.instance_descriptor.backends =
            eframe::wgpu::Backends::DX12 | eframe::wgpu::Backends::GL;
    }
    config
}
