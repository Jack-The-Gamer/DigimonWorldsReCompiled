//! Digimon Worlds Re:Compiled – one launcher for Digimon World 1, 2 and 3.
//!
//! Usage: `DigimonWorldsReCompiled [--play dw1|dw2|dw3] [mod.zip | disc.cue ...]`

#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod app;
mod audio;
mod crt;
mod emu;
mod fontgen;
mod footer;
mod input;
mod mods_page;
mod theme;

use eframe::egui;

/// The window's icon: the middle of Digimon World's Japanese cover.
fn icon() -> egui::IconData {
    let mut reader = png::Decoder::new(&include_bytes!("../assets/icon.png")[..]).read_info().expect("icon.png");
    let mut rgba = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut rgba).expect("icon.png");
    rgba.truncate(info.buffer_size());
    egui::IconData { rgba, width: info.width, height: info.height }
}

fn main() -> eframe::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info,wgpu=warn,naga=warn,eframe=warn")).init();
    let args: Vec<String> = std::env::args().collect();
    let play_at = args.iter().position(|a| a == "--play");
    let autostart = play_at.and_then(|i| args.get(i + 1)).and_then(|s| dwrc_disc::GameId::from_slug(s));
    // Files passed on the command line (or dropped on the program's icon):
    // mod .zip files are installed, disc images imported.
    let open_files: Vec<std::path::PathBuf> = args
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(i, a)| !a.starts_with("--") && play_at.is_none_or(|p| *i != p + 1))
        .map(|(_, a)| std::path::PathBuf::from(a))
        .collect();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Digimon Worlds Re:Compiled")
            .with_inner_size([1280.0, 860.0])
            .with_min_inner_size([640.0, 480.0])
            .with_icon(icon()),
        vsync: true,
        ..Default::default()
    };
    eframe::run_native("Digimon Worlds Re:Compiled", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, autostart, open_files)))))
}
