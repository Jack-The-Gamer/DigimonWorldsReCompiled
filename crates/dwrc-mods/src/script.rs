//! Lua scripting for mods.
//!
//! Each mod gets its own isolated Lua 5.4 state with a `dwrc` API table:
//!
//! ```lua
//! dwrc.game              -- "dw1" | "dw2" | "dw3"
//! dwrc.options           -- this mod's option values
//! dwrc.data              -- persistent table, saved per mod
//! dwrc.log(msg)
//! dwrc.on_frame(function(ctx) ... end)
//! dwrc.on_exec(0x80012345, function(ctx) ... return false end)
//! dwrc.on_input(function(buttons) return buttons end) -- before each frame
//! dwrc.buttons.Cross    -- bit masks for each controller button
//! dwrc.save()            -- persist dwrc.data now
//! dwrc.serial            -- the disc's serial, e.g. "SLUS-01032"
//! dwrc.set_speed(n)      -- run the console n times faster (1 = normal, up to 4)
//! dwrc.speed()           -- the current speed
//! dwrc.set_realtime_voices(mask) -- sound chip voices (bit per voice) that keep
//!                          real-time pitch and timing while sped up
//! dwrc.on_key(function(ctx, key, mods) ... end) -- a key pressed on the keyboard
//!                          (`key` as "1", "A", "F5"…; `mods.shift/ctrl/alt`)
//! dwrc.save_state(slot)  -- save the console to slot 1..99 after this frame
//! dwrc.load_state(slot)  -- load slot 1..99 after this frame
//! dwrc.notify(text)      -- a short message on screen
//! dwrc.show_image(name, file [, {corner=, x=, y=, scale=}]) -- a PNG from
//!                          the mod's folder over the picture, until
//! dwrc.hide_image(name)
//! dwrc.disc.read(lba [, count]) -- while the mod loads: data sectors as a string
//! dwrc.disc.write(lba, data) -- ... replace sectors of the virtual disc
//! dwrc.disc.append(data) -- ... add data past the disc's end; returns its LBA
//! dwrc.disc.sectors()    -- ... the disc's size in sectors, appended ones included
//! ```
//!
//! `dwrc.disc` only works in a script's main chunk, which runs while the
//! virtual disc is built, before the game starts; it never touches the
//! player's image. `dwrc.on_exec` may also be called later (from `on_frame`, say, once the
//! game's code is in memory); the hook is installed before the next frame.
//!
//! Callbacks receive a `ctx` giving access to the console while it is
//! paused at that point: `read8/16/32`, `read_s8/s16/s32`, `write8/16/32`,
//! `read_bytes`, `write_bytes`, `reg`, `set_reg`, `pc`, `set_pc`, `ret`,
//! `frame`, `buttons`, `pressed`, and `find(pattern [, from, to])`, which
//! returns the first word-aligned address in main RAM (or `from`..`to`, at
//! most 8 MB) where `pattern` (32-bit words in hex, `?` matching any digit:
//! `"27bdffc8 3c02???? 8c42????"`) occurs, or nil. An exec hook that changes the PC (for
//! example with `ctx:ret(value)` to replace a whole function) must return
//! `true`.
//!
//! Scripts are sandboxed: only the `string`, `table`, `math`, `utf8` and
//! `coroutine` libraries are available, plus `os.time`, `os.clock` and `os.difftime`;
//! there is no `io`, no `os.execute`, no `debug`, no binary chunk loading,
//! and `require` only loads `.lua` files from the mod's own folder. A mod
//! installed from the internet can therefore touch the emulated console
//! and its own saved data, but not the player's computer.

use anyhow::{anyhow, Result};
use dwrc_psx::{Bus, Button, Cpu, HookAction};
use mlua::{Function, Lua, LuaSerdeExt, RegistryKey, UserData, UserDataMethods, Value};
use crate::overlay::{self, Corner, Overlay};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const REG_NAMES: [&str; 32] = dwrc_mips::REG_NAMES;

/// What a script asked the host to do with save states (done between frames).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateRequest {
    Save(u32),
    Load(u32),
}

/// Highest save state slot a script may use.
pub const MAX_STATE_SLOT: u32 = 99;
/// RAM a mod may keep with each save (`dwrc.save_ram`), in all.
pub const MAX_SAVE_RAM: u32 = 1 << 20;
/// Ranges a mod may keep with each save.
pub const MAX_SAVE_RANGES: usize = 64;

struct HostState {
    input_cbs: Vec<RegistryKey>,
    frame_cbs: Vec<RegistryKey>,
    key_cbs: Vec<RegistryKey>,
    /// Checks of a loaded save state (`dwrc.on_state`).
    state_cbs: Vec<RegistryKey>,
    /// `dwrc.on_save` callbacks.
    save_cbs: Vec<RegistryKey>,
    /// RAM ranges kept with each save (`dwrc.save_ram`).
    save_ram: Vec<(u32, u32)>,
    /// Sounds played over the game's (`dwrc.audio`).
    audio: crate::audio::Mixer,
    requests: Vec<StateRequest>,
    notices: Vec<String>,
    /// Images on screen (`dwrc.show_image`), in the order first shown.
    images: Vec<Overlay>,
    images_changed: bool,
    /// Decoded image files, by path.
    image_files: HashMap<PathBuf, Arc<overlay::Image>>,
    exec_hooks: Vec<(u32, Arc<RegistryKey>)>,
    /// Requested console speed (1 = real time).
    speed: u32,
    /// Sound chip voices kept at real-time pitch while sped up.
    realtime_voices: u32,
}

impl HostState {
    fn new() -> Self {
        Self {
            input_cbs: Vec::new(),
            frame_cbs: Vec::new(),
            key_cbs: Vec::new(),
            state_cbs: Vec::new(),
            save_cbs: Vec::new(),
            save_ram: Vec::new(),
            audio: Default::default(),
            requests: Vec::new(),
            notices: Vec::new(),
            images: Vec::new(),
            images_changed: false,
            image_files: HashMap::new(),
            exec_hooks: Vec::new(),
            speed: 1,
            realtime_voices: 0,
        }
    }
}

/// `dwrc.audio`: WAV files from the mod folder played over the game's sound,
/// on the host only (see `audio`).
fn audio_table(lua: &Lua, state: &Arc<Mutex<HostState>>, script: &std::path::Path) -> mlua::Result<mlua::Table> {
    let t = lua.create_table()?;
    let root = script.parent().unwrap_or(std::path::Path::new(".")).to_path_buf();
    let root = root.canonicalize().unwrap_or(root);
    // A .wav file inside the mod's folder, decoded once.
    let sound = move |st: &Arc<Mutex<HostState>>, file: &str| -> mlua::Result<Arc<crate::audio::Sound>> {
        let err = |m: String| mlua::Error::runtime(format!("dwrc.audio: {m}"));
        let p = root.join(file).canonicalize().map_err(|_| err(format!("'{file}' not found in the mod folder")))?;
        if !p.starts_with(&root) || !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav")) {
            return Err(err(format!("'{file}' must be a .wav file in the mod folder")));
        }
        if let Some(s) = st.lock().unwrap().audio.cache.get(&p) {
            return Ok(s.clone());
        }
        let s = Arc::new(crate::audio::load_wav(&p).map_err(|e| err(format!("{e:#}")))?);
        st.lock().unwrap().audio.cache.insert(p, s.clone());
        Ok(s)
    };
    let frames = |secs: Option<f64>| secs.map(|s| (s.max(0.0) * crate::audio::RATE as f64) as usize);
    let (st, snd) = (state.clone(), sound.clone());
    t.set(
        "load",
        lua.create_function(move |_, file: String| {
            let s = snd(&st, &file)?;
            Ok(s.frames() as f64 / crate::audio::RATE as f64)
        })?,
    )?;
    let (st, snd) = (state.clone(), sound);
    t.set(
        "play",
        lua.create_function(move |_, (name, file, opts): (String, String, Option<mlua::Table>)| {
            let sound = snd(&st, &file)?;
            let (mut looping, mut loop_from, mut volume, mut from) = (false, None, 1.0f32, None);
            if let Some(o) = &opts {
                looping = o.get::<Option<bool>>("loop")?.unwrap_or(false);
                loop_from = frames(o.get::<Option<f64>>("loop_from")?);
                volume = o.get::<Option<f32>>("volume")?.unwrap_or(1.0).clamp(0.0, 4.0);
                from = frames(o.get::<Option<f64>>("from")?);
            }
            let mut s = st.lock().unwrap();
            if !s.audio.streams.contains_key(&name) && s.audio.streams.len() >= crate::audio::MAX_STREAMS {
                return Err(mlua::Error::runtime(format!("dwrc.audio: a mod may play at most {} sounds at once", crate::audio::MAX_STREAMS)));
            }
            let loop_from = if looping { Some(loop_from.unwrap_or(0)) } else { None };
            s.audio.streams.insert(name, crate::audio::Stream { sound, pos: from.unwrap_or(0), loop_from, volume });
            Ok(())
        })?,
    )?;
    let st = state.clone();
    t.set("stop", lua.create_function(move |_, name: Option<String>| {
        let mut s = st.lock().unwrap();
        match name {
            Some(n) => {
                s.audio.streams.remove(&n);
            }
            None => s.audio.streams.clear(),
        }
        Ok(())
    })?)?;
    let st = state.clone();
    t.set("playing", lua.create_function(move |_, name: String| Ok(st.lock().unwrap().audio.streams.contains_key(&name)))?)?;
    let st = state.clone();
    t.set(
        "position",
        lua.create_function(move |_, name: String| Ok(st.lock().unwrap().audio.streams.get(&name).map(|s| s.pos as f64 / crate::audio::RATE as f64)))?,
    )?;
    let st = state.clone();
    t.set(
        "set_volume",
        lua.create_function(move |_, (name, v): (String, f32)| {
            if let Some(s) = st.lock().unwrap().audio.streams.get_mut(&name) {
                s.volume = v.clamp(0.0, 4.0);
            }
            Ok(())
        })?,
    )?;
    let st = state.clone();
    t.set("mute_voices", lua.create_function(move |_, mask: i64| {
        st.lock().unwrap().audio.mute_voices = (mask as u32) & 0xFF_FFFF;
        Ok(())
    })?)?;
    let st = state.clone();
    t.set("mute_cd", lua.create_function(move |_, on: bool| {
        st.lock().unwrap().audio.mute_cd = on;
        Ok(())
    })?)?;
    Ok(t)
}

/// Parses a `find` pattern: hex words, `?` = any digit. Returns (value, mask) per word.
fn parse_pattern(p: &str) -> Option<Vec<(u32, u32)>> {
    let words: Vec<(u32, u32)> = p
        .split_whitespace()
        .map(|w| {
            if w.len() != 8 {
                return None;
            }
            let (mut v, mut m) = (0u32, 0u32);
            for c in w.chars() {
                v <<= 4;
                m <<= 4;
                if c != '?' {
                    v |= c.to_digit(16)?;
                    m |= 0xF;
                }
            }
            Some((v, m))
        })
        .collect::<Option<_>>()?;
    (!words.is_empty()).then_some(words)
}

pub struct ScriptHost {
    id: String,
    lua: Lua,
    state: Arc<Mutex<HostState>>,
    data_dir: PathBuf,
    installed: Vec<u32>,
}

/// The `ctx` object handed to callbacks.
struct Ctx<'a> {
    cpu: &'a mut Cpu,
    bus: &'a mut Bus,
    frame: u64,
}

fn reg_index(v: &Value) -> mlua::Result<usize> {
    match v {
        Value::Integer(i) if (0..32).contains(i) => Ok(*i as usize),
        Value::String(s) => {
            let s = s.to_str()?;
            REG_NAMES
                .iter()
                .position(|n| *n == &*s)
                .ok_or_else(|| mlua::Error::runtime(format!("unknown register '{}'", &*s)))
        }
        _ => Err(mlua::Error::runtime("register must be 0..31 or a name like 'a0'")),
    }
}

fn button_from_name(s: &str) -> Option<Button> {
    Button::ALL.into_iter().find(|b| format!("{b:?}").eq_ignore_ascii_case(s))
}

impl UserData for Ctx<'_> {
    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        m.add_method("frame", |_, c, ()| Ok(c.frame));
        m.add_method("ram_size", |_, c, ()| Ok(c.bus.ram.len()));
        m.add_method("read8", |_, c, a: u32| Ok(c.bus.peek8(a)));
        m.add_method("read16", |_, c, a: u32| Ok(c.bus.peek16(a)));
        m.add_method("read32", |_, c, a: u32| Ok(c.bus.peek32(a)));
        m.add_method("read_s8", |_, c, a: u32| Ok(c.bus.peek8(a) as i8));
        m.add_method("read_s16", |_, c, a: u32| Ok(c.bus.peek16(a) as i16));
        m.add_method("read_s32", |_, c, a: u32| Ok(c.bus.peek32(a) as i32));
        m.add_method_mut("write8", |_, c, (a, v): (u32, i64)| {
            c.bus.poke8(a, v as u8);
            Ok(())
        });
        m.add_method_mut("write16", |_, c, (a, v): (u32, i64)| {
            c.bus.poke16(a, v as u16);
            Ok(())
        });
        m.add_method_mut("write32", |_, c, (a, v): (u32, i64)| {
            c.bus.poke32(a, v as u32);
            Ok(())
        });
        m.add_method("read_bytes", |lua, c, (a, n): (u32, u32)| {
            let v: Vec<u8> = (0..n.min(1 << 20)).map(|i| c.bus.peek8(a.wrapping_add(i))).collect();
            lua.create_string(&v)
        });
        m.add_method_mut("write_bytes", |_, c, (a, s): (u32, mlua::String)| {
            for (i, b) in s.as_bytes().iter().enumerate() {
                c.bus.poke8(a.wrapping_add(i as u32), *b);
            }
            Ok(())
        });
        m.add_method("reg", |_, c, r: Value| Ok(c.cpu.regs[reg_index(&r)?]));
        m.add_method_mut("set_reg", |_, c, (r, v): (Value, i64)| {
            let i = reg_index(&r)?;
            if i != 0 {
                c.cpu.set_reg(i, v as u32);
            }
            Ok(())
        });
        m.add_method("pc", |_, c, ()| Ok(c.cpu.pc));
        m.add_method_mut("set_pc", |_, c, a: u32| {
            c.cpu.set_pc(a);
            Ok(())
        });
        // Return from the current function (at its entry): v0 = value.
        m.add_method_mut("ret", |_, c, v: Option<i64>| {
            if let Some(v) = v {
                c.cpu.set_reg(2, v as u32);
            }
            let ra = c.cpu.regs[31];
            c.cpu.set_pc(ra);
            Ok(true)
        });
        m.add_method("buttons", |_, c, ()| Ok(c.bus.sio.pads[0].state.buttons));
        m.add_method("find", |_, c, (pat, from, to): (String, Option<u32>, Option<u32>)| {
            let words = parse_pattern(&pat).ok_or_else(|| mlua::Error::runtime("find: the pattern must be 8-digit hex words, '?' for any digit"))?;
            let from = from.unwrap_or(0x8000_0000) & !3;
            // At most 8 MB (main RAM is 2 MB), so a careless range stays quick.
            let to = to.unwrap_or(0x8020_0000).min(from.saturating_add(0x80_0000));
            let len = words.len() as u32 * 4;
            let mut a = from;
            while to.checked_sub(a).is_some_and(|room| room >= len) {
                if words.iter().enumerate().all(|(i, (v, m))| c.bus.peek32(a.wrapping_add(i as u32 * 4)) & m == *v) {
                    return Ok(Some(a));
                }
                a += 4;
            }
            Ok(None)
        });
        m.add_method("pressed", |_, c, name: String| {
            let b = button_from_name(&name).ok_or_else(|| mlua::Error::runtime(format!("unknown button '{name}'")))?;
            Ok(c.bus.sio.pads[0].state.pressed(b))
        });
    }
}

fn toml_to_json(v: &toml::Value) -> serde_json::Value {
    match v {
        toml::Value::String(s) => serde_json::Value::String(s.clone()),
        toml::Value::Integer(i) => serde_json::json!(i),
        toml::Value::Float(f) => serde_json::json!(f),
        toml::Value::Boolean(b) => serde_json::Value::Bool(*b),
        toml::Value::Array(a) => serde_json::Value::Array(a.iter().map(toml_to_json).collect()),
        toml::Value::Table(t) => serde_json::Value::Object(t.iter().map(|(k, v)| (k.clone(), toml_to_json(v))).collect()),
        toml::Value::Datetime(d) => serde_json::Value::String(d.to_string()),
    }
}

/// Builds a Lua state with only the safe libraries, a text-only `load`, a
/// `require` confined to `root`, and `print` routed to the log.
fn sandboxed_lua(root: &std::path::Path, id: &str) -> mlua::Result<Lua> {
    use mlua::{ChunkMode, LuaOptions, StdLib};
    let lua = Lua::new_with(StdLib::TABLE | StdLib::STRING | StdLib::MATH | StdLib::UTF8 | StdLib::COROUTINE, LuaOptions::default())?;
    lua.set_memory_limit(256 << 20)?;
    let g = lua.globals();
    for name in ["dofile", "loadfile"] {
        g.raw_set(name, Value::Nil)?;
    }
    let string: mlua::Table = g.get("string")?;
    string.raw_set("dump", Value::Nil)?;
    // load(): text chunks only (binary chunks can break out of the VM).
    lua.load(
        r#"
        local _load = load
        load = function(chunk, name, _, env) return _load(chunk, name, "t", env) end
        "#,
    )
    .set_mode(ChunkMode::Text)
    .exec()?;
    // A small, harmless part of `os`.
    let os = lua.create_table()?;
    os.set("time", lua.create_function(|_, t: Option<mlua::Table>| {
        use std::time::{SystemTime, UNIX_EPOCH};
        if t.is_some() {
            return Err(mlua::Error::runtime("os.time(table) is not available to mods"));
        }
        Ok(SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0))
    })?)?;
    let start = std::time::Instant::now();
    os.set("clock", lua.create_function(move |_, ()| Ok(start.elapsed().as_secs_f64()))?)?;
    os.set("difftime", lua.create_function(|_, (a, b): (f64, Option<f64>)| Ok(a - b.unwrap_or(0.0)))?)?;
    g.set("os", os)?;
    let mid = id.to_string();
    g.set(
        "print",
        lua.create_function(move |_, args: mlua::MultiValue| {
            let parts: Vec<String> = args.iter().map(|v| v.to_string().unwrap_or_else(|_| "?".into())).collect();
            log::info!("[{mid}] {}", parts.join("\t"));
            Ok(())
        })?,
    )?;
    // require(): modules from the mod's own folder ("a.b" -> a/b.lua).
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let loaded = lua.create_table()?;
    g.set(
        "require",
        lua.create_function(move |lua, name: String| {
            if let Ok(v) = loaded.raw_get::<Value>(name.as_str()) {
                if !v.is_nil() {
                    return Ok(v);
                }
            }
            if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')) || name.contains("..") {
                return Err(mlua::Error::runtime(format!("require: invalid module name '{name}'")));
            }
            let file = root.join(format!("{}.lua", name.replace('.', "/")));
            let ok = file.canonicalize().map(|f| f.starts_with(&root)).unwrap_or(false);
            if !ok {
                return Err(mlua::Error::runtime(format!("require: module '{name}' not found in the mod folder")));
            }
            let src = std::fs::read_to_string(&file).map_err(|e| mlua::Error::runtime(format!("require '{name}': {e}")))?;
            let v: Value = lua.load(&src).set_name(name.as_str()).set_mode(ChunkMode::Text).call(name.as_str())?;
            let v = if v.is_nil() { Value::Boolean(true) } else { v };
            loaded.raw_set(name.as_str(), v.clone())?;
            Ok(v)
        })?,
    )?;
    Ok(lua)
}

/// The most `dwrc.disc` reads or writes at once.
const DISC_MAX_BYTES: usize = 32 << 20;

/// `dwrc.disc.read(lba [, count])`: the 2048 data bytes of each sector, the
/// virtual disc's (with earlier mods' changes), as one string.
fn disc_read(lua: &Lua, d: &mut crate::disc::DiscContext, lba: u32, count: u32) -> mlua::Result<mlua::String> {
    if count == 0 || count as usize * 2048 > DISC_MAX_BYTES {
        return Err(mlua::Error::runtime(format!("dwrc.disc.read: 1 to {} sectors at once", DISC_MAX_BYTES / 2048)));
    }
    let end = d.disc.append_position() - dwrc_disc::msf::PREGAP_SECTORS;
    if lba.checked_add(count).is_none_or(|e| e > end) {
        return Err(mlua::Error::runtime(format!("dwrc.disc.read: sectors {lba}..{} are past the disc's end ({end})", lba as u64 + count as u64)));
    }
    let mut out = vec![0u8; count as usize * 2048];
    for (i, chunk) in out.chunks_mut(2048).enumerate() {
        d.disc.read_user_data(lba + i as u32, chunk).map_err(|e| mlua::Error::runtime(format!("dwrc.disc.read: {e}")))?;
    }
    lua.create_string(&out)
}

/// `dwrc.discs`: read-only access to the player's discs of the games a mod
/// names in `uses_games` (the disc each game plays), while the mod loads.
fn discs_table<'scope, 'env: 'scope>(
    lua: &Lua,
    scope: &'scope mlua::Scope<'scope, 'env>,
    others: &'env std::cell::RefCell<&'env mut crate::others::OtherDiscs>,
    games: &'env [dwrc_disc::GameId],
) -> mlua::Result<mlua::Table> {
    let pick = move |name: &str, game: &str| -> mlua::Result<dwrc_disc::GameId> {
        let g = dwrc_disc::GameId::from_slug(&game.to_ascii_lowercase()).ok_or_else(|| mlua::Error::runtime(format!("dwrc.discs.{name}: '{game}' is not dw1, dw2 or dw3")))?;
        if !games.contains(&g) {
            return Err(mlua::Error::runtime(format!("dwrc.discs.{name}: add \"{game}\" to uses_games in mod.toml to read its disc")));
        }
        if others.borrow().info(g).is_none() {
            return Err(mlua::Error::runtime(format!("dwrc.discs.{name}: no {game} disc in the library (check dwrc.discs.info first)")));
        }
        Ok(g)
    };
    let info = move |lua: &Lua, g: dwrc_disc::GameId| -> mlua::Result<Value> {
        let o = others.borrow();
        match o.info(g) {
            Some((serial, title)) if games.contains(&g) => {
                let t = lua.create_table()?;
                t.set("game", g.slug())?;
                t.set("serial", serial)?;
                t.set("title", title)?;
                Ok(Value::Table(t))
            }
            _ => Ok(Value::Nil),
        }
    };
    let t = lua.create_table()?;
    t.set(
        "list",
        scope.create_function(move |lua, ()| {
            let out = lua.create_table()?;
            for g in games {
                if let Value::Table(e) = info(lua, *g)? {
                    out.push(e)?;
                }
            }
            Ok(out)
        })?,
    )?;
    t.set(
        "info",
        scope.create_function(move |lua, game: String| match dwrc_disc::GameId::from_slug(&game.to_ascii_lowercase()) {
            Some(g) => info(lua, g),
            None => Err(mlua::Error::runtime(format!("dwrc.discs.info: '{game}' is not dw1, dw2 or dw3"))),
        })?,
    )?;
    t.set(
        "read",
        scope.create_function(move |lua, (game, lba, count): (String, u32, Option<u32>)| {
            let g = pick("read", &game)?;
            let count = count.unwrap_or(1);
            if count == 0 || count as usize * 2048 > DISC_MAX_BYTES {
                return Err(mlua::Error::runtime(format!("dwrc.discs.read: 1 to {} sectors at once", DISC_MAX_BYTES / 2048)));
            }
            let mut o = others.borrow_mut();
            let d = o.disc(g).map_err(|e| mlua::Error::runtime(format!("dwrc.discs.read: {e:#}")))?;
            let end = d.append_position() - dwrc_disc::msf::PREGAP_SECTORS;
            if lba.checked_add(count).is_none_or(|e| e > end) {
                return Err(mlua::Error::runtime(format!("dwrc.discs.read: sectors {lba}..{} are past the disc's end ({end})", lba as u64 + count as u64)));
            }
            let mut out = vec![0u8; count as usize * 2048];
            for (i, chunk) in out.chunks_mut(2048).enumerate() {
                d.read_user_data(lba + i as u32, chunk).map_err(|e| mlua::Error::runtime(format!("dwrc.discs.read: {e}")))?;
            }
            lua.create_string(&out)
        })?,
    )?;
    t.set(
        "sectors",
        scope.create_function(move |_, game: String| {
            let g = pick("sectors", &game)?;
            let mut o = others.borrow_mut();
            let d = o.disc(g).map_err(|e| mlua::Error::runtime(format!("dwrc.discs.sectors: {e:#}")))?;
            Ok(d.append_position() - dwrc_disc::msf::PREGAP_SECTORS)
        })?,
    )?;
    Ok(t)
}

impl ScriptHost {
    pub fn load(
        id: &str,
        game: dwrc_disc::GameId,
        serial: &str,
        path: &std::path::Path,
        options: crate::OptionValues,
        data_dir: PathBuf,
    ) -> Result<Self> {
        Self::load_with_disc(id, game, serial, path, options, data_dir, None)
    }

    /// Loads a script; while its main chunk runs, `dwrc.disc` reads and
    /// changes the virtual disc `disc` (when given).
    pub fn load_with_disc(
        id: &str,
        game: dwrc_disc::GameId,
        serial: &str,
        path: &std::path::Path,
        options: crate::OptionValues,
        data_dir: PathBuf,
        disc: Option<&mut crate::disc::DiscContext>,
    ) -> Result<Self> {
        Self::load_with_discs(id, game, serial, path, options, data_dir, disc, None)
    }

    /// [`load_with_disc`](Self::load_with_disc), and while the main chunk
    /// runs `dwrc.discs` reads the player's discs of the games in `others`'
    /// list (the mod's `uses_games`).
    #[allow(clippy::too_many_arguments)]
    pub fn load_with_discs(
        id: &str,
        game: dwrc_disc::GameId,
        serial: &str,
        path: &std::path::Path,
        options: crate::OptionValues,
        data_dir: PathBuf,
        disc: Option<&mut crate::disc::DiscContext>,
        others: Option<(&mut crate::others::OtherDiscs, Vec<dwrc_disc::GameId>)>,
    ) -> Result<Self> {
        let lua = sandboxed_lua(path.parent().unwrap_or(std::path::Path::new(".")), id).map_err(|e| anyhow!("{e}"))?;
        let state = Arc::new(Mutex::new(HostState::new()));
        {
            let api = lua.create_table().map_err(|e| anyhow!("{e}"))?;
            let le = |e: mlua::Error| anyhow!("{e}");
            api.set("game", game.slug()).map_err(le)?;
            api.set("serial", serial).map_err(le)?;
            let st = state.clone();
            api.set(
                "set_speed",
                lua.create_function(move |_, n: f64| {
                    st.lock().unwrap().speed = (n.round() as i64).clamp(1, 4) as u32;
                    Ok(())
                })
                .map_err(le)?,
            )
            .map_err(le)?;
            let st = state.clone();
            api.set("speed", lua.create_function(move |_, ()| Ok(st.lock().unwrap().speed)).map_err(le)?).map_err(le)?;
            let st = state.clone();
            api.set(
                "set_realtime_voices",
                lua.create_function(move |_, mask: i64| {
                    st.lock().unwrap().realtime_voices = (mask as u32) & 0xFF_FFFF;
                    Ok(())
                })
                .map_err(le)?,
            )
            .map_err(le)?;
            api.set("version", env!("CARGO_PKG_VERSION")).map_err(le)?;
            let mid = id.to_string();
            api.set(
                "log",
                lua.create_function(move |_, msg: String| {
                    log::info!("[{mid}] {msg}");
                    Ok(())
                })
                .map_err(le)?,
            )
            .map_err(le)?;
            let st = state.clone();
            api.set(
                "on_frame",
                lua.create_function(move |lua, f: Function| {
                    let key = lua.create_registry_value(f)?;
                    st.lock().unwrap().frame_cbs.push(key);
                    Ok(())
                })
                .map_err(le)?,
            )
            .map_err(le)?;
            let st = state.clone();
            api.set(
                "on_input",
                lua.create_function(move |lua, f: Function| {
                    let key = lua.create_registry_value(f)?;
                    st.lock().unwrap().input_cbs.push(key);
                    Ok(())
                })
                .map_err(le)?,
            )
            .map_err(le)?;
            let st = state.clone();
            api.set(
                "on_save",
                lua.create_function(move |lua, f: Function| {
                    let key = lua.create_registry_value(f)?;
                    st.lock().unwrap().save_cbs.push(key);
                    Ok(())
                })
                .map_err(le)?,
            )
            .map_err(le)?;
            let st = state.clone();
            api.set(
                "save_ram",
                lua.create_function(move |_, (addr, len): (u32, u32)| {
                    let err = |m: String| mlua::Error::runtime(format!("save_ram: {m}"));
                    // KUSEG/KSEG0/KSEG1 RAM, within the largest RAM; checked
                    // against the console's own when the save is written.
                    let phys = addr & 0x1FFF_FFFF;
                    if len == 0 || phys as u64 + len as u64 > dwrc_psx::bus::DEV_RAM_SIZE as u64 {
                        return Err(err(format!("{addr:#010x} + {len} is not in RAM")));
                    }
                    let mut s = st.lock().unwrap();
                    let total: u32 = s.save_ram.iter().map(|r| r.1).sum::<u32>() + len;
                    if total > MAX_SAVE_RAM || s.save_ram.len() >= MAX_SAVE_RANGES {
                        return Err(err(format!("a mod may keep at most {} KiB in {MAX_SAVE_RANGES} ranges with a save", MAX_SAVE_RAM >> 10)));
                    }
                    s.save_ram.push((addr, len));
                    Ok(())
                })
                .map_err(le)?,
            )
            .map_err(le)?;
            api.set("save_data", lua.create_table().map_err(le)?).map_err(le)?;
            api.set("audio", audio_table(&lua, &state, path).map_err(le)?).map_err(le)?;
            let st = state.clone();
            api.set(
                "on_key",
                lua.create_function(move |lua, f: Function| {
                    let key = lua.create_registry_value(f)?;
                    st.lock().unwrap().key_cbs.push(key);
                    Ok(())
                })
                .map_err(le)?,
            )
            .map_err(le)?;
            let st = state.clone();
            api.set(
                "on_state",
                lua.create_function(move |lua, f: Function| {
                    let key = lua.create_registry_value(f)?;
                    st.lock().unwrap().state_cbs.push(key);
                    Ok(())
                })
                .map_err(le)?,
            )
            .map_err(le)?;
            for (name, save) in [("save_state", true), ("load_state", false)] {
                let st = state.clone();
                api.set(
                    name,
                    lua.create_function(move |_, slot: i64| {
                        if !(1..=MAX_STATE_SLOT as i64).contains(&slot) {
                            return Err(mlua::Error::runtime(format!("save state slot must be 1 to {MAX_STATE_SLOT}")));
                        }
                        let slot = slot as u32;
                        st.lock().unwrap().requests.push(if save { StateRequest::Save(slot) } else { StateRequest::Load(slot) });
                        Ok(())
                    })
                    .map_err(le)?,
                )
                .map_err(le)?;
            }
            let st = state.clone();
            api.set(
                "notify",
                lua.create_function(move |_, text: String| {
                    let text: String = text.chars().take(200).collect();
                    st.lock().unwrap().notices.push(text);
                    Ok(())
                })
                .map_err(le)?,
            )
            .map_err(le)?;
            let st = state.clone();
            let root = path.parent().unwrap_or(std::path::Path::new(".")).to_path_buf();
            let root = root.canonicalize().unwrap_or(root);
            let mid = id.to_string();
            api.set(
                "show_image",
                lua.create_function(move |_, (name, file, opts): (String, String, Option<mlua::Table>)| {
                    let err = |m: String| mlua::Error::runtime(format!("show_image: {m}"));
                    // A .png file inside the mod's folder.
                    let p = root.join(&file);
                    let p = p.canonicalize().map_err(|_| err(format!("'{file}' not found in the mod folder")))?;
                    if !p.starts_with(&root) || !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) {
                        return Err(err(format!("'{file}' must be a .png file in the mod folder")));
                    }
                    let (mut corner, mut x, mut y, mut scale) = (Corner::TopLeft, 4.0, 4.0, 1.0);
                    if let Some(o) = &opts {
                        if let Some(c) = o.get::<Option<String>>("corner")? {
                            corner = Corner::parse(&c).ok_or_else(|| err(format!("unknown corner '{c}' (top_left, top_right, bottom_left or bottom_right)")))?;
                        }
                        x = o.get::<Option<f32>>("x")?.unwrap_or(x).clamp(-overlay::GRID_W, overlay::GRID_W);
                        y = o.get::<Option<f32>>("y")?.unwrap_or(y).clamp(-overlay::GRID_H, overlay::GRID_H);
                        scale = o.get::<Option<f32>>("scale")?.unwrap_or(scale).clamp(0.125, 8.0);
                    }
                    let mut s = st.lock().unwrap();
                    let image = match s.image_files.get(&p) {
                        Some(i) => i.clone(),
                        None => {
                            let i = Arc::new(overlay::load_png(&p).map_err(|e| err(format!("{e:#}")))?);
                            s.image_files.insert(p, i.clone());
                            i
                        }
                    };
                    let o = Overlay { key: format!("{mid}/{name}"), image, corner, x, y, scale };
                    match s.images.iter().position(|i| i.key == o.key) {
                        Some(i) => s.images[i] = o,
                        None if s.images.len() >= overlay::MAX_PER_MOD => return Err(err(format!("a mod may show at most {} images", overlay::MAX_PER_MOD))),
                        None => s.images.push(o),
                    }
                    s.images_changed = true;
                    Ok(())
                })
                .map_err(le)?,
            )
            .map_err(le)?;
            let st = state.clone();
            let mid = id.to_string();
            api.set(
                "hide_image",
                lua.create_function(move |_, name: String| {
                    let key = format!("{mid}/{name}");
                    let mut s = st.lock().unwrap();
                    let n = s.images.len();
                    s.images.retain(|i| i.key != key);
                    s.images_changed |= s.images.len() != n;
                    Ok(())
                })
                .map_err(le)?,
            )
            .map_err(le)?;
            let buttons = lua.create_table().map_err(le)?;
            for b in Button::ALL {
                buttons.set(format!("{b:?}"), 1u32 << (b as u32)).map_err(le)?;
            }
            api.set("buttons", buttons).map_err(le)?;
            let st = state.clone();
            api.set(
                "on_exec",
                lua.create_function(move |lua, (addr, f): (u32, Function)| {
                    if addr & 3 != 0 {
                        return Err(mlua::Error::runtime("hook address must be word aligned"));
                    }
                    let key = lua.create_registry_value(f)?;
                    st.lock().unwrap().exec_hooks.push((addr, Arc::new(key)));
                    Ok(())
                })
                .map_err(le)?,
            )
            .map_err(le)?;
            let opts: serde_json::Map<String, serde_json::Value> =
                options.iter().map(|(k, v)| (k.clone(), toml_to_json(v))).collect();
            api.set("options", lua.to_value(&serde_json::Value::Object(opts)).map_err(le)?).map_err(le)?;
            let data_json: serde_json::Value = std::fs::read_to_string(data_dir.join("data.json"))
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or_else(|| serde_json::json!({}));
            let data_val = lua.to_value(&data_json).map_err(le)?;
            let data_val = if matches!(data_val, Value::Table(_)) { data_val } else { Value::Table(lua.create_table().map_err(le)?) };
            api.set("data", data_val).map_err(le)?;
            let dd = data_dir.clone();
            api.set(
                "save",
                lua.create_function(move |lua, ()| {
                    let api: mlua::Table = lua.globals().get("dwrc")?;
                    let data: Value = api.get("data")?;
                    let j: serde_json::Value = lua.from_value(data)?;
                    let _ = std::fs::create_dir_all(&dd);
                    std::fs::write(dd.join("data.json"), serde_json::to_string_pretty(&j).unwrap_or_default())
                        .map_err(|e| mlua::Error::runtime(e.to_string()))?;
                    Ok(())
                })
                .map_err(le)?,
            )
            .map_err(le)?;
            lua.globals().set("dwrc", api).map_err(le)?;
        }
        let src = std::fs::read_to_string(path)?;
        let chunk = lua.load(&src).set_name(path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()).set_mode(mlua::ChunkMode::Text);
        let api: mlua::Table = lua.globals().get("dwrc").map_err(|e| anyhow!("{e}"))?;
        // dwrc.disc and dwrc.discs work while the script's main chunk runs,
        // when the virtual disc is being built and the game hasn't read it yet.
        let others = others.map(|(o, games)| (std::cell::RefCell::new(o), games));
        match disc {
            None => lua
                .scope(|scope| {
                    if let Some((o, games)) = &others {
                        api.set("discs", discs_table(&lua, scope, o, games)?)?;
                    }
                    chunk.exec()
                })
                .map_err(|e| anyhow!("{e}"))?,
            Some(d) => {
                let disc = std::cell::RefCell::new(d);
                lua.scope(|scope| {
                    if let Some((o, games)) = &others {
                        api.set("discs", discs_table(&lua, scope, o, games)?)?;
                    }
                    let t = lua.create_table()?;
                    t.set("read", scope.create_function(|lua, (lba, count): (u32, Option<u32>)| disc_read(lua, &mut disc.borrow_mut(), lba, count.unwrap_or(1)))?)?;
                    t.set(
                        "write",
                        scope.create_function(|_, (lba, data): (u32, mlua::String)| {
                            let data = data.as_bytes();
                            if data.len() > DISC_MAX_BYTES {
                                return Err(mlua::Error::runtime(format!("dwrc.disc.write: at most {} MiB at once", DISC_MAX_BYTES >> 20)));
                            }
                            disc.borrow_mut().write_data(lba, &data, false).map_err(|e| mlua::Error::runtime(format!("dwrc.disc.write: {e:#}")))
                        })?,
                    )?;
                    t.set(
                        "append",
                        scope.create_function(|_, data: mlua::String| {
                            let data = data.as_bytes();
                            if data.len() > DISC_MAX_BYTES {
                                return Err(mlua::Error::runtime(format!("dwrc.disc.append: at most {} MiB at once", DISC_MAX_BYTES >> 20)));
                            }
                            let mut d = disc.borrow_mut();
                            let lba = d.disc.append_position() - dwrc_disc::msf::PREGAP_SECTORS;
                            d.write_data(lba, &data, false).map_err(|e| mlua::Error::runtime(format!("dwrc.disc.append: {e:#}")))?;
                            Ok(lba)
                        })?,
                    )?;
                    t.set("sectors", scope.create_function(|_, ()| Ok(disc.borrow().disc.append_position() - dwrc_disc::msf::PREGAP_SECTORS))?)?;
                    api.set("disc", t)?;
                    chunk.exec()
                })
                .map_err(|e| anyhow!("{e}"))?;
            }
        }
        // Later calls get a clear error instead of a destroyed function.
        for (table, names) in [("disc", &["read", "write", "append", "sectors"][..]), ("discs", &["list", "info", "read", "sectors"][..])] {
            let late = lua.create_table().map_err(|e| anyhow!("{e}"))?;
            for name in names {
                let f = lua
                    .create_function(move |_, _: mlua::MultiValue| -> mlua::Result<()> { Err(mlua::Error::runtime(format!("dwrc.{table}.{name} only works while the mod loads (in its main chunk), before the game starts"))) })
                    .map_err(|e| anyhow!("{e}"))?;
                late.set(*name, f).map_err(|e| anyhow!("{e}"))?;
            }
            api.set(table, late).map_err(|e| anyhow!("{e}"))?;
        }
        Ok(Self { id: id.to_string(), lua, state, data_dir, installed: Vec::new() })
    }

    pub fn mod_id(&self) -> &str {
        &self.id
    }

    /// Installs the execution hooks registered so far (and not yet installed).
    pub fn install_hooks(&mut self, bus: &mut Bus) {
        let hooks = self.state.lock().unwrap().exec_hooks.clone();
        for (addr, key) in hooks.into_iter().skip(self.installed.len()) {
            let lua = self.lua.clone();
            let id = self.id.clone();
            let key = key.clone();
            let state = self.state.clone();
            bus.add_hook(
                addr,
                Box::new(move |cpu, bus| {
                    let frame = 0;
                    let before = state.lock().unwrap().realtime_voices;
                    let r = lua.scope(|scope| {
                        let ctx = scope.create_userdata(Ctx { cpu, bus: &mut *bus, frame })?;
                        let f: Function = lua.registry_value(&key)?;
                        f.call::<Value>(ctx)
                    });
                    // A hook may change which voices keep real time. Only this
                    // mod's own voices change: the chip holds every mod's
                    // (`ModRuntime::apply_speed`), and copying this mod's mask
                    // over it let any other mod's hook drop Fast-Forward's
                    // voices back to sped-up pitch until its next tick.
                    let after = state.lock().unwrap().realtime_voices;
                    if after != before {
                        bus.spu.realtime_voices = (bus.spu.realtime_voices & !before) | after;
                    }
                    match r {
                        Ok(Value::Boolean(true)) => HookAction::Redirect,
                        Ok(_) => HookAction::Continue,
                        Err(e) => {
                            log::warn!("[{id}] hook at {addr:08x}: {e}");
                            HookAction::Continue
                        }
                    }
                }),
            );
            self.installed.push(addr);
        }
    }

    /// The console speed this script asks for, and its real-time voices.
    pub fn speed(&self) -> (u32, u32) {
        let st = self.state.lock().unwrap();
        (st.speed, st.realtime_voices)
    }

    pub fn on_frame(&mut self, cpu: &mut Cpu, bus: &mut Bus, frame: u64) -> Result<()> {
        let r = self.run_frame_callbacks(cpu, bus, frame);
        // Hooks registered by the callbacks (or earlier) go in now.
        if self.state.lock().unwrap().exec_hooks.len() > self.installed.len() {
            self.install_hooks(bus);
        }
        r
    }

    fn run_frame_callbacks(&mut self, cpu: &mut Cpu, bus: &mut Bus, frame: u64) -> Result<()> {
        let lua = &self.lua;
        // The callbacks may call back into the API (which locks the state).
        let fns = {
            let st = self.state.lock().unwrap();
            st.frame_cbs.iter().map(|k| lua.registry_value::<Function>(k)).collect::<mlua::Result<Vec<_>>>().map_err(|e| anyhow!("{e}"))?
        };
        if fns.is_empty() {
            return Ok(());
        }
        lua.scope(|scope| {
            let ctx = scope.create_userdata(Ctx { cpu, bus, frame })?;
            for f in &fns {
                f.call::<()>(&ctx)?;
            }
            Ok(())
        })
        .map_err(|e| anyhow!("{e}"))
    }

    /// A key pressed on the keyboard (egui's name for it, e.g. "1" or "F5").
    pub fn on_key(&mut self, cpu: &mut Cpu, bus: &mut Bus, frame: u64, key: &str, shift: bool, ctrl: bool, alt: bool) -> Result<()> {
        let lua = &self.lua;
        let fns = {
            let st = self.state.lock().unwrap();
            st.key_cbs.iter().map(|k| lua.registry_value::<Function>(k)).collect::<mlua::Result<Vec<_>>>().map_err(|e| anyhow!("{e}"))?
        };
        if !fns.is_empty() {
            let mods = lua.create_table().map_err(|e| anyhow!("{e}"))?;
            for (k, v) in [("shift", shift), ("ctrl", ctrl), ("alt", alt)] {
                mods.set(k, v).map_err(|e| anyhow!("{e}"))?;
            }
            lua.scope(|scope| {
                let ctx = scope.create_userdata(Ctx { cpu, bus: &mut *bus, frame })?;
                for f in &fns {
                    f.call::<()>((&ctx, key, mods.clone()))?;
                }
                Ok(())
            })
            .map_err(|e| anyhow!("{e}"))?;
        }
        if self.state.lock().unwrap().exec_hooks.len() > self.installed.len() {
            self.install_hooks(bus);
        }
        Ok(())
    }

    /// Whether this mod wants to see the save states that are loaded.
    pub fn checks_states(&self) -> bool {
        !self.state.lock().unwrap().state_cbs.is_empty()
    }

    /// A save state was loaded: the scripts' checks (`dwrc.on_state`). The
    /// message of the first one that refuses the state, if any.
    pub fn on_state(&mut self, cpu: &mut Cpu, bus: &mut Bus, frame: u64) -> Result<Option<String>> {
        let lua = &self.lua;
        let le = |e: mlua::Error| anyhow!("{e}");
        let fns = {
            let st = self.state.lock().unwrap();
            st.state_cbs.iter().map(|k| lua.registry_value::<Function>(k)).collect::<mlua::Result<Vec<_>>>().map_err(le)?
        };
        let mut refused = None;
        if !fns.is_empty() {
            lua.scope(|scope| {
                let ctx = scope.create_userdata(Ctx { cpu, bus: &mut *bus, frame })?;
                for f in &fns {
                    if let Value::String(m) = f.call::<Value>(&ctx)? {
                        refused = Some(m.to_string_lossy().to_string());
                        break;
                    }
                }
                Ok(())
            })
            .map_err(le)?;
        }
        if self.state.lock().unwrap().exec_hooks.len() > self.installed.len() {
            self.install_hooks(bus);
        }
        Ok(refused)
    }

    /// What this mod keeps with a save now: `dwrc.save_data` and its
    /// `dwrc.save_ram` ranges (`None`: it keeps nothing).
    pub fn per_save_data(&self, bus: &Bus) -> Option<crate::savedata::ModSaveData> {
        let ranges = self.state.lock().unwrap().save_ram.clone();
        let api: mlua::Table = self.lua.globals().get("dwrc").ok()?;
        let data: serde_json::Value = api.get::<Value>("save_data").ok().and_then(|v| self.lua.from_value(v).ok()).unwrap_or(serde_json::Value::Null);
        let empty = match &data {
            serde_json::Value::Object(m) => m.is_empty(),
            serde_json::Value::Array(a) => a.is_empty(),
            serde_json::Value::Null => true,
            _ => false,
        };
        if empty && ranges.is_empty() {
            return None;
        }
        let ram = ranges
            .iter()
            .filter(|(a, n)| ((a & 0x1FFF_FFFF) as u64 + *n as u64) <= bus.ram.len() as u64)
            .map(|&(a, n)| (a, crate::savedata::ModSaveData::pack(&(0..n).map(|k| bus.peek8(a.wrapping_add(k))).collect::<Vec<_>>())))
            .collect();
        Some(crate::savedata::ModSaveData { data, ram })
    }

    /// Tells the scripts about a save (`dwrc.on_save`). For a load, `data`
    /// is what this mod kept with it: `dwrc.save_data` becomes its table
    /// (an empty one without) and its RAM goes back before the callbacks run.
    pub fn on_save(&mut self, cpu: &mut Cpu, bus: &mut Bus, frame: u64, event: &str, card: usize, file: &str, data: Option<&crate::savedata::ModSaveData>, found: bool) -> Result<()> {
        let lua = &self.lua;
        let le = |e: mlua::Error| anyhow!("{e}");
        if event == "loaded" {
            let api: mlua::Table = lua.globals().get("dwrc").map_err(le)?;
            let t = match data.map(|d| lua.to_value(&d.data)) {
                Some(Ok(v @ Value::Table(_))) => v,
                _ => Value::Table(lua.create_table().map_err(le)?),
            };
            api.set("save_data", t).map_err(le)?;
            let ranges = self.state.lock().unwrap().save_ram.clone();
            for (i, (addr, packed)) in data.map(|d| &d.ram[..]).unwrap_or(&[]).iter().enumerate() {
                let Some(bytes) = crate::savedata::ModSaveData::unpack(packed, MAX_SAVE_RAM as usize) else {
                    log::warn!("[{}] side file RAM at {addr:#010x} is damaged", self.id);
                    continue;
                };
                // The data goes where the mod keeps it now (an update may have
                // moved it), never to an address the mod no longer asks for:
                // the game or the mod has something else there.
                let Some(at) = save_ram_place(&ranges, i, *addr, bytes.len() as u32) else {
                    log::warn!("[{}] side file RAM at {addr:#010x} is not kept any more", self.id);
                    continue;
                };
                if (at & 0x1FFF_FFFF) as u64 + bytes.len() as u64 > bus.ram.len() as u64 {
                    log::warn!("[{}] side file RAM at {at:#010x} does not fit this console", self.id);
                    continue;
                }
                for (k, b) in bytes.iter().enumerate() {
                    bus.poke8(at.wrapping_add(k as u32), *b);
                }
                bus.note_code_write(at, bytes.len() as u32);
            }
        }
        let fns = {
            let st = self.state.lock().unwrap();
            st.save_cbs.iter().map(|k| lua.registry_value::<Function>(k)).collect::<mlua::Result<Vec<_>>>().map_err(le)?
        };
        if !fns.is_empty() {
            let info = lua.create_table().map_err(le)?;
            info.set("event", event).map_err(le)?;
            info.set("card", card as u32 + 1).map_err(le)?;
            info.set("file", file).map_err(le)?;
            info.set("found", found).map_err(le)?;
            lua.scope(|scope| {
                let ctx = scope.create_userdata(Ctx { cpu, bus: &mut *bus, frame })?;
                for f in &fns {
                    f.call::<()>((&ctx, info.clone()))?;
                }
                Ok(())
            })
            .map_err(le)?;
        }
        if self.state.lock().unwrap().exec_hooks.len() > self.installed.len() {
            self.install_hooks(bus);
        }
        Ok(())
    }

    /// Adds this mod's sounds to `out` (see `ModRuntime::mix_audio`).
    pub fn mix_audio(&mut self, out: &mut [i16]) {
        self.state.lock().unwrap().audio.mix(out);
    }

    /// The game sound this mod leaves out of what is heard: voices, CD audio.
    pub fn audio_mutes(&self) -> (u32, bool) {
        let s = self.state.lock().unwrap();
        (s.audio.mute_voices, s.audio.mute_cd)
    }

    /// Save state requests made since the last call, in order.
    pub fn take_requests(&mut self) -> Vec<StateRequest> {
        std::mem::take(&mut self.state.lock().unwrap().requests)
    }

    /// Messages for the screen (`dwrc.notify`) since the last call.
    pub fn take_notices(&mut self) -> Vec<String> {
        std::mem::take(&mut self.state.lock().unwrap().notices)
    }

    /// The images this mod shows (`dwrc.show_image`).
    pub fn images(&self) -> Vec<Overlay> {
        self.state.lock().unwrap().images.clone()
    }

    /// Whether the images changed since the last call.
    pub fn take_images_changed(&mut self) -> bool {
        std::mem::take(&mut self.state.lock().unwrap().images_changed)
    }

    pub fn filter_input(&mut self, buttons: u16) -> Result<u16> {
        let fns = {
            let st = self.state.lock().unwrap();
            st.input_cbs.iter().map(|k| self.lua.registry_value::<Function>(k)).collect::<mlua::Result<Vec<_>>>().map_err(|e| anyhow!("{e}"))?
        };
        let mut b = buttons;
        for f in &fns {
            let r: Option<u32> = f.call(b).map_err(|e| anyhow!("{e}"))?;
            if let Some(v) = r {
                b = v as u16;
            }
        }
        Ok(b)
    }

    pub fn save_data(&mut self) {
        let r: mlua::Result<()> = (|| {
            let api: mlua::Table = self.lua.globals().get("dwrc")?;
            let save: Function = api.get("save")?;
            save.call(())
        })();
        if let Err(e) = r {
            log::warn!("[{}] saving data: {e}", self.id);
        }
        let _ = &self.data_dir;
    }
}

/// Where a side file's RAM range number `i` (of `len` bytes, kept at `addr`)
/// goes in a mod's `dwrc.save_ram` ranges: the range asked for in the same
/// place when it is as long, else the very same range, else nowhere.
fn save_ram_place(ranges: &[(u32, u32)], i: usize, addr: u32, len: u32) -> Option<u32> {
    ranges.get(i).filter(|r| r.1 == len).or_else(|| ranges.iter().find(|r| **r == (addr, len))).map(|r| r.0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn side_file_ram_follows_the_mod() {
        let now = [(0x801B_9E88, 80), (0x8011_D068, 128)];
        // Moved by an update (DW1 Expanded Roster 0.28 to 0.29).
        assert_eq!(save_ram_place(&now, 0, 0x801F_BF78, 80), Some(0x801B_9E88));
        assert_eq!(save_ram_place(&now, 1, 0x8011_D068, 128), Some(0x8011_D068));
        // Another order, the same place; a range of another size.
        assert_eq!(save_ram_place(&now, 0, 0x8011_D068, 128), Some(0x8011_D068));
        assert_eq!(save_ram_place(&now, 0, 0x801F_BF78, 64), None);
        assert_eq!(save_ram_place(&now, 2, 0x801F_BF78, 80), None);
        assert_eq!(save_ram_place(&[], 0, 0x801F_BF78, 80), None);
    }

    use super::*;

    #[test]
    fn sandbox_blocks_the_host() {
        let d = std::env::temp_dir().join(format!("dwrc-sandbox-{}", std::process::id()));
        std::fs::create_dir_all(d.join("lib")).unwrap();
        std::fs::write(d.join("lib/util.lua"), "return { twice = function(x) return x * 2 end }").unwrap();
        std::fs::write(d.join("secret.txt"), "x").unwrap();
        let lua = sandboxed_lua(&d, "t").unwrap();
        let run = |code: &str| lua.load(code).exec();
        run("assert(require('lib.util').twice(21) == 42)").unwrap();
        run("assert(io == nil and debug == nil and package == nil and dofile == nil and loadfile == nil)").unwrap();
        run("assert(os.execute == nil and os.remove == nil and os.getenv == nil and type(os.time()) == 'number')").unwrap();
        run("assert(string.dump == nil)").unwrap();
        run("assert(load('return 1 + 1')() == 2)").unwrap();
        assert!(run("require('..secret')").is_err());
        assert!(run("require('missing')").is_err());
        // Binary chunks are refused even when asked for explicitly.
        run("local f, e = load('\\27Lua', 'x', 'b'); assert(f == nil)").unwrap();
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn speed_find_and_late_hooks() {
        let d = std::env::temp_dir().join(format!("dwrc-speed-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("main.lua"),
            r#"
            assert(dwrc.serial == "SLUS-01032" and dwrc.speed() == 1)
            hooked = nil
            dwrc.on_input(function(b)
              -- Calling back into dwrc from a callback must not deadlock.
              if b ~= 0 then dwrc.set_speed(dwrc.speed() + 1); dwrc.set_realtime_voices(0x30) end
              return b
            end)
            dwrc.on_frame(function(ctx)
              if hooked then return end
              assert(ctx:find("12345678 ????beef", 0x80000000, 0x80000100) == nil)
              hooked = ctx:find("12345678 ????beef 0000?00?")
              assert(hooked == 0x80012340, string.format("%x", hooked or 0))
              dwrc.on_exec(hooked, function(ctx) return false end)
            end)
            "#,
        )
        .unwrap();
        let mut host = ScriptHost::load("t", dwrc_disc::GameId::Dw1, "SLUS-01032", &d.join("main.lua"), Default::default(), d.join("data")).unwrap();
        let mut psx = dwrc_psx::Psx::new(&vec![0u8; 512 * 1024], dwrc_psx::VideoStandard::Ntsc);
        for (i, w) in [0x1234_5678u32, 0xCAFE_BEEF, 0x0000_1002].iter().enumerate() {
            psx.bus.ram[0x12340 + i * 4..][..4].copy_from_slice(&w.to_le_bytes());
        }
        // A near miss earlier in RAM must not match.
        psx.bus.ram[0x100..0x108].copy_from_slice(&[0x78, 0x56, 0x34, 0x12, 0xEE, 0xBE, 0xFE, 0xCA]);
        assert_eq!(host.filter_input(1).unwrap(), 1);
        assert_eq!(host.filter_input(1).unwrap(), 1);
        assert_eq!(host.speed(), (3, 0x30));
        assert!(host.installed.is_empty());
        host.on_frame(&mut psx.cpu, &mut psx.bus, 1).unwrap();
        assert_eq!(host.installed, vec![0x8001_2340]);
        host.on_frame(&mut psx.cpu, &mut psx.bus, 2).unwrap();
        assert_eq!(host.installed.len(), 1);
        assert!(parse_pattern("1234567").is_none() && parse_pattern("1234567g").is_none() && parse_pattern("").is_none());
        assert_eq!(parse_pattern("0c?????? 0000b821"), Some(vec![(0x0C00_0000, 0xFF00_0000), (0x0000_B821, 0xFFFF_FFFF)]));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn hooks_keep_other_mods_realtime_voices() {
        let d = std::env::temp_dir().join(format!("dwrc-voices-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        // Like Fast-Forward: a hook that keeps voices 0..3 at real time.
        std::fs::write(d.join("ff.lua"), "dwrc.on_exec(0x80001000, function(ctx) dwrc.set_realtime_voices(0xF) end)").unwrap();
        // Like any other mod: a hook that never touches the voices.
        std::fs::write(d.join("other.lua"), "dwrc.on_exec(0x80002000, function(ctx) return false end)").unwrap();
        let load = |f: &str| ScriptHost::load(f, dwrc_disc::GameId::Dw3, "SLES-03936", &d.join(f), Default::default(), d.join("data")).unwrap();
        let (mut ff, mut other) = (load("ff.lua"), load("other.lua"));
        let mut psx = dwrc_psx::Psx::new(&vec![0u8; 512 * 1024], dwrc_psx::VideoStandard::Pal);
        ff.install_hooks(&mut psx.bus);
        other.install_hooks(&mut psx.bus);
        psx.bus.run_hook(&mut psx.cpu, 0x8000_1000);
        assert_eq!(psx.bus.spu.realtime_voices, 0xF);
        psx.bus.run_hook(&mut psx.cpu, 0x8000_2000);
        assert_eq!(psx.bus.spu.realtime_voices, 0xF);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn keys_save_states_and_notices() {
        let d = std::env::temp_dir().join(format!("dwrc-keys-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("main.lua"),
            r#"
            dwrc.on_key(function(ctx, key, mods)
              assert(ctx:read32(0x80000000) == 0)
              local slot = tonumber(key)
              if slot then
                if mods.shift then dwrc.load_state(slot) else dwrc.save_state(slot) end
              else
                dwrc.notify("key " .. key .. (mods.ctrl and " with ctrl" or ""))
              end
            end)
            assert(not pcall(dwrc.save_state, 0) and not pcall(dwrc.load_state, 100))
            "#,
        )
        .unwrap();
        let mut host = ScriptHost::load("t", dwrc_disc::GameId::Dw3, "SLES-03936", &d.join("main.lua"), Default::default(), d.join("data")).unwrap();
        let mut psx = dwrc_psx::Psx::new(&vec![0u8; 512 * 1024], dwrc_psx::VideoStandard::Pal);
        host.on_key(&mut psx.cpu, &mut psx.bus, 1, "2", false, false, false).unwrap();
        host.on_key(&mut psx.cpu, &mut psx.bus, 1, "2", true, false, false).unwrap();
        host.on_key(&mut psx.cpu, &mut psx.bus, 1, "F5", false, true, false).unwrap();
        assert_eq!(host.take_requests(), vec![StateRequest::Save(2), StateRequest::Load(2)]);
        assert!(host.take_requests().is_empty());
        assert_eq!(host.take_notices(), vec!["key F5 with ctrl".to_string()]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn disc_access_while_loading() {
        use dwrc_disc::SectorSource;
        let d = std::env::temp_dir().join(format!("dwrc-disc-api-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        // A 40-sector Mode 2 image whose sector n's data starts with n.
        let mut img = vec![0u8; 40 * 2352];
        for n in 0..40usize {
            let s = &mut img[n * 2352..(n + 1) * 2352];
            s[15] = 2;
            s[24] = n as u8;
            s[25] = 0xAB;
        }
        std::fs::write(d.join("game.bin"), &img).unwrap();
        std::fs::write(
            d.join("main.lua"),
            r#"
            local s = dwrc.disc.read(5, 2)
            assert(#s == 4096 and s:byte(1) == 5 and s:byte(2) == 0xAB and s:byte(2049) == 6)
            assert(dwrc.disc.sectors() == 40)
            dwrc.disc.write(6, "hello")
            assert(dwrc.disc.read(6):sub(1, 5) == "hello")
            first = dwrc.disc.append(string.rep("x", 3000))
            assert(first == 40 and dwrc.disc.sectors() == 42)
            assert(dwrc.disc.read(41):sub(1, 3) == "xxx")
            assert(not pcall(dwrc.disc.read, 42))
            assert(not pcall(dwrc.disc.read, 0, 0))
            dwrc.on_frame(function(ctx)
              local ok, e = pcall(dwrc.disc.read, 5)
              assert(not ok and tostring(e):find("only works while the mod loads"))
              late_checked = true
            end)
            "#,
        )
        .unwrap();
        let mut disc = dwrc_disc::Disc::open(&d.join("game.bin")).unwrap();
        let mut host = {
            let mut ctx = crate::disc::DiscContext::new(&mut disc);
            ScriptHost::load_with_disc("t", dwrc_disc::GameId::Dw3, "SLES-03936", &d.join("main.lua"), Default::default(), d.join("data"), Some(&mut ctx)).unwrap()
        };
        let mut raw = [0u8; dwrc_disc::RAW_SECTOR_SIZE];
        disc.read_raw(6 + dwrc_disc::msf::PREGAP_SECTORS, &mut raw).unwrap();
        assert_eq!(&raw[24..29], b"hello");
        disc.read_raw(41 + dwrc_disc::msf::PREGAP_SECTORS, &mut raw).unwrap();
        assert_eq!(&raw[24..27], b"xxx");
        assert_eq!(raw[24 + 3000 - 2048], 0, "the last sector is padded with zeros");
        assert_eq!(disc.lead_out(), 42 + dwrc_disc::msf::PREGAP_SECTORS, "the drive sees the appended sectors");
        // The player's image is untouched.
        assert_eq!(std::fs::read(d.join("game.bin")).unwrap(), img);
        let mut psx = dwrc_psx::Psx::new(&vec![0u8; 512 * 1024], dwrc_psx::VideoStandard::Pal);
        host.on_frame(&mut psx.cpu, &mut psx.bus, 1).unwrap();
        assert!(host.lua.globals().get::<bool>("late_checked").unwrap());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn other_discs_while_loading() {
        let d = std::env::temp_dir().join(format!("dwrc-discs-api-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        // A 20-sector Mode 2 image standing in for another game's disc.
        let mut img = vec![0u8; 20 * 2352];
        for n in 0..20usize {
            let s = &mut img[n * 2352..(n + 1) * 2352];
            s[15] = 2;
            s[24] = n as u8;
            s[25] = 0xCD;
        }
        std::fs::write(d.join("dw3.bin"), &img).unwrap();
        std::fs::write(
            d.join("main.lua"),
            r#"
            local l = dwrc.discs.list()
            assert(#l == 1 and l[1].game == "dw3" and l[1].serial == "SLES-03936" and l[1].title == "DW2003")
            assert(dwrc.discs.info("dw3").serial == "SLES-03936")
            assert(dwrc.discs.info("dw2") == nil, "a disc not in uses_games is invisible")
            assert(dwrc.discs.info("dw1") == nil)
            local s = dwrc.discs.read("dw3", 3, 2)
            assert(#s == 4096 and s:byte(1) == 3 and s:byte(2) == 0xCD and s:byte(2049) == 4)
            assert(dwrc.discs.sectors("dw3") == 20)
            local ok, e = pcall(dwrc.discs.read, "dw2", 0)
            assert(not ok and tostring(e):find("uses_games"))
            ok, e = pcall(dwrc.discs.read, "dw1", 0)
            assert(not ok and tostring(e):find("no dw1 disc"))
            assert(not pcall(dwrc.discs.read, "dw3", 20))
            assert(not pcall(dwrc.discs.read, "dw9", 0))
            dwrc.on_frame(function(ctx)
              local ok, e = pcall(dwrc.discs.read, "dw3", 0)
              assert(not ok and tostring(e):find("only works while the mod loads"))
              late_checked = true
            end)
            "#,
        )
        .unwrap();
        let mut others = crate::others::OtherDiscs::default();
        let p = d.join("dw3.bin");
        others.add(dwrc_disc::GameId::Dw3, "SLES-03936", "DW2003", move || Ok(dwrc_disc::Disc::open(&p)?));
        others.add(dwrc_disc::GameId::Dw2, "SLUS-01193", "DW2", || anyhow::bail!("not opened: not in uses_games"));
        let uses = vec![dwrc_disc::GameId::Dw3, dwrc_disc::GameId::Dw1];
        let mut host = ScriptHost::load_with_discs("t", dwrc_disc::GameId::Dw1, "SLUS-01032", &d.join("main.lua"), Default::default(), d.join("data"), None, Some((&mut others, uses))).unwrap();
        assert_eq!(std::fs::read(d.join("dw3.bin")).unwrap(), img, "the other disc is untouched");
        let mut psx = dwrc_psx::Psx::new(&vec![0u8; 512 * 1024], dwrc_psx::VideoStandard::Ntsc);
        host.on_frame(&mut psx.cpu, &mut psx.bus, 1).unwrap();
        assert!(host.lua.globals().get::<bool>("late_checked").unwrap());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn images_over_the_picture() {
        let d = std::env::temp_dir().join(format!("dwrc-images-{}", std::process::id()));
        std::fs::create_dir_all(d.join("img")).unwrap();
        let mut e = png::Encoder::new(std::fs::File::create(d.join("img/dot.png")).unwrap(), 2, 1);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&[255, 0, 0, 255, 0, 0, 0, 0]).unwrap();
        std::fs::write(d.join("notes.txt"), "x").unwrap();
        std::fs::write(
            d.join("main.lua"),
            r#"
            dwrc.show_image("off", "img/dot.png", { corner = "top_right", x = 6, y = 5, scale = 2 })
            dwrc.show_image("other", "img/dot.png")
            assert(not pcall(dwrc.show_image, "x", "../outside.png"))
            assert(not pcall(dwrc.show_image, "x", "notes.txt"))
            assert(not pcall(dwrc.show_image, "x", "missing.png"))
            assert(not pcall(dwrc.show_image, "x", "img/dot.png", { corner = "middle" }))
            dwrc.on_key(function(ctx, key)
              if key == "R" then dwrc.hide_image("off") end
            end)
            "#,
        )
        .unwrap();
        let mut host = ScriptHost::load("m", dwrc_disc::GameId::Dw3, "SLES-03936", &d.join("main.lua"), Default::default(), d.join("data")).unwrap();
        let mut psx = dwrc_psx::Psx::new(&vec![0u8; 512 * 1024], dwrc_psx::VideoStandard::Pal);
        assert!(host.take_images_changed() && !host.take_images_changed());
        let im = host.images();
        assert_eq!(im.iter().map(|i| i.key.as_str()).collect::<Vec<_>>(), ["m/off", "m/other"]);
        assert_eq!(im[0].rect(), [310.0, 5.0, 4.0, 2.0]);
        assert_eq!(im[1].rect(), [4.0, 4.0, 2.0, 1.0]);
        assert!(Arc::ptr_eq(&im[0].image, &im[1].image));
        host.on_key(&mut psx.cpu, &mut psx.bus, 1, "R", false, false, false).unwrap();
        assert!(host.take_images_changed());
        assert_eq!(host.images().len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }
}
