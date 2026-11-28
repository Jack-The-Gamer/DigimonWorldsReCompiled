//! Replacement textures from mods' `textures/` folders (see
//! `dwrc_psx::gpu::TexturePack`: drawn instead of the game's on the host
//! only; the console's VRAM never changes).

use dwrc_psx::gpu::{rgba_to_texels, TextureImage, TexturePack};
use std::path::Path;
use std::sync::Arc;

/// Largest replacement picture: a whole VRAM upload at 4 bits per texel.
const MAX_SIDE: u32 = 4096;
const MAX_FILE: u64 = 32 << 20;

/// Adds the pictures in `dir` (`<16 hex digits>.png`, the upload key) to
/// `pack`, over what is there. Returns how many, and the problems.
pub fn load_dir(dir: &Path, pack: &mut TexturePack) -> (usize, Vec<String>) {
    let (mut n, mut problems) = (0, Vec::new());
    let Ok(entries) = std::fs::read_dir(dir) else { return (0, problems) };
    let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else { continue };
        if p.extension().is_none_or(|e| !e.eq_ignore_ascii_case("png")) {
            continue;
        }
        let Some(key) = (stem.len() == 16).then(|| u64::from_str_radix(stem, 16).ok()).flatten() else {
            problems.push(format!("{}: a replacement texture is named by its upload key (16 hex digits, as dumped)", p.display()));
            continue;
        };
        match crate::overlay::load_png_within(&p, MAX_FILE, MAX_SIDE) {
            Ok(img) => {
                pack.images.insert(key, Arc::new(TextureImage { width: img.width, height: img.height, texels: rgba_to_texels(&img.rgba) }));
                n += 1;
            }
            Err(e) => problems.push(format!("{e:#}")),
        }
    }
    (n, problems)
}
