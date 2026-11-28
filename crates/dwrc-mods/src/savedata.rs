//! Per-save side files: mod data kept beside a game's own saves.
//!
//! A game's save holds what the game had room for, and nothing a mod adds
//! (a new Digimon raised, a moved table in a development console's RAM).
//! So the save stays exactly the game's, a valid save on any console, and
//! what the mods add goes in a side file next to the memory card, tied to
//! that one save by its contents:
//!
//! * The card's sector writes are followed. When the game starts writing,
//!   the mods' per-save data is taken (`Saving`: the game gathered its own
//!   data a moment ago, and nothing runs meanwhile but the save). Once the
//!   writes have been quiet for a moment, the sectors written in each file
//!   are hashed one by one and the data is stored with those hashes as
//!   `<card>.mods/<file>/<key>.json`.
//! * The card's sector reads are followed too. When the game has read back
//!   (nearly) every sector a side file names, unchanged, that save is being
//!   loaded (`Loaded`, at once). When a burst of reads ends, a file read through
//!   further than a save list reads (its name, icon and summary) is
//!   `Loaded` with the side file covering at least half of what was read
//!   (a game reading back less than it wrote), or with none (a save made
//!   without the mods).
//!
//! A game may keep several saves in one file (Digimon World 2003: three in
//! one 4-block file, each 78 sectors, written and read on their own); the
//! sectors are what count. A card copied elsewhere keeps its saves; only
//! the mods' extras stay behind. Side files of earlier versions of a save
//! are kept (the newest [`KEEP`] per file), for a card restored from a copy.

use dwrc_psx::memcard::{CardFile, MemoryCard};
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// Side files kept per save file name.
pub const KEEP: usize = 8;
/// Frames without a card write after which a save is complete.
const WRITE_QUIET: u32 = 90;
/// Frames without a card read after which a burst of reads is over.
const READ_QUIET: u32 = 30;
/// Sectors of one file a burst of reads must reach to be a load rather than
/// a save list (Digimon World 2003's list reads 2 per save).
const MIN_LOAD_SECTORS: usize = 8;
/// The card's write test frame, written by the BIOS when it checks a card.
const WRITE_TEST_SECTOR: u16 = 63;

/// What happened to a save.
#[derive(Debug, Clone, PartialEq)]
pub enum SaveEvent {
    /// The game started writing to card `card` (0 or 1): take the mods'
    /// data now.
    Saving { card: usize },
    /// A save was written to `file`: store what was taken at `Saving` with
    /// the hashes of the sectors written (by sector number within the file).
    Saved { card: usize, file: String, sectors: BTreeMap<u16, String> },
    /// A save was read: `data` is its side file (`None`: none).
    Loaded { card: usize, file: String, data: Option<SideFile> },
}

/// One side file: every mod's data for one save.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SideFile {
    /// The game's save file it belongs to.
    pub file: String,
    /// SHA-1 of the sectors below, in hex (the side file's name).
    pub key: String,
    /// When it was written (seconds since 1970).
    #[serde(default)]
    pub written: u64,
    /// The sectors the game wrote for this save (by number within the file)
    /// and the start of each one's SHA-1, in hex.
    pub sectors: BTreeMap<u16, String>,
    /// Per mod id.
    #[serde(default)]
    pub mods: HashMap<String, ModSaveData>,
}

/// One mod's data for one save.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ModSaveData {
    /// `dwrc.save_data`.
    #[serde(default)]
    pub data: serde_json::Value,
    /// RAM ranges (`dwrc.save_ram`): address and the bytes, zlib-compressed, in hex.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ram: Vec<(u32, String)>,
}

impl ModSaveData {
    /// Packs RAM bytes for `ram`.
    pub fn pack(bytes: &[u8]) -> String {
        use std::io::Write;
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        let _ = z.write_all(bytes);
        hex::encode(z.finish().unwrap_or_default())
    }

    /// Unpacks RAM bytes from `ram` (at most `limit` bytes).
    pub fn unpack(s: &str, limit: usize) -> Option<Vec<u8>> {
        use std::io::Read;
        let z = hex::decode(s).ok()?;
        let mut out = Vec::new();
        flate2::read::ZlibDecoder::new(&z[..]).take(limit as u64 + 1).read_to_end(&mut out).ok()?;
        (out.len() <= limit).then_some(out)
    }
}

/// Follows one card.
#[derive(Default)]
struct Watch {
    /// Where its side files go (`<card>.mods`); `None`: not stored.
    dir: Option<PathBuf>,
    /// Side files read so far, per save file name.
    known: HashMap<String, Vec<SideFile>>,
    /// Sectors written in this save (`None`: not saving), and frames since
    /// the last write.
    writing: Option<(BTreeSet<u16>, u32)>,
    /// Sectors read since the last write, frames since the last read.
    read: BTreeSet<u16>,
    read_quiet: u32,
    /// Files reported loaded in this burst of reads (each once).
    loaded: Vec<String>,
}

impl Watch {
    /// The side files for save file `name`.
    fn sides(&mut self, name: &str) -> &[SideFile] {
        let dir = self.dir.as_deref().map(|d| d.join(safe_name(name)));
        self.known.entry(name.to_string()).or_insert_with(|| dir.map(|d| read_dir(&d).map(|(_, s)| s).filter(|s| s.file == name).collect()).unwrap_or_default())
    }
}

/// Follows both memory cards' saves.
#[derive(Default)]
pub struct SaveFiles {
    watch: [Watch; 2],
}

impl SaveFiles {
    /// Stores card `card`'s side files in `<card path>.mods` (`None`: kept nowhere).
    pub fn set_card_path(&mut self, card: usize, path: Option<&Path>) {
        let w = &mut self.watch[card];
        w.dir = path.map(|p| {
            let mut s = p.as_os_str().to_owned();
            s.push(".mods");
            PathBuf::from(s)
        });
        w.known.clear();
    }

    /// Where card `card`'s side files go.
    pub fn dir(&self, card: usize) -> Option<&Path> {
        self.watch[card].dir.as_deref()
    }

    /// Takes what the cards did since the last call (once per frame).
    pub fn poll(&mut self, cards: &mut [Option<MemoryCard>; 2]) -> Vec<SaveEvent> {
        let mut out = Vec::new();
        for (i, slot) in cards.iter_mut().enumerate() {
            let Some(card) = slot else { continue };
            card.track = true;
            let w = &mut self.watch[i];
            let acc = std::mem::take(&mut card.accesses);
            let (mut wrote, mut read) = (false, false);
            for a in acc.iter().filter(|a| !(a.write && a.sector == WRITE_TEST_SECTOR)) {
                if a.write {
                    wrote = true;
                    let (set, quiet) = w.writing.get_or_insert_with(|| {
                        out.push(SaveEvent::Saving { card: i });
                        (BTreeSet::new(), 0)
                    });
                    set.insert(a.sector);
                    *quiet = 0;
                    // What was read before may be another save now.
                    w.read.clear();
                    w.loaded.clear();
                } else if w.writing.is_none() && a.sector >= 64 {
                    // Reads while saving are the game checking what it wrote.
                    read = true;
                    w.read.insert(a.sector);
                }
            }
            if let Some((set, quiet)) = &mut w.writing {
                if !wrote {
                    *quiet += 1;
                }
                if *quiet >= WRITE_QUIET {
                    let set = std::mem::take(set);
                    w.writing = None;
                    log::debug!("card {}: wrote sectors {}", i + 1, ranges(&set));
                    for f in card.files() {
                        let sectors: BTreeMap<u16, String> = within(&f, &set).map(|(k, s)| (k, sector_hash(&card.data, s))).collect();
                        if !sectors.is_empty() {
                            out.push(SaveEvent::Saved { card: i, file: f.name, sectors });
                        }
                    }
                }
                continue;
            }
            if read {
                w.read_quiet = 0;
                // (Nearly) every sector of a side file read back, unchanged: loaded at once.
                for f in card.files() {
                    if w.loaded.contains(&f.name) {
                        continue;
                    }
                    let got: BTreeSet<u16> = within(&f, &w.read).map(|(k, _)| k).collect();
                    if got.is_empty() {
                        continue;
                    }
                    let data = &card.data;
                    let full = w.sides(&f.name).iter().filter(|s| nearly_all(s, &got) && same_within(data, &f, s, &got)).max_by_key(|s| (s.sectors.len(), s.written)).cloned();
                    if let Some(side) = full {
                        w.loaded.push(f.name.clone());
                        out.push(SaveEvent::Loaded { card: i, file: f.name, data: Some(side) });
                    }
                }
            } else if !w.read.is_empty() {
                w.read_quiet += 1;
                if w.read_quiet >= READ_QUIET {
                    log::debug!("card {}: read sectors {}", i + 1, ranges(&w.read));
                    let read = std::mem::take(&mut w.read);
                    for f in card.files() {
                        let got: BTreeSet<u16> = within(&f, &read).map(|(k, _)| k).collect();
                        if got.len() < MIN_LOAD_SECTORS || w.loaded.contains(&f.name) {
                            continue;
                        }
                        // Read back in part: the side file covering at least half of what was read.
                        let data = &card.data;
                        let part = w
                            .sides(&f.name)
                            .iter()
                            .filter(|s| {
                                let overlap = s.sectors.keys().filter(|k| got.contains(k)).count();
                                overlap * 2 >= got.len().min(s.sectors.len()) && overlap >= MIN_LOAD_SECTORS.min(s.sectors.len()) && same_within(data, &f, s, &got)
                            })
                            .max_by_key(|s| (s.sectors.keys().filter(|k| got.contains(k)).count(), s.written))
                            .cloned();
                        out.push(SaveEvent::Loaded { card: i, file: f.name, data: part });
                    }
                    w.loaded.clear();
                }
            }
        }
        out
    }

    /// Stores `side` as card `card`'s side file for its save (filling in its
    /// key), and forgets all but the newest [`KEEP`] for that file.
    pub fn store(&mut self, card: usize, side: &mut SideFile) -> anyhow::Result<PathBuf> {
        let w = &mut self.watch[card];
        let dir = w.dir.as_deref().ok_or_else(|| anyhow::anyhow!("no folder for card {}'s side files", card + 1))?.join(safe_name(&side.file));
        let mut h = Sha1::new();
        for (k, v) in &side.sectors {
            h.update(k.to_le_bytes());
            h.update(v.as_bytes());
        }
        side.key = hex::encode(h.finalize());
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{}.json", side.key));
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(side)?)?;
        std::fs::rename(&tmp, &path)?;
        let mut all: Vec<(u64, PathBuf)> = read_dir(&dir).filter(|(p, _)| *p != path).map(|(p, s)| (s.written, p)).collect();
        all.sort();
        let extra = (all.len() + 1).saturating_sub(KEEP);
        for (_, p) in all.into_iter().take(extra) {
            let _ = std::fs::remove_file(p);
        }
        w.known.remove(&side.file);
        Ok(path)
    }
}

/// The sectors of `set` that are `f`'s, with their numbers within the file.
fn within<'a>(f: &'a CardFile, set: &'a BTreeSet<u16>) -> impl Iterator<Item = (u16, u16)> + 'a {
    f.blocks.iter().enumerate().flat_map(|(n, &b)| (0..64u16).map(move |k| (n as u16 * 64 + k, b as u16 * 64 + k))).filter(|(_, s)| set.contains(s))
}

/// Card sector `k` of file `f` (by number within the file).
fn file_sector(f: &CardFile, k: u16) -> Option<u16> {
    f.blocks.get(k as usize / 64).map(|&b| b as u16 * 64 + k % 64)
}

/// The start of a sector's SHA-1, in hex.
fn sector_hash(data: &[u8], sector: u16) -> String {
    let at = sector as usize * 128;
    hex::encode(&Sha1::digest(&data[at..at + 128])[..8])
}

/// Whether `got` holds at least 90% of `side`'s sectors (a save also writes
/// a summary its load doesn't read again: Digimon World 2003 writes 2 more
/// sectors than the 78 it reads), and at least `MIN_LOAD_SECTORS` of them.
fn nearly_all(side: &SideFile, got: &BTreeSet<u16>) -> bool {
    let n = side.sectors.keys().filter(|k| got.contains(k)).count();
    n * 10 >= side.sectors.len() * 9 && n >= MIN_LOAD_SECTORS.min(side.sectors.len())
}

/// The sectors of `side` among `got` as they were written.
fn same_within(data: &[u8], f: &CardFile, side: &SideFile, got: &BTreeSet<u16>) -> bool {
    side.sectors.iter().filter(|(k, _)| got.contains(k)).all(|(&k, h)| file_sector(f, k).is_some_and(|s| sector_hash(data, s) == *h))
}

/// `1-3 64-141` (for the log).
fn ranges(set: &BTreeSet<u16>) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut it = set.iter().copied().peekable();
    while let Some(a) = it.next() {
        let mut b = a;
        while it.peek() == Some(&(b + 1)) {
            b = it.next().unwrap();
        }
        out.push(if a == b { a.to_string() } else { format!("{a}-{b}") });
    }
    out.join(" ")
}

/// A file name usable as a folder name on every system.
fn safe_name(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '_' }).collect();
    if s.is_empty() || s.starts_with('.') {
        format!("_{s}")
    } else {
        s
    }
}

fn read_dir(dir: &Path) -> impl Iterator<Item = (PathBuf, SideFile)> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| {
        let p = e.path();
        if p.extension().is_none_or(|x| x != "json") {
            return None;
        }
        let s: SideFile = serde_json::from_slice(&std::fs::read(&p).ok()?).ok()?;
        Some((p, s))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use dwrc_psx::memcard::CardAccess;

    /// A card with one 4-block file `BESLES-03936DMW3-EUR` in blocks 1-4.
    fn card_with_file(fill: u8) -> MemoryCard {
        let mut c = MemoryCard::new_formatted();
        for b in 1..=4usize {
            let f = &mut c.data[b * 128..b * 128 + 128];
            f[0] = match b {
                1 => 0x51,
                4 => 0x53,
                _ => 0x52,
            };
            f[4..8].copy_from_slice(&(if b == 1 { 32768u32 } else { 0 }).to_le_bytes());
            f[8..10].copy_from_slice(&(if b == 4 { 0xFFFF } else { b as u16 }).to_le_bytes());
            if b == 1 {
                f[10..30].copy_from_slice(b"BESLES-03936DMW3-EUR");
            }
        }
        for s in 64..320 {
            c.data[s * 128..s * 128 + 128].fill(fill.wrapping_add(s as u8));
        }
        c
    }

    fn run(sf: &mut SaveFiles, cards: &mut [Option<MemoryCard>; 2], acc: &[CardAccess], frames: u32) -> Vec<SaveEvent> {
        cards[0].as_mut().unwrap().accesses.extend_from_slice(acc);
        let mut ev = sf.poll(cards);
        for _ in 0..frames {
            ev.extend(sf.poll(cards));
        }
        ev
    }

    fn sectors(r: std::ops::Range<u16>, write: bool) -> Vec<CardAccess> {
        r.map(|sector| CardAccess { sector, write }).collect()
    }

    /// Writes `range` as a save (changing its bytes first) and stores a side file.
    fn save(sf: &mut SaveFiles, cards: &mut [Option<MemoryCard>; 2], range: std::ops::Range<u16>, tag: u8, written: u64) -> SideFile {
        let c = cards[0].as_mut().unwrap();
        for s in range.clone() {
            c.data[s as usize * 128] = tag;
        }
        let mut w = sectors(WRITE_TEST_SECTOR..WRITE_TEST_SECTOR + 1, true);
        w.extend(sectors(range, true));
        let ev = run(sf, cards, &w, WRITE_QUIET + 1);
        assert_eq!(ev[0], SaveEvent::Saving { card: 0 });
        let SaveEvent::Saved { sectors, file, .. } = &ev[1] else { panic!("{ev:?}") };
        let mut side = SideFile { file: file.clone(), sectors: sectors.clone(), written, ..Default::default() };
        side.mods.insert("m".into(), ModSaveData { data: serde_json::json!({ "tag": tag }), ram: vec![(0x8020_0000, ModSaveData::pack(&[tag; 3]))] });
        sf.store(0, &mut side).unwrap();
        side
    }

    #[test]
    fn saves_are_matched_by_their_sectors() {
        let dir = std::env::temp_dir().join(format!("dwrc-savedata-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut sf = SaveFiles::default();
        sf.set_card_path(0, Some(&dir.join("card1.mcd")));
        let mut cards = [Some(card_with_file(1)), None];
        // Two saves in one file, as Digimon World 2003 keeps them (78 sectors each).
        let a = save(&mut sf, &mut cards, 70..148, 0xAA, 1);
        let b = save(&mut sf, &mut cards, 148..226, 0xBB, 2);
        assert_eq!(b.sectors.keys().next(), Some(&84)); // card sector 148 = block 2, sector 20
        // A save list reads a little of each: nothing.
        let mut list = sectors(68..70, false);
        list.extend(sectors(146..148, false));
        assert!(run(&mut sf, &mut cards, &list, READ_QUIET + 1).is_empty());
        // Loading the second reads it back: loaded with its side file at once, and once.
        let ev = run(&mut sf, &mut cards, &sectors(148..226, false), 0);
        assert_eq!(ev, vec![SaveEvent::Loaded { card: 0, file: b.file.clone(), data: Some(b.clone()) }]);
        assert!(run(&mut sf, &mut cards, &[], READ_QUIET + 1).is_empty());
        assert_eq!(ModSaveData::unpack(&b.mods["m"].ram[0].1, 16).unwrap(), vec![0xBB; 3]);
        // The first, read back but for two sectors: loaded when the reads end.
        let ev = run(&mut sf, &mut cards, &sectors(70..146, false), READ_QUIET + 1);
        assert_eq!(ev, vec![SaveEvent::Loaded { card: 0, file: a.file.clone(), data: Some(a.clone()) }]);
        // Saved over without the mods (other bytes): loaded with none.
        cards[0].as_mut().unwrap().data[100 * 128 + 5] ^= 0xFF;
        let ev = run(&mut sf, &mut cards, &sectors(70..148, false), READ_QUIET + 1);
        assert_eq!(ev, vec![SaveEvent::Loaded { card: 0, file: a.file.clone(), data: None }]);
        // Only the newest KEEP side files stay.
        for k in 0..KEEP as u64 + 3 {
            let mut s = SideFile { written: 10 + k, ..b.clone() };
            s.sectors.insert(999, format!("{k}"));
            sf.store(0, &mut s).unwrap();
        }
        assert_eq!(read_dir(&dir.join("card1.mcd.mods").join("BESLES-03936DMW3-EUR")).count(), KEEP);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
