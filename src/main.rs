#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use redbim::app::{LaunchConfig, RedBimApp};
use std::path::PathBuf;
use std::sync::Arc;

fn parse_args() -> LaunchConfig {
    let mut cfg = LaunchConfig {
        files: Vec::new(),
        demo: false,
        light_theme: false,
        open_measurements_tab: false,
        screenshot_out: None,
    };

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--demo" => cfg.demo = true,
            "--light" => cfg.light_theme = true,
            "--measurements" => cfg.open_measurements_tab = true,
            "--screenshot" => {
                if let Some(p) = args.next() {
                    cfg.screenshot_out = Some(PathBuf::from(p));
                }
            }
            other if !other.starts_with('-') => {
                cfg.files.push(PathBuf::from(other));
            }
            _ => {}
        }
    }
    cfg
}

fn main() -> eframe::Result<()> {
    let show_markups = std::env::args().any(|arg| arg == "--markups");
    let mut args = std::env::args().skip(1).peekable();
    if args.peek().is_some_and(|a| a == "--export-demo") {
        let _ = args.next();
        if let Some(out) = args.next() {
            let bytes = redbim::pdf::demo_blueprint::generate_demo_chile_pdf();
            if let Some(parent) = std::path::Path::new(&out).parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&out, bytes);
        }
        return Ok(());
    }
    #[cfg(windows)]
    let startup_log = {
        use std::io::Write;
        std::env::var_os("LOCALAPPDATA").and_then(|root| {
            let dir = PathBuf::from(root).join("RedBeam");
            std::fs::create_dir_all(&dir).ok()?;
            let mut file = std::fs::File::create(dir.join("startup.log")).ok()?;
            let backend = std::env::var("WGPU_BACKEND").unwrap_or_else(|_| "auto".into());
            let _ = writeln!(file, "RedBeam {} | WGPU_BACKEND={backend}", env!("CARGO_PKG_VERSION"));
            Some(file)
        })
    };
    #[cfg(windows)]
    let adapter_log = startup_log.as_ref().and_then(|f| f.try_clone().ok());
    let launch = parse_args();
    let viewport = egui::ViewportBuilder::default()
        .with_title("RedBeam — Visor y Cubicación de Planos PDF (Chile / Métrico)")
        .with_icon(Arc::new(redbim::ui::icons::generate_app_icon()))
        .with_inner_size([1440.0, 880.0])
        .with_maximized(true)
        .with_min_inner_size([740.0, 470.0]);
    #[cfg(target_os = "windows")]
    let viewport = viewport.with_decorations(false);
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let result = eframe::run_native(
        "RedBeam",
        options,
        Box::new(move |cc| {
            #[cfg(windows)]
            if let (Some(mut file), Some(state)) = (adapter_log, cc.wgpu_render_state.as_ref()) {
                use std::io::Write;
                let info = state.adapter.get_info();
                let _ = writeln!(file, "{:?} | {} | {} {}", info.backend, info.name, info.driver, info.driver_info);
            }
            let mut app = RedBimApp::new(cc, launch);
            if show_markups {
                app.panels.markups_open = true;
            }
            Ok(Box::new(app))
        }),
    );
    #[cfg(windows)]
    if let Err(error) = &result {
        use std::io::Write;
        if let Some(mut file) = startup_log {
            let _ = writeln!(file, "Error: {error}");
        }
        rfd::MessageDialog::new()
            .set_title("RedBeam")
            .set_level(rfd::MessageLevel::Error)
            .set_description(format!("RedBeam no pudo continuar.\n\n{error}"))
            .show();
    }
    result
}
