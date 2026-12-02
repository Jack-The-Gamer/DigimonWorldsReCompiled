//! Developer command-line tool for Digimon Worlds Re:Compiled.

use anyhow::{bail, Context, Result};
use dwrc_disc::{iso9660::IsoFs, Disc, PsxExe, SectorSource};
use dwrc_psx::{cdrom::DiscRegion, Button, Psx, VideoStandard};
use std::path::{Path, PathBuf};
use std::time::Instant;

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("inspect") => inspect(PathBuf::from(args.get(1).context("usage: inspect <cue>")?)),
        Some("extract") => {
            let mut disc = Disc::open(&PathBuf::from(&args[1]))?;
            let fs = IsoFs::mount(&mut disc)?;
            let e = fs.find(&mut disc, &args[2])?.context("file not found")?;
            let data = fs.read(&mut disc, &e)?;
            std::fs::write(&args[3], data)?;
            Ok(())
        }
        Some("run") => run(&args[1..]),
        Some("mod") => mod_cmd(&args[1..]),
        Some("disasm") => disasm(&args[1..]),
        Some("import") => {
            // import <data-root> <folder>
            let paths = dwrc_runtime::Paths::at(args.get(1).context("data root")?);
            paths.ensure()?;
            let mut lib = dwrc_runtime::Library::load(&paths);
            let rep = lib.scan_folder(std::path::Path::new(args.get(2).context("folder")?), &mut |n, f| {
                if f >= 1.0 { println!("verified {n}") }
            });
            lib.save(&paths)?;
            println!("{rep:#?}");
            Ok(())
        }
        _ => bail!(
            "commands:\n  inspect <cue>\n  extract <cue> <path> <out>\n  run <bin|cue> [--bios <bin>] [--frames N] [--shots dir] [--every K] [--fast] [--input frame:button:len,...] [--mod <folder>]... [--other-disc <bin|cue>]... [--card1 F.mcd] [--ram-mib 2|8] [--dump-textures DIR] [--pal60] [--dw1-fixes] [--widescreen 16:9|16:10|21:9 [--widescreen-ui]] [--states DIR] [--trace-bios] [--dump-ram F] [--serve]\n  disasm <exe> <addr> <count>\n  mod validate <folder>              check a mod folder\n  mod pack <folder> [--out <dir>]    build <id>-<version>.zip for a GitHub release\n  mod install <zip> [--data <dir>] [--replace]\n  mod list [--data <dir>]\n  mod index <owner/repo | URL>       read a mod index feed\n  mod releases <owner/repo> <id>     list a mod's installable GitHub releases"
        ),
    }
}

fn opt<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).map(|s| s.as_str())
}

fn flag(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}

fn parse_button(s: &str) -> Option<Button> {
    Some(match s.to_ascii_lowercase().as_str() {
        "start" => Button::Start,
        "select" => Button::Select,
        "x" | "cross" => Button::Cross,
        "o" | "circle" => Button::Circle,
        "t" | "triangle" => Button::Triangle,
        "s" | "square" => Button::Square,
        "up" => Button::Up,
        "down" => Button::Down,
        "left" => Button::Left,
        "right" => Button::Right,
        "l1" => Button::L1,
        "r1" => Button::R1,
        "l2" => Button::L2,
        "r2" => Button::R2,
        "none" => Button::L3,
        _ => return None,
    })
}

fn run(args: &[String]) -> Result<()> {
    let cue = PathBuf::from(args.first().context("missing cue")?);
    // Without --bios the built-in OpenBIOS is used (fast boot does not apply).
    let bios_path = opt(args, "--bios");
    let frames: u64 = opt(args, "--frames").unwrap_or("600").parse()?;
    let every: u64 = opt(args, "--every").unwrap_or("60").parse()?;
    let shots = opt(args, "--shots").map(PathBuf::from);
    let fast = flag(args, "--fast") && bios_path.is_some();
    let wav = opt(args, "--wav").map(PathBuf::from);
    let mut all_audio: Vec<i16> = Vec::new();
    let tty = flag(args, "--tty");
    // input script: frame:button:duration,...
    let mut script: Vec<(u64, Button, u64)> = Vec::new();
    if let Some(s) = opt(args, "--input") {
        for item in s.split(',') {
            let p: Vec<&str> = item.split(':').collect();
            if p.len() >= 2 {
                let f: u64 = p[0].parse()?;
                let b = parse_button(p[1]).context("bad button")?;
                let d: u64 = p.get(2).map(|x| x.parse()).transpose()?.unwrap_or(6);
                script.push((f, b, d));
            }
        }
    }

    let bios = match bios_path {
        Some(p) => std::fs::read(p)?,
        None => dwrc_runtime::bios::BUILTIN_BIOS.to_vec(),
    };
    // Opened as the launcher does: a .cue that leads nowhere falls back to
    // its .bin, and a .bin skips a .cue that names another file.
    let mut disc = Disc::open(&dwrc_runtime::library::resolve_disc_path(&cue))?;
    let ident = dwrc_disc::identify(&mut disc)?.context("disc not recognised")?;
    println!("{} ({}) region {:?}", ident.title, ident.serial, ident.region);
    let (std, region) = match ident.region {
        dwrc_disc::ident::Region::Pal => (VideoStandard::Pal, DiscRegion::Pal),
        dwrc_disc::ident::Region::NtscJ => (VideoStandard::Ntsc, DiscRegion::NtscJ),
        dwrc_disc::ident::Region::NtscU => (VideoStandard::Ntsc, DiscRegion::NtscU),
    };
    // Mods given with --mod <folder> (repeatable), default options.
    let mut enabled = Vec::new();
    for (i, a) in args.iter().enumerate() {
        if a == "--mod" {
            let dir = PathBuf::from(args.get(i + 1).context("--mod needs a folder")?);
            let manifest = dwrc_mods::ModManifest::load(&dir.join("mod.toml"))?;
            let problems = manifest.validate(&dir);
            let info = dwrc_mods::ModInfo { root: dir.clone(), manifest, problems, source: dwrc_mods::ModSource::User };
            if !info.problems.is_empty() {
                bail!("mod {} has problems: {:?}", dir.display(), info.problems);
            }
            let options = dwrc_mods::resolve_options(&info, None);
            enabled.push(dwrc_mods::EnabledMod { info, options, data_dir: std::env::temp_dir().join("dwrc-cli-mod-data") });
        }
    }
    // Other games' discs for mods with uses_games: --other-disc <cue|bin> (repeatable).
    let mut others = dwrc_mods::others::OtherDiscs::default();
    for (i, a) in args.iter().enumerate() {
        if a == "--other-disc" {
            let p = dwrc_runtime::library::resolve_disc_path(&PathBuf::from(args.get(i + 1).context("--other-disc needs a disc image")?));
            let mut d = Disc::open(&p)?;
            let id = dwrc_disc::identify(&mut d)?.with_context(|| format!("{} is not a recognised disc", p.display()))?;
            println!("other disc: {} ({})", id.title, id.serial);
            others.add(id.game, &id.serial, &id.title, move || Ok(Disc::open(&p)?));
        }
    }
    let mut mod_rt = {
        let mut ctx = dwrc_mods::disc::DiscContext::new(&mut disc);
        // --dw1-fixes: its changes to the disc's files, before the mods'.
        if flag(args, "--dw1-fixes") {
            dwrc_runtime::dw1_fixes::fix_disc(&ident.serial, &mut ctx);
        }
        dwrc_mods::ModRuntime::build_with_others(ident.game, &ident.serial, &enabled, &mut ctx, &mut others)
    };
    drop(others);
    for l in &mod_rt.log {
        println!("mod: {l}");
    }
    let fs = IsoFs::mount(&mut disc)?;
    let exe_entry = fs.find(&mut disc, &ident.boot_file)?.context("boot exe missing")?;
    let exe = PsxExe::parse(&fs.read(&mut disc, &exe_entry)?)?;

    // Save states made by mods (or the --serve commands): --states DIR, or a
    // folder in the temp directory.
    let states = dwrc_runtime::savestate::StateStore::new(
        opt(args, "--states").map(PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join("dwrc-cli-states").join(&ident.serial)),
        &ident.serial,
        &ident.title,
        &bios,
        bios_path.map(|p| Path::new(p).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()).as_deref().unwrap_or(dwrc_runtime::bios::BUILTIN_NAME),
    );
    let mut psx = Psx::new(&bios, std);
    // --ram-mib 8: a development console's 8 MiB of RAM (also when a --mod asks for it).
    let ram = match opt(args, "--ram-mib") {
        Some("8") => dwrc_psx::bus::DEV_RAM_SIZE,
        Some("2") | None => dwrc_psx::bus::RAM_SIZE,
        Some(m) => bail!("--ram-mib takes 2 or 8, not {m}"),
    };
    psx.set_ram_size(ram.max(mod_rt.ram_size));
    if psx.bus.ram.len() != dwrc_psx::bus::RAM_SIZE {
        println!("RAM: {} MiB (development console)", psx.bus.ram.len() >> 20);
    }
    // --pal60: a PAL release with a 60 Hz mode of its own (Digimon World
    // 2003) runs in it, as the launcher does by default.
    if flag(args, "--pal60") {
        if dwrc_runtime::pal60::enable(&mut psx, &ident.serial, &exe) {
            println!("60 Hz: the game's own 60 Hz mode is on");
        } else {
            println!("60 Hz: this release has no 60 Hz mode to switch on");
        }
    }
    // --dw1-fixes: DW1 Bug Fixes (the jukebox crash), as the launcher does by default.
    if flag(args, "--dw1-fixes") {
        let fixes = dwrc_runtime::dw1_fixes::patches(&ident.serial, &exe);
        println!("DW1 Bug Fixes: {}", if fixes.is_empty() { "none for this release" } else { "on" });
        mod_rt.patches.splice(0..0, fixes);
    }
    // Widescreen keeps Digimon World 1's field scroll inside the map (on or off at any time).
    dwrc_runtime::widescreen::install_hooks(&mut psx, ident.game, &exe);
    // --widescreen 16:9: side strips beside the picture (frames come out wider).
    if let Some(w) = opt(args, "--widescreen") {
        let w = dwrc_runtime::config::Widescreen::parse(w).context("--widescreen takes off, 16:9, 16:10 or 21:9")?;
        let ui = flag(args, "--widescreen-ui");
        dwrc_runtime::widescreen::apply(&mut psx, ident.game, w, ui);
        println!("widescreen: {}{}", w.label(), if ui { " with Widescreen UI" } else { "" });
    }
    match opt(args, "--engine").unwrap_or("interp") {
        "recomp" => psx.set_engine(dwrc_recomp::new_engine(dwrc_recomp::Mode::Native)),
        "validate" => psx.set_engine(dwrc_recomp::new_engine(dwrc_recomp::Mode::Validate)),
        // The recompiler translating each block before it first runs, or
        // never (every block on the interpreter, with translated timing).
        "recomp-inline" => psx.set_engine(dwrc_recomp::new_engine_with(dwrc_recomp::Mode::Native, dwrc_recomp::Translation::Inline)),
        "recomp-off" => psx.set_engine(dwrc_recomp::new_engine_with(dwrc_recomp::Mode::Native, dwrc_recomp::Translation::Off)),
        _ => {}
    }
    psx.bus.tty_echo = tty;
    // --card1/--card2 <file.mcd>: use (and afterwards save) memory card images.
    let card_paths: Vec<(usize, PathBuf)> =
        [("--card1", 0usize), ("--card2", 1)].iter().filter_map(|(f, slot)| opt(args, f).map(|p| (*slot, PathBuf::from(p)))).collect();
    for (slot, path) in &card_paths {
        let card = match std::fs::read(path) {
            Ok(d) if d.len() == dwrc_psx::memcard::CARD_SIZE => dwrc_psx::memcard::MemoryCard::from_bytes(d.into_boxed_slice()),
            _ => dwrc_psx::memcard::MemoryCard::new_formatted(),
        };
        psx.bus.sio.cards[*slot] = Some(card);
        mod_rt.set_card_path(*slot, Some(path));
    }
    psx.insert_disc(Box::new(disc) as Box<dyn SectorSource>, region);
    let entry = exe.pc;
    if fast {
        psx.enable_fast_boot(exe);
    }
    if flag(args, "--dump-entry") {
        psx.bus.add_hook_once(
            entry,
            Box::new(move |cpu, bus| {
                println!("=== state at game entry {entry:08x}");
                println!("cop0 {:?}", cpu.cop0);
                println!("regs {:08x?}", &cpu.regs);
                println!("irq stat {:03x} mask {:03x}", bus.irq.stat, bus.irq.mask);
                println!("dma dpcr {:08x} dicr {:08x}", bus.dma.read(0xF0), bus.dma.read(0xF4));
                for c in 0..7u32 {
                    println!("dma{c} madr {:08x} bcr {:08x} chcr {:08x}", bus.dma.read(0x80 + c * 16), bus.dma.read(0x84 + c * 16), bus.dma.read(0x88 + c * 16));
                }
                println!("gpustat {:08x}", bus.gpu.status());
                println!("memctrl {:08x?} ramsize {:08x} cache {:08x}", bus.memctrl, bus.ram_size_reg, bus.cache_ctrl);
                println!("spu ctrl {:04x}", bus.spu.ctrl);
                println!("cdrom {}", bus.cdrom.debug_state());
                dwrc_psx::HookAction::Continue
            }),
        );
    }
    mod_rt.install(&mut psx);
    // Mods' textures; --dump-textures DIR: every upload drawn, as a PNG named as its replacement must be.
    let dump_dir = opt(args, "--dump-textures").map(PathBuf::from);
    if let Some(d) = &dump_dir {
        std::fs::create_dir_all(d)?;
    }
    psx.bus.gpu.set_texture_replacement(mod_rt.textures.clone(), dump_dir.is_some());
    // --trace-bios: which BIOS kernel functions the game itself calls.
    type Calls = std::collections::BTreeMap<(u32, u32), (u64, u64, u32)>;
    let bios_calls: std::sync::Arc<std::sync::Mutex<Calls>> = Default::default();
    let frame_no = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    if flag(args, "--trace-bios") {
        for table in [0xA0u32, 0xB0, 0xC0] {
            let (calls, fno) = (bios_calls.clone(), frame_no.clone());
            psx.bus.add_hook(
                table,
                Box::new(move |cpu, _bus| {
                    let ra = cpu.regs[31];
                    // Calls from game code (above the kernel's RAM area), not from the BIOS itself.
                    if ra & 0x1FFF_FFFF >= 0x1_0000 && ra & 0x1FFF_FFFF < 0x80_0000 {
                        let f = fno.load(std::sync::atomic::Ordering::Relaxed);
                        let mut c = calls.lock().unwrap();
                        let e = c.entry((table, cpu.regs[9] & 0xFF)).or_insert((0, f, ra));
                        e.0 += 1;
                    }
                    dwrc_psx::HookAction::Continue
                }),
            );
        }
    }
    if let Some(d) = &shots {
        std::fs::create_dir_all(d)?;
    }
    if flag(args, "--serve") {
        serve(&mut psx, &mut mod_rt, &script, &states, &ident, dump_dir.as_deref())?;
        for (slot, path) in &card_paths {
            if let Some(c) = &psx.bus.sio.cards[*slot] {
                std::fs::write(path, &c.data)?;
            }
        }
        println!("engine: {} {}", psx.engine_name(), psx.engine_report());
        if flag(args, "--trace-bios") {
            print_bios_calls(&bios_calls.lock().unwrap());
        }
        return Ok(());
    }
    let t0 = Instant::now();
    let mut buf = Vec::new();
    let mut audio = Vec::new();
    let mut audio_total = 0usize;
    let mut last_speed = 1;
    for f in 1..=frames {
        let mut state = dwrc_psx::PadState::default();
        for (sf, b, d) in &script {
            if f >= *sf && f < sf + d {
                state.set(*b, true);
            }
        }
        state.buttons = mod_rt.filter_input(state.buttons);
        psx.bus.sio.pads[0].state = state;
        mod_rt.apply_speed(&mut psx);
        if psx.bus.spu.speed != last_speed {
            last_speed = psx.bus.spu.speed;
            println!("frame {f}: speed x{last_speed}");
        }
        frame_no.store(f, std::sync::atomic::Ordering::Relaxed);
        psx.run_frame();
        mod_rt.on_frame(&mut psx, f);
        write_texture_dumps(&mut psx, dump_dir.as_deref())?;
        for n in dwrc_runtime::savestate::handle_requests(&states, &mut psx, &mut mod_rt, &mut false).into_iter().chain(mod_rt.take_notices()) {
            println!("frame {f}: {n}");
        }
        psx.bus.spu.take_output(&mut audio);
        mod_rt.mix_audio(&mut audio);
        audio_total += audio.len();
        if wav.is_some() {
            all_audio.extend_from_slice(&audio);
        }
        if let Some(dir) = &shots {
            if f % every == 0 {
                let (w, h) = psx.bus.gpu.render_display(&mut buf);
                // Mods' images go on the console's picture (inside any widescreen
                // strips; with Widescreen UI, those near an edge follow it out).
                let inner = psx.bus.gpu.latched.width.min(w);
                let ui = psx.bus.gpu.widescreen_ui().is_some();
                for o in mod_rt.overlays() {
                    let m = (w - inner) / 2;
                    let left = if ui { (m as i32 + o.edge() * m as i32) as u32 } else { m };
                    o.paint_within(&mut buf, w, h, left, inner);
                }
                save_png(&dir.join(format!("frame_{f:06}.png")), w, h, &buf)?;
            }
        }
        audio.clear();
    }
    for (slot, path) in &card_paths {
        if let Some(c) = &psx.bus.sio.cards[*slot] {
            std::fs::write(path, &c.data)?;
        }
    }
    if flag(args, "--trace-bios") {
        print_bios_calls(&bios_calls.lock().unwrap());
    }
    if flag(args, "--pcs") {
        // Sample where the CPU spends time over a few frames.
        let mut hist: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
        for _ in 0..200000 {
            psx.run_cycles(57);
            *hist.entry(psx.cpu.pc).or_default() += 1;
        }
        let mut v: Vec<_> = hist.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        for (pc, n) in v.iter().take(12) {
            println!("pc {pc:08x} x{n}");
        }
        println!("dicr {:08x} irq {:03x}/{:03x} sr {:08x}", psx.bus.dma.read(0xF4), psx.bus.irq.stat, psx.bus.irq.mask, psx.cpu.cop0.sr);
    }
    let el = t0.elapsed().as_secs_f64();
    println!(
        "{} frames in {:.2}s ({:.1} fps), pc={:08x}, {} instructions, audio samples {}",
        frames,
        el,
        frames as f64 / el,
        psx.cpu.pc,
        psx.cpu.instructions,
        audio_total / 2
    );
    if let Some(w) = &wav {
        save_wav(w, &all_audio)?;
        let peak = all_audio.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
        let nonzero = all_audio.iter().filter(|s| **s != 0).count();
        println!("audio: peak {peak}, non-zero samples {nonzero}/{}", all_audio.len());
    }
    if let Some(dir) = &shots {
        save_vram(&dir.join("vram.png"), &psx)?;
    }
    // --dump-ram <file>: main RAM (2 MiB, or 8 with --ram-mib 8; from 0x80000000) at the end of the run.
    if let Some(p) = opt(args, "--dump-ram") {
        std::fs::write(p, &psx.bus.ram[..])?;
        println!("RAM written to {p}");
    }
    if flag(args, "--tty") && !psx.bus.tty.is_empty() {
        println!("--- TTY ---\n{}", psx.bus.tty);
    }
    let (g, di) = (&psx.bus.gpu, psx.bus.gpu.display_info());
    println!(
        "display: {}x{} from vram ({}, {}), lines {}..{}, h {}..{}, {}",
        di.width, di.height, di.x, di.y, g.v_start, g.v_end, g.h_start, g.h_end,
        if di.pal { "PAL" } else { "NTSC" }
    );
    println!("engine: {} {}", psx.engine_name(), psx.engine_report());
    Ok(())
}

/// `run … --serve`: keeps the console running under commands read from
/// stdin, one per line (for exploring a game step by step without
/// rebooting it). The `--input` script still applies, by frame number.
///
/// ```text
/// press <btn>[+<btn>…] <frames>   hold buttons (cross, start, l1, up, …)
/// wait <frames>                    run with nothing pressed
/// shot <file.png>                  save the current picture
/// ram <file>                       write main RAM (2 MiB from 0x80000000)
/// peek <addr> [bytes]              print memory in hex
/// poke8|poke16|poke32 <addr> <value>
/// key [shift+|ctrl+|alt+]<key>     a key press for mods (dwrc.on_key), e.g. key shift+1
/// savestate <slot> / loadstate <slot>
/// reset                            the console's reset button
/// pcs <frames> [lo hi]             sample where the CPU runs (optionally only lo..hi)
/// prof <frames> [ms] [BTN[+BTN]]   host time per frame (buttons held); lists frames slower than ms
/// cd                               what the CD-ROM drive is doing (mode, XA-ADPCM)
/// watch <addr> / unwatch           note each change of the word at addr (and the instruction) until unwatch
/// wav <file> <frames> [BTN[+BTN]]  run frames (buttons held) and save their audio
/// click <x> <y> [right]            a mouse click on the picture (display pixels); `wait` to let it act
/// mouse on|off                     mouse support (on with the first click)
/// frame                            print the frame number
/// quit
/// ```
/// Every command answers with a line starting `ok` or `err`; messages from
/// mods and save states follow it after ` | `.
fn serve(psx: &mut Psx, mods: &mut dwrc_mods::ModRuntime, script: &[(u64, Button, u64)], states: &dwrc_runtime::savestate::StateStore, ident: &dwrc_disc::Identification, dump_dir: Option<&Path>) -> Result<()> {
    use std::io::{BufRead, Write};
    let game = ident.game;
    // Mouse support, from the first `click` (or `mouse on`).
    let mouse: std::cell::RefCell<Option<dwrc_runtime::mouse::Mouse>> = std::cell::RefCell::new(None);
    let num = |s: &str| -> Result<u32> {
        let s = s.trim();
        Ok(match s.strip_prefix("0x") {
            Some(h) => u32::from_str_radix(h, 16)?,
            None => s.parse()?,
        })
    };
    let mut frame = 0u64;
    let mut audio = Vec::new();
    // The audio of the frames run while `wav` records.
    let recording: std::cell::RefCell<Option<Vec<i16>>> = std::cell::RefCell::new(None);
    // While `watch` is on: the address, its last value and the changes seen.
    let watching: std::cell::RefCell<Option<(u32, u32, Vec<String>)>> = std::cell::RefCell::new(None);
    let mut notes: Vec<String> = Vec::new();
    let mut step = |psx: &mut Psx, mods: &mut dwrc_mods::ModRuntime, held: &[Button], frame: &mut u64, notes: &mut Vec<String>| {
        *frame += 1;
        let mut state = dwrc_psx::PadState::default();
        for b in held {
            state.set(*b, true);
        }
        for (sf, b, d) in script {
            if *frame >= *sf && *frame < sf + d {
                state.set(*b, true);
            }
        }
        if let Some(m) = mouse.borrow_mut().as_mut() {
            state.buttons |= m.buttons();
        }
        state.buttons = mods.filter_input(state.buttons);
        psx.bus.sio.pads[0].state = state;
        mods.apply_speed(psx);
        if let Some((a, last, seen)) = watching.borrow_mut().as_mut() {
            // One instruction at a time, noting each change of the word at
            // `a` and the instruction that made it (exact with --engine interp).
            psx.bus.frame_done = false;
            while !psx.bus.frame_done {
                psx.run_cycles(1);
                let v = psx.bus.peek32(*a);
                if v != *last {
                    seen.push(format!("frame {}: {:08x} -> {:08x} at {:08x}", *frame, *last, v, psx.cpu.current_pc));
                    *last = v;
                }
            }
            psx.frame_count += 1;
        } else {
            psx.run_frame();
        }
        mods.on_frame(psx, *frame);
        if let Err(e) = write_texture_dumps(psx, dump_dir) {
            notes.push(format!("texture dump: {e:#}"));
        }
        notes.extend(dwrc_runtime::savestate::handle_requests(states, psx, mods, &mut false));
        notes.extend(mods.take_notices());
        if let Some(m) = mouse.borrow_mut().as_mut() {
            m.after_frame(psx);
        }
        audio.clear();
        psx.bus.spu.take_output(&mut audio);
        mods.mix_audio(&mut audio);
        if let Some(r) = recording.borrow_mut().as_mut() {
            r.extend_from_slice(&audio);
        }
    };
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line?;
        let w: Vec<&str> = line.split_whitespace().collect();
        let r: Result<String> = (|| match w.as_slice() {
            ["press", btns, n] => {
                let held = btns.split('+').map(|b| parse_button(b).context("unknown button")).collect::<Result<Vec<_>>>()?;
                for _ in 0..num(n)? {
                    step(psx, mods, &held, &mut frame, &mut notes);
                }
                Ok(format!("frame {frame}"))
            }
            ["wait", n] => {
                for _ in 0..num(n)? {
                    step(psx, mods, &[], &mut frame, &mut notes);
                }
                Ok(format!("frame {frame}"))
            }
            ["gpulog", n, path] => {
                // Every primitive drawn over N frames: frame, packet address, GP0 command,
                // x0 x1 y0 y1 (VRAM coordinates), drawing area x1 y1 x2 y2, CLUT<<16|texpage,
                // widescreen shift of the second pass ("-": none; "u" after it: a UI piece).
                use std::fmt::Write as _;
                let mut out = String::new();
                for _ in 0..num(n)? {
                    psx.bus.gpu.trace = Some(Vec::new());
                    step(psx, mods, &[], &mut frame, &mut notes);
                    let _ = writeln!(out, "{frame} display {} {}", psx.bus.gpu.display_x, psx.bus.gpu.display_y);
                    for p in psx.bus.gpu.trace.take().unwrap_or_default() {
                        let a = p.area;
                        let shift = p.shift.map_or("-".to_string(), |d| d.to_string()) + if p.ui { "u" } else { "" };
                        let _ = writeln!(out, "{frame} {:08x} {:02x} {} {} {} {} {} {} {} {} {:08x} {shift}", p.addr, p.op, p.x0, p.x1, p.y0, p.y1, a[0], a[1], a[2], a[3], p.tex);
                    }
                }
                std::fs::write(path, out)?;
                Ok(format!("frame {frame}"))
            }
            ["key", spec] => {
                let parts: Vec<&str> = spec.split('+').collect();
                let (key, held) = parts.split_last().context("key name")?;
                let has = |m: &str| held.iter().any(|h| h.eq_ignore_ascii_case(m));
                mods.on_key(psx, key, has("shift"), has("ctrl"), has("alt"));
                notes.extend(dwrc_runtime::savestate::handle_requests(states, psx, mods, &mut false));
                notes.extend(mods.take_notices());
                Ok(format!("key {key}"))
            }
            ["savestate", n] => {
                states.save(psx, num(n)?)?;
                Ok(format!("saved slot {n} at frame {frame}"))
            }
            ["widescreen", w, rest @ ..] => {
                let w = dwrc_runtime::config::Widescreen::parse(w).ok_or_else(|| anyhow::anyhow!("widescreen takes off, 16:9, 16:10 or 21:9 [ui]"))?;
                let ui = rest.first() == Some(&"ui");
                dwrc_runtime::widescreen::apply(psx, game, w, ui);
                Ok(format!("widescreen {}{}", w.label(), if ui { " with Widescreen UI" } else { "" }))
            }
            ["loadstate", n] => {
                dwrc_runtime::savestate::load_checked(states, psx, mods, num(n)?)?;
                if let Some(m) = mouse.borrow_mut().as_mut() {
                    m.reset();
                }
                Ok(format!("loaded slot {n}"))
            }
            ["reset"] => {
                psx.reset();
                if let Some(m) = mouse.borrow_mut().as_mut() {
                    m.reset();
                }
                Ok(format!("reset at frame {frame}"))
            }
            ["mouse", on] => {
                let mut m = mouse.borrow_mut();
                match (*on == "on", m.take()) {
                    (true, None) => *m = Some(dwrc_runtime::mouse::Mouse::new(psx, ident).context("no mouse rules for this game")?),
                    (true, old) => *m = old,
                    (false, Some(old)) => old.remove(psx),
                    (false, None) => {}
                }
                Ok(format!("mouse {on}"))
            }
            ["click", x, y, rest @ ..] => {
                let mut m = mouse.borrow_mut();
                if m.is_none() {
                    *m = Some(dwrc_runtime::mouse::Mouse::new(psx, ident).context("no mouse rules for this game")?);
                }
                let d = psx.bus.gpu.latched;
                let c = dwrc_runtime::mouse::Click { right: rest.first() == Some(&"right"), x: num(x)? as i32, y: num(y)? as i32, width: d.width as i32, height: d.height as i32 };
                m.as_mut().unwrap().click(c);
                Ok(format!("click {} {}{}", c.x, c.y, if c.right { " right" } else { "" }))
            }
            ["shot", path] => {
                let mut buf = Vec::new();
                let (wd, ht) = psx.bus.gpu.render_display(&mut buf);
                let inner = psx.bus.gpu.latched.width.min(wd);
                let ui = psx.bus.gpu.widescreen_ui().is_some();
                for o in mods.overlays() {
                    let m = (wd - inner) / 2;
                    let left = if ui { (m as i32 + o.edge() * m as i32) as u32 } else { m };
                    o.paint_within(&mut buf, wd, ht, left, inner);
                }
                save_png(Path::new(path), wd, ht, &buf)?;
                Ok(format!("{path} {wd}x{ht}"))
            }
            ["ram", path] => {
                std::fs::write(path, &psx.bus.ram[..])?;
                Ok(path.to_string())
            }
            ["vram", path] => {
                let bytes: Vec<u8> = psx.bus.gpu.vram.iter().flat_map(|p| p.to_le_bytes()).collect();
                std::fs::write(path, bytes)?;
                Ok(path.to_string())
            }
            ["peek", a, rest @ ..] => {
                let a = num(a)?;
                let n = rest.first().map(|n| num(n)).transpose()?.unwrap_or(16);
                Ok((0..n).map(|i| format!("{:02x}", psx.bus.peek8(a + i))).collect::<Vec<_>>().join(" "))
            }
            ["poke8", a, v] => {
                psx.bus.poke8(num(a)?, num(v)? as u8);
                Ok(String::new())
            }
            ["poke16", a, v] => {
                psx.bus.poke16(num(a)?, num(v)? as u16);
                Ok(String::new())
            }
            ["poke32", a, v] => {
                psx.bus.poke32(num(a)?, num(v)?);
                Ok(String::new())
            }
            ["prof", n, rest @ ..] => {
                // Host time per frame over n frames: the frames slower than
                // the threshold (ms, default 12), with the time spent
                // translating code in them.
                let thr: f64 = rest.first().map(|t| t.parse()).transpose()?.unwrap_or(12.0);
                let held = match rest.get(1) {
                    Some(b) => b.split('+').map(|b| parse_button(b).context("unknown button")).collect::<Result<Vec<_>>>()?,
                    None => Vec::new(),
                };
                let (mut total, mut worst, mut slow) = (0.0f64, 0.0f64, Vec::new());
                let n = num(n)?;
                for _ in 0..n {
                    let (t0, c0) = (std::time::Instant::now(), psx.engine_translate_ms());
                    step(psx, mods, &held, &mut frame, &mut notes);
                    let (dt, dc) = (t0.elapsed().as_secs_f64() * 1000.0, psx.engine_translate_ms() - c0);
                    total += dt;
                    worst = worst.max(dt);
                    if dt > thr {
                        slow.push(format!("{frame}:{dt:.1}ms(translate {dc:.1})"));
                    }
                }
                Ok(format!("{n} frames, avg {:.2} ms, worst {worst:.1} ms; slow: {}", total / n.max(1) as f64, slow.join(" ")))
            }
            ["pcs", n, rest @ ..] => {
                // Where the CPU spends its time over n frames (the PC sampled
                // every 57 cycles), optionally only between two addresses.
                let (lo, hi) = match rest {
                    [a, b] => (num(a)?, num(b)?),
                    _ => (0, u32::MAX),
                };
                let mut hist: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
                let end = psx.frame_count + num(n)? as u64;
                while psx.frame_count < end {
                    let f = psx.frame_count;
                    while psx.frame_count == f {
                        psx.run_cycles(57);
                        if (lo..hi).contains(&psx.cpu.pc) {
                            *hist.entry(psx.cpu.pc).or_default() += 1;
                        }
                        if psx.bus.frame_done {
                            psx.bus.frame_done = false;
                            psx.frame_count += 1;
                        }
                    }
                    frame += 1;
                }
                let mut v: Vec<_> = hist.into_iter().collect();
                v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
                Ok(v.iter().take(40).map(|(pc, n)| format!("{pc:08x}:{n}")).collect::<Vec<_>>().join(" "))
            }
            ["cd"] => Ok(psx.bus.cdrom.describe()),
            ["watch", a] => {
                let a = num(a)?;
                *watching.borrow_mut() = Some((a, psx.bus.peek32(a), Vec::new()));
                Ok(format!("watching {a:08x}"))
            }
            ["unwatch"] => {
                let seen = watching.borrow_mut().take().map(|w| w.2).unwrap_or_default();
                Ok(if seen.is_empty() { "no change".to_string() } else { seen.join(" | ") })
            }
            ["wav", path, n, rest @ ..] => {
                let held = match rest.first() {
                    Some(b) => b.split('+').map(|b| parse_button(b).context("unknown button")).collect::<Result<Vec<_>>>()?,
                    None => Vec::new(),
                };
                *recording.borrow_mut() = Some(Vec::new());
                for _ in 0..num(n)? {
                    step(psx, mods, &held, &mut frame, &mut notes);
                }
                let samples = recording.borrow_mut().take().unwrap_or_default();
                save_wav(Path::new(path), &samples)?;
                Ok(format!("{path}: {:.2} s", samples.len() as f64 / 2.0 / 44100.0))
            }
            ["frame"] => Ok(format!("frame {frame}")),
            ["quit"] => Err(anyhow::anyhow!("quit")),
            [] => Ok(String::new()),
            _ => Err(anyhow::anyhow!("unknown command")),
        })();
        let extra = if notes.is_empty() { String::new() } else { format!(" | {}", std::mem::take(&mut notes).join(" | ")) };
        match r {
            Ok(s) => writeln!(out, "ok {s}{extra}")?,
            Err(e) if e.to_string() == "quit" => break,
            Err(e) => writeln!(out, "err {e:#}")?,
        }
        out.flush()?;
    }
    Ok(())
}

/// Writes the uploads dumped since the last call (`--dump-textures`).
fn write_texture_dumps(psx: &mut Psx, dir: Option<&Path>) -> Result<()> {
    let Some(dir) = dir else { return Ok(()) };
    for d in psx.bus.gpu.take_texture_dumps() {
        let path = dir.join(d.file_name());
        if path.exists() {
            continue;
        }
        let mut enc = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(&path)?), d.width, d.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()?.write_image_data(&d.rgba)?;
    }
    Ok(())
}

fn save_png(path: &Path, w: u32, h: u32, argb: &[u32]) -> Result<()> {
    let f = std::fs::File::create(path)?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut wr = enc.write_header()?;
    let mut data = Vec::with_capacity((w * h * 3) as usize);
    for p in argb {
        data.push((p >> 16) as u8);
        data.push((p >> 8) as u8);
        data.push(*p as u8);
    }
    wr.write_image_data(&data)?;
    Ok(())
}

fn print_bios_calls(calls: &std::collections::BTreeMap<(u32, u32), (u64, u64, u32)>) {
    println!("BIOS functions called by the game (table:function  calls  first frame  example caller):");
    for ((t, n), (count, first, ra)) in calls.iter() {
        println!("  {t:02X}:{n:02X}  {count:>9}  {first:>6}  {ra:08x}");
    }
}

fn save_wav(path: &Path, samples: &[i16]) -> Result<()> {
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    let data_len = (samples.len() * 2) as u32;
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&44100u32.to_le_bytes());
    out.extend_from_slice(&(44100u32 * 4).to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    std::fs::write(path, out)?;
    Ok(())
}

fn save_vram(path: &Path, psx: &Psx) -> Result<()> {
    let v: Vec<u32> = psx.bus.gpu.vram.iter().map(|&c| dwrc_psx::gpu::rgb15_to_argb(c)).collect();
    save_png(path, 1024, 512, &v)
}

fn disasm(args: &[String]) -> Result<()> {
    let data = std::fs::read(&args[0])?;
    let exe = PsxExe::parse(&data)?;
    let addr = u32::from_str_radix(args[1].trim_start_matches("0x"), 16)?;
    let count: u32 = args[2].parse()?;
    for i in 0..count {
        let a = addr + i * 4;
        let off = (a - exe.load_addr) as usize;
        if off + 4 > exe.text.len() {
            break;
        }
        let w = u32::from_le_bytes(exe.text[off..off + 4].try_into().unwrap());
        println!("{a:08x}: {w:08x}  {}", dwrc_mips::disasm(a, dwrc_mips::Instr(w)));
    }
    Ok(())
}

fn inspect(path: PathBuf) -> Result<()> {
    let mut disc = Disc::open(&path)?;
    for t in disc.tracks() {
        println!("track {:02} {:?} start {} len {}", t.number, t.kind, t.start_msf(), t.length);
    }
    let fs = IsoFs::mount(&mut disc)?;
    println!("volume '{}' system '{}' sectors {}", fs.volume_id, fs.system_id, fs.volume_sectors);
    if let Some(id) = dwrc_disc::identify(&mut disc)? {
        println!("identified: {:?}", id);
    } else {
        println!("not identified");
    }
    for (p, e) in fs.walk(&mut disc)? {
        println!("{:>8} {:>10} {}{}", e.lba, e.size, p, if e.is_dir { "/" } else { "" });
    }
    if let Some(cnf) = fs.find(&mut disc, "SYSTEM.CNF")? {
        let text = String::from_utf8_lossy(&fs.read(&mut disc, &cnf)?).to_string();
        println!("--- SYSTEM.CNF ---\n{text}");
        let kv = dwrc_disc::iso9660::parse_system_cnf(&text);
        if let Some((_, b)) = kv.iter().find(|(k, _)| k == "BOOT") {
            let bp = dwrc_disc::iso9660::boot_path(b);
            if let Some(e) = fs.find(&mut disc, &bp)? {
                let exe = PsxExe::parse(&fs.read(&mut disc, &e)?)?;
                println!(
                    "exe {}: pc={:08x} gp={:08x} load={:08x} size={:#x} bss={:08x}+{:#x} sp={:08x} marker='{}'",
                    bp, exe.pc, exe.gp, exe.load_addr, exe.text_size, exe.bss_addr, exe.bss_size, exe.sp_base, exe.region_marker
                );
            }
        }
    }
    Ok(())
}

fn data_paths(args: &[String]) -> dwrc_runtime::Paths {
    match opt(args, "--data") {
        Some(d) => dwrc_runtime::Paths::at(d),
        None => dwrc_runtime::Paths::detect(),
    }
}

/// Mod authoring and management commands.
fn mod_cmd(args: &[String]) -> Result<()> {
    let arg = |i: usize, what: &str| args.get(i).cloned().with_context(|| format!("missing {what}"));
    match args.first().map(String::as_str) {
        Some("validate") => {
            let dir = PathBuf::from(arg(1, "mod folder")?);
            let m = dwrc_mods::ModManifest::load(&dir.join("mod.toml"))?;
            let problems = m.validate(&dir);
            let i = &m.info;
            println!("{} ({}) v{} for {}", i.name, i.id, i.version, i.games().iter().map(|g| g.slug()).collect::<Vec<_>>().join(", "));
            for n in m.notes() {
                println!("  note: {n}");
            }
            for p in &problems {
                println!("  ERROR: {p}");
            }
            if !problems.is_empty() {
                bail!("{} problem(s)", problems.len());
            }
            println!("ok");
            Ok(())
        }
        Some("pack") => {
            let dir = PathBuf::from(arg(1, "mod folder")?);
            let out = opt(args, "--out").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
            let zip = dwrc_mods::package::pack(&dir, &out)?;
            println!("{}", zip.display());
            Ok(())
        }
        Some("install") => {
            let zip = PathBuf::from(arg(1, "zip file")?);
            let paths = data_paths(args);
            paths.ensure()?;
            let opts = dwrc_mods::package::InstallOptions { expect_id: None, replace: flag(args, "--replace") };
            let r = dwrc_mods::package::install_zip(&zip, &paths.user_mods_root(), &opts)?;
            let mut cfg = dwrc_runtime::Config::load(&paths);
            if r.replaced.is_none() {
                cfg.mods.note_installed(&r.id, &r.manifest.info.games());
            }
            cfg.save(&paths)?;
            match &r.replaced {
                Some(old) => println!("{} v{} installed (replaced v{old}) in {}", r.name, r.version, r.dir.display()),
                None => println!("{} v{} installed in {}", r.name, r.version, r.dir.display()),
            }
            Ok(())
        }
        Some("list") => {
            let paths = data_paths(args);
            let cfg = dwrc_runtime::Config::load(&paths);
            let all = dwrc_runtime::installed_mods(&paths);
            for id in cfg.mods.load_order(all.iter().map(|m| m.id())) {
                let m = all.iter().find(|m| m.id() == id).unwrap();
                let on: Vec<&str> = dwrc_disc::GameId::ALL.into_iter().filter(|g| cfg.mods.is_enabled(*g, m.id())).map(|g| g.slug()).collect();
                println!(
                    "{:<24} v{:<10} {:<8} on: {}{}",
                    m.id(),
                    m.version(),
                    if m.source == dwrc_mods::ModSource::User { "user" } else { "bundled" },
                    if on.is_empty() { "-".to_string() } else { on.join(",") },
                    if m.problems.is_empty() { String::new() } else { format!("  ERRORS: {}", m.problems.join("; ")) }
                );
            }
            Ok(())
        }
        Some("index") => {
            let src = dwrc_modhub::index::resolve_source(&arg(1, "index")?).map_err(|e| anyhow::anyhow!(e))?;
            let hub = dwrc_modhub::Hub::new(std::env::temp_dir().join("dwrc-cli-modhub"));
            let f = hub.fetch_index(&src, true);
            println!("feed: {}", src.feed);
            if let Some(e) = &f.error {
                println!("error: {e}");
            }
            for e in f.index.map(|i| i.mods).unwrap_or_default() {
                println!("{:<24} v{:<10} {:<10} {}", e.id, e.display_version(), e.games.join(","), e.install_url().unwrap_or_else(|w| format!("({w})")));
            }
            Ok(())
        }
        Some("releases") => {
            let repo = dwrc_mods::parse_github_repo(&arg(1, "owner/repo")?).context("not a GitHub repository")?;
            let hub = dwrc_modhub::Hub::new(std::env::temp_dir().join("dwrc-cli-modhub"));
            let f = hub.fetch_releases(&repo, &arg(2, "mod id")?, true);
            if let Some(e) = &f.error {
                println!("error: {e}");
            }
            for r in &f.releases {
                println!("v{:<10} {:<11} {}{}", r.version, r.published.as_deref().unwrap_or(""), r.zip.name, if r.prerelease { "  (pre-release)" } else { "" });
            }
            Ok(())
        }
        _ => bail!("mod commands: validate, pack, install, list, index, releases"),
    }
}
