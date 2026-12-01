//! Resetting the console is like starting it: the frames after a reset are
//! bit-identical to a console's first frames, on both CPU engines and
//! whatever was going on before. Runs on the built-in BIOS, without game data.

use dwrc_psx::memcard::MemoryCard;
use dwrc_psx::{Psx, VideoStandard};
use dwrc_runtime::bios::BUILTIN_BIOS;

fn console(recompiled: bool) -> Psx {
    let mut psx = Psx::new(BUILTIN_BIOS, VideoStandard::Ntsc);
    if recompiled {
        psx.set_engine(dwrc_recomp::new_engine(dwrc_recomp::Mode::Native));
    }
    psx.bus.sio.cards[0] = Some(MemoryCard::new_formatted());
    psx
}

fn play(psx: &mut Psx, n: usize) -> Vec<u8> {
    let mut audio = Vec::new();
    for _ in 0..n {
        psx.run_frame();
        psx.bus.spu.take_output(&mut audio);
    }
    let mut out: Vec<u8> = audio.iter().flat_map(|s| s.to_le_bytes()).collect();
    psx.frame_count = 0;
    out.extend(psx.save_state());
    out
}

fn reset_is_a_fresh_start(recompiled: bool) {
    let mut fresh = console(recompiled);
    let first = play(&mut fresh, 90);
    for stop in [1u64, 250_000, 1_000_003, 7_654_321, 40_000_000, 90_000_001] {
        let mut psx = console(recompiled);
        psx.run_cycles(stop);
        psx.reset();
        let again = play(&mut psx, 90);
        assert_eq!(again.len(), first.len(), "reset after {stop} cycles, recompiled = {recompiled}");
        let same = again.iter().zip(&first).position(|(a, b)| a != b);
        assert_eq!(same, None, "reset after {stop} cycles differs, recompiled = {recompiled}");
        assert_eq!(psx.bus.cycles, fresh.bus.cycles);
    }
}

#[test]
fn reset_interpreter() {
    reset_is_a_fresh_start(false);
}

#[test]
fn reset_recompiler() {
    reset_is_a_fresh_start(true);
}

/// Fast boot skips the BIOS logo after a reset too (its hook is gone once it
/// ran, and a reset used to leave it so).
#[test]
fn reset_arms_fast_boot_again() {
    let exe = dwrc_disc::PsxExe {
        pc: 0x8001_0000,
        gp: 0,
        load_addr: 0x8001_0000,
        text_size: 4,
        bss_addr: 0,
        bss_size: 0,
        sp_base: 0x801F_FF00,
        sp_offset: 0,
        region_marker: String::new(),
        text: vec![0; 4],
    };
    let mut psx = console(false);
    psx.reset();
    assert!(!psx.fast_boot_pending(), "armed without being asked for");
    psx.enable_fast_boot(exe);
    psx.set_fast_boot_pending(false); // as when the hook has run
    psx.reset();
    assert!(psx.fast_boot_pending());
}
