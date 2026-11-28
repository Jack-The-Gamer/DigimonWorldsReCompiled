//! Memory card (128 KiB, 1024 sectors of 128 bytes) protocol.
//! Card images use the raw `.mcd` format shared with other emulators.

pub const CARD_SIZE: usize = 128 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Idle,
    Command,
    Read(u8),
    Write(u8),
    Id(u8),
}

/// A whole sector (frame) read from or written to the card, for the host
/// to follow which saves a game reads and writes (`MemoryCard::track`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardAccess {
    pub sector: u16,
    pub write: bool,
}

/// A file on a card, from its directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardFile {
    /// Its name (`BASLUS-01032...`).
    pub name: String,
    /// Its blocks (1..15) in order; block `n` is sectors `n * 64..n * 64 + 64`.
    pub blocks: Vec<u8>,
}

impl CardFile {
    /// Whether `sector` is one of the file's.
    pub fn holds(&self, sector: u16) -> bool {
        self.blocks.contains(&((sector / 64) as u8))
    }

    /// The file's contents (every sector of its blocks).
    pub fn contents(&self, data: &[u8]) -> Vec<u8> {
        self.blocks.iter().flat_map(|&b| data[b as usize * 8192..(b as usize + 1) * 8192].iter().copied()).collect()
    }
}

#[derive(Clone)]
pub struct MemoryCard {
    pub data: Box<[u8]>,
    pub dirty: bool,
    /// Record each sector transferred in `accesses` (host side, not part of
    /// a save state).
    pub track: bool,
    pub accesses: Vec<CardAccess>,
    flag: u8,
    state: State,
    sector: u16,
    msb: u8,
    index: usize,
    checksum: u8,
    write_buf: [u8; 128],
    last: u8,
}

impl MemoryCard {
    /// A freshly formatted card.
    pub fn new_formatted() -> Self {
        let mut data = vec![0u8; CARD_SIZE].into_boxed_slice();
        // Header frame
        data[0] = b'M';
        data[1] = b'C';
        data[127] = checksum(&data[0..127]);
        // Directory frames 1..15: free blocks
        for i in 1..16 {
            let f = &mut data[i * 128..(i + 1) * 128];
            f[0] = 0xA0;
            f[8] = 0xFF;
            f[9] = 0xFF;
            f[127] = checksum(&f[0..127]);
        }
        // Broken sector list frames 16..35
        for i in 16..36 {
            let f = &mut data[i * 128..(i + 1) * 128];
            f[0..4].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
            f[8] = 0xFF;
            f[9] = 0xFF;
            f[127] = checksum(&f[0..127]);
        }
        // Frame 63: write test frame (copy of header)
        let hdr: Vec<u8> = data[0..128].to_vec();
        data[63 * 128..64 * 128].copy_from_slice(&hdr);
        Self::from_bytes(data)
    }

    pub fn from_bytes(data: Box<[u8]>) -> Self {
        assert_eq!(data.len(), CARD_SIZE);
        Self {
            data,
            dirty: false,
            track: false,
            accesses: Vec::new(),
            flag: 0x08,
            state: State::Idle,
            sector: 0,
            msb: 0,
            index: 0,
            checksum: 0,
            write_buf: [0; 128],
            last: 0,
        }
    }

    pub fn reset_protocol(&mut self) {
        self.state = State::Idle;
    }

    /// Exchanges one byte; returns (response, ack).
    pub fn transfer(&mut self, v: u8) -> (u8, bool) {
        match self.state {
            State::Idle => {
                if v == 0x81 {
                    self.state = State::Command;
                    (0xFF, true)
                } else {
                    (0xFF, false)
                }
            }
            State::Command => match v {
                0x52 => {
                    self.state = State::Read(0);
                    (self.flag, true)
                }
                0x57 => {
                    self.state = State::Write(0);
                    (self.flag, true)
                }
                0x53 => {
                    self.state = State::Id(0);
                    (self.flag, true)
                }
                _ => {
                    self.state = State::Idle;
                    (self.flag, false)
                }
            },
            State::Read(step) => {
                let (r, ack) = match step {
                    0 => (0x5A, true),
                    1 => (0x5D, true),
                    2 => {
                        self.msb = v;
                        (0x00, true)
                    }
                    3 => {
                        self.sector = ((self.msb as u16) << 8) | v as u16;
                        self.checksum = self.msb ^ v;
                        self.index = 0;
                        (self.msb, true)
                    }
                    4 => (0x5C, true),
                    5 => (0x5D, true),
                    6 => {
                        if self.sector > 0x3FF {
                            self.state = State::Idle;
                            return (0xFF, false);
                        }
                        ((self.sector >> 8) as u8, true)
                    }
                    7 => (self.sector as u8, true),
                    8 => {
                        let b = self.data[self.sector as usize * 128 + self.index];
                        self.checksum ^= b;
                        self.index += 1;
                        if self.index < 128 {
                            self.state = State::Read(8);
                            return (b, true);
                        }
                        (b, true)
                    }
                    9 => {
                        self.note(false);
                        (self.checksum, true)
                    }
                    10 => {
                        self.state = State::Idle;
                        return (0x47, false);
                    }
                    _ => {
                        self.state = State::Idle;
                        return (0xFF, false);
                    }
                };
                if let State::Read(s) = self.state {
                    self.state = State::Read(s + 1);
                }
                (r, ack)
            }
            State::Write(step) => {
                let (r, ack) = match step {
                    0 => (0x5A, true),
                    1 => (0x5D, true),
                    2 => {
                        self.msb = v;
                        (0x00, true)
                    }
                    3 => {
                        self.sector = ((self.msb as u16) << 8) | v as u16;
                        self.checksum = self.msb ^ v;
                        self.index = 0;
                        self.last = self.msb;
                        (self.msb, true)
                    }
                    4 => {
                        self.write_buf[self.index] = v;
                        self.checksum ^= v;
                        self.index += 1;
                        let r = self.last;
                        self.last = v;
                        if self.index < 128 {
                            self.state = State::Write(4);
                            return (r, true);
                        }
                        (r, true)
                    }
                    5 => {
                        let ok = v == self.checksum;
                        self.last = if ok { 0x47 } else { 0x4E };
                        if ok && self.sector <= 0x3FF {
                            let off = self.sector as usize * 128;
                            self.data[off..off + 128].copy_from_slice(&self.write_buf);
                            self.dirty = true;
                            self.flag &= !0x08;
                            self.note(true);
                        }
                        if self.sector > 0x3FF {
                            self.last = 0xFF;
                        }
                        (self.write_buf[127], true)
                    }
                    6 => (0x5C, true),
                    7 => (0x5D, true),
                    8 => {
                        self.state = State::Idle;
                        return (self.last, false);
                    }
                    _ => {
                        self.state = State::Idle;
                        return (0xFF, false);
                    }
                };
                if let State::Write(s) = self.state {
                    self.state = State::Write(s + 1);
                }
                (r, ack)
            }
            State::Id(step) => {
                const ID: [u8; 8] = [0x5A, 0x5D, 0x5C, 0x5D, 0x04, 0x00, 0x00, 0x80];
                let i = step as usize;
                if i >= ID.len() - 1 {
                    self.state = State::Idle;
                    return (ID[ID.len() - 1], false);
                }
                self.state = State::Id(step + 1);
                (ID[i], true)
            }
        }
    }
}

impl MemoryCard {
    fn note(&mut self, write: bool) {
        // Nobody taking them: stop at 64k.
        if self.track && self.accesses.len() < 1 << 16 {
            self.accesses.push(CardAccess { sector: self.sector, write });
        }
    }

    /// The files in the card's directory.
    pub fn files(&self) -> Vec<CardFile> {
        let dir = |b: usize| &self.data[b * 128..b * 128 + 128];
        let mut out = Vec::new();
        for first in 1..16usize {
            if dir(first)[0] != 0x51 {
                continue;
            }
            let name: String = dir(first)[10..31].iter().take_while(|&&c| c != 0).map(|&c| c as char).collect();
            let mut blocks = vec![first as u8];
            let mut b = first;
            loop {
                let next = u16::from_le_bytes([dir(b)[8], dir(b)[9]]);
                // Next block numbers count from 0 for block 1.
                if next == 0xFFFF || next as usize >= 15 || blocks.len() >= 15 {
                    break;
                }
                b = next as usize + 1;
                if blocks.contains(&(b as u8)) {
                    break;
                }
                blocks.push(b as u8);
            }
            out.push(CardFile { name, blocks });
        }
        out
    }
}

fn checksum(b: &[u8]) -> u8 {
    b.iter().fold(0, |a, x| a ^ x)
}

impl crate::state::Field for State {
    fn sync(&mut self, s: &mut crate::state::Sync) {
        let (mut tag, mut n) = match *self {
            State::Idle => (0u8, 0u8),
            State::Command => (1, 0),
            State::Read(n) => (2, n),
            State::Write(n) => (3, n),
            State::Id(n) => (4, n),
        };
        tag.sync(s);
        n.sync(s);
        if s.loading() {
            *self = match tag {
                1 => State::Command,
                2 => State::Read(n),
                3 => State::Write(n),
                4 => State::Id(n),
                _ => State::Idle,
            };
        }
    }
}

/// Where a transfer to or from the card stands. The card's contents are not
/// part of a state: loading one never takes a player's saves back.
impl crate::state::Field for MemoryCard {
    fn sync(&mut self, s: &mut crate::state::Sync) {
        crate::sync_fields!(self, s; flag, state, sector, msb, index, checksum, write_buf, last);
    }
}
