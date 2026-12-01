# Modding guide

Mods are handled the way Gen1Recomp handles them: one **Mods** page in the
launcher (next to Games and Settings), mods installed from `.zip` files or
from **mod indexes** on GitHub, and updates read from each mod's own GitHub
Releases.

## Using mods

* **Installed** lists every mod in one shared **load order** (top loads first;
  when two mods change the same thing, the lower one wins). Each mod has a
  switch per game (**DW1 / DW2 / DW3**) for the games it supports. Click
  anywhere on a mod's card for its details and options (click it again to
  close them). **Reset options** above a mod's options puts them back to
  their defaults. At the bottom of an open card, **Version History** lists
  the mod's releases (update, or go back to an older one), **Open Folder**
  shows its files, and **Delete** removes it after asking; its saved data
  and option values are kept for if you install it again. To change the
  load order, drag a card up or down the list (a line shows where it will
  land; the list scrolls when you drag to its top or bottom edge), or use
  **Up** and **Down**.
* **Find mods** browses the mod indexes: the built-in
  [Re:Compiled index](https://github.com/Jack-The-Gamer/DigimonWorldsReCompiled-mod-index)
  plus any you add with **Indexes…** (paste `owner/repo`, the repository's
  GitHub link, or a feed URL). Filter by game and category, sort by name,
  downloads, trending or last update, open **Details** for the full
  description, and **Install**. Listings are refreshed every time the
  launcher starts (and every six hours while it stays open); **Refresh**
  forces it. Offline, the last copy is shown.
* **Import .zip…** (or drop a `.zip` on the window) installs a mod you
  downloaded. Installing switches the mod on for every game it supports.
* **Updates:** mods that name their GitHub repository are checked every time
  the launcher starts, and every six hours while it stays open (turn this off
  under **Options**). Mods from one repository, such as those hosted in an
  index, are checked with a single request. The **Mods** tab shows how many
  mods have an update, and each of those mods gets an **Update to vX**
  button (hover it for what's new). **Update all** installs every update;
  **Version History** installs any release, including older ones (roll back).
* **Options → Safe mode** starts games with no mods at all, without losing
  your choices — useful when tracking down a problem.
* In game, **F10** shows the running game's mods: switch them on or off and
  change options; changes apply when the game restarts.

Mods are installed into `mods/<id>/` in your data folder (**Open mods
folder**); one copy serves every game it supports. Mods shipped with the
program live in the `mods/` folder next to it, and an installed mod with the
same `id` overrides a shipped one. Older per-game folders (`mods/dw1/…`,
`mods/any/…`) are still read.

### Safety

Mod scripts run in a sandbox: only Lua's `string`, `table`, `math`, `utf8`
and `coroutine` libraries plus `os.time`/`os.clock`/`os.difftime`, no file,
network or OS access, no binary chunks, and `require` only loads `.lua` files
from the mod's own folder. A mod can change the emulated game and its own
saved data, nothing else. Archives are checked before anything is copied (one
mod per `.zip`, no paths that escape the mod folder, size limits), and an
install that fails leaves the previous version untouched.

## `mod.toml`

```toml
[mod]
id = "my-mod"                # letters, digits, '-' and '_'; names the install folder
name = "My Mod"
version = "1.0.0"            # semver
author = "you"
description = "What it does."
game = "dw1"                 # dw1 | dw2 | dw3 | any — or games = ["dw1", "dw2"]
serials = ["SLUS-01032"]     # optional: only these releases (see Finding addresses)
script = "main.lua"          # optional
files_dir = "files"          # optional, default "files"
textures_dir = "textures"    # optional, default "textures" (replacement textures, 1.10+)
github = "you/my-mod"        # optional: Releases carry updates (see Publishing)
homepage = "https://…"       # optional
categories = ["QOL"]         # 1-4 of GAMEPLAY CONTENT BALANCE ART AUDIO UI QOL
                             # TRANSLATION TOTAL_CONVERSION LIBRARY TOOL OTHER
tags = ["text", "speed"]     # optional
license = "MIT"              # optional
engine = ">=1.0"             # optional: Re:Compiled versions it works with
dependencies = ["core-lib@>=1.2"]   # optional: mods that must also be on
conflicts = ["other-mod"]           # optional: mods it cannot run with
experimental = false         # optional: marks unfinished work
uses_games = ["dw3"]         # optional: other games whose discs the script reads (dwrc.discs)

[[option]]                   # shown in the mod manager
id = "multiplier"
name = "EXP multiplier"
type = "int"                 # bool | int | float | choice
default = 2
min = 1
max = 10
description = "optional help text"

[[patch]]                    # memory patch
address = 0x80012345
bytes = "00 00 00 00"        # or u8 / u16 / u32 = value
when = "always"              # re-applied every frame, or "once"
if_address = 0x80012340      # optional condition: only while the bytes
if_bytes = "27 BD FF E8"     # here match (target a specific overlay)

[[lba]]                      # raw sector replacement
lba = 123456
file = "data/thing.bin"
max_sectors = 40             # refuse if the data would overflow this

[hardware]                   # optional: more than a retail console (1.10+)
ram_mib = 8                  # 2 (the default) or 8: a development console's RAM
```

When a game starts, the switched-on mods load in load order. A mod is skipped
(and the Mods page says why) when it has errors, is not for this game or
release, needs a newer Re:Compiled (`engine`), lacks a dependency that is
installed and switched on, or conflicts with a mod earlier in the order.
Dependencies are loaded before the mods that need them.

## Publishing a mod

Players get mods from **mod indexes**: GitHub repositories that publish a
list of mods, which the launcher reads in **Find mods**. The
[Re:Compiled index](https://github.com/Jack-The-Gamer/DigimonWorldsReCompiled-mod-index)
is built in and lists the mods made for the project; it does not take
submissions. To share your mods, publish them through **an index of your
own**, which players add in **Find mods → Indexes…** with its `owner/repo`.
Your mods are then listed next to the built-in ones, with one-click installs,
update checks and version history.

### How an index works

An index is a repository laid out like the Re:Compiled index, with one folder
per mod under `mods/`. On every push to `main`, and nightly, its **Build and
publish** workflow checks the mods with `dwrc-cli mod validate`, releases any
new versions, builds the feed (`data/index.json`) with the index's build tool,
and publishes it to the repository's `gh-pages` branch. The launcher reads the
feed from GitHub Pages (`https://<owner>.github.io/<repo>/data/index.json`).
Installing a listed mod downloads its release `.zip` and installs it exactly
as **Import .zip…** does, and updates come from the GitHub Releases of the
repository named by `github` in the mod's `mod.toml`.

### Setting up your own index

1. Create a public GitHub repository (say `you/my-dwrc-mods`) and push a copy
   of the [Re:Compiled index](https://github.com/Jack-The-Gamer/DigimonWorldsReCompiled-mod-index)
   to its `main` branch, without the folders inside `mods/` (those are the
   Re:Compiled mods).
2. Add your mods to `mods/`, one folder each (below), and push. The workflow
   runs under **Actions** and creates the `gh-pages` branch.
3. Turn on GitHub Pages: **Settings → Pages**, *Deploy from a branch*,
   `gh-pages`, `/ (root)`.
4. Tell players to add `you/my-dwrc-mods` in **Find mods → Indexes…**.

The index's README, "Your own mod index", has the details.

### Adding a mod to your index

A mod can live in the index itself or in a repository of its own; the
launcher treats both the same.

**Hosted in the index.** Put the mod in `mods/<You>@<id>/mod/` (`mod.toml`
at its top, with `github = "you/my-dwrc-mods"`, the index's repository), plus
`description.md` and optionally `thumbnail.png`. The listing's details come
from `mod.toml`, so there is no `meta.json` to keep in step. To release a
version, bump `version` in `mod.toml` and push: the index checks the mod,
publishes the release `<id>-v<version>` with `<id>-<version>.zip` (its notes
are the message of the commit that changed the mod) and lists it. The
Re:Compiled index publishes its own mods, such as
[Turbo](https://github.com/Jack-The-Gamer/DigimonWorldsReCompiled-mod-index/tree/HEAD/mods/Jack-The-Gamer@turbo),
this way.

**In the mod's own repository.**

1. Put the mod in a GitHub repository with `mod.toml` at its root and set
   `github = "you/your-mod"`.
2. For each version, bump `version` and publish a **GitHub Release** tagged
   `v<version>` with **`<id>-<version>.zip`** attached (an `<id>/` folder with
   the mod inside). `dwrc-cli mod pack <folder>` builds that file, and
   [`templates/release-mod.yml`](templates/release-mod.yml) is a GitHub
   Actions workflow that does all of it for you: bump `version` in
   `mod.toml`, push (GitHub Desktop is fine), and the release appears.
3. List it in your index with a folder `mods/<You>@<id>/` holding
   `meta.json` (copy the index's `examples/` entry) and `description.md`.
   The index follows the mod's releases nightly, so new versions need no
   change to the index.

Players who installed your mod are offered each new release in the launcher.
Release tags may also be `<id>-v1.2.0` when one repository holds several mods.
Assets are chosen as `<id>-<version>.zip`, then a `.zip` starting with the id,
then the first `.zip`; the newest stable release is preferred over a newer
pre-release. `dwrc-cli mod validate <folder>` checks a mod before you publish.

A mod doesn't have to be in an index at all: a `.zip` from
`dwrc-cli mod pack` installs with **Import .zip…**, and if its `mod.toml` names
its GitHub repository, update checks work the same.

## Replacing files

### Digimon World (ISO filesystem)

Everything in `files/` replaces the file with the same path on the disc, e.g. `files/ETCNA/TITLE256.TIM` replaces `\ETCNA\TITLE256.TIM`. Files can be smaller or **larger** than the originals: a larger file is placed after the end of the disc. Re:Compiled then updates the ISO directory record, and also patches the game's own file table. Digimon World keeps a `(LBA, size, name)` table inside `SLUS_010.32` and reads files from it directly, so every matching `(LBA, size)` pair in the boot executable is rewritten.

### Digimon World 2 and 2003 (raw LBAs)

These discs contain only the executable and a `DUMMY` file in the filesystem; all game data is read by sector number. Use `[[lba]]` entries to overwrite data in place, with `max_sectors` as a safety check. (Relocating larger data needs the game's LBA table, which can be patched with `[[patch]]` or a script once its address is known.) A script can also do it all while it loads with `dwrc.disc` (below): read a file, enlarge it, `append` it past the end of the disc and write the new LBA and size into the game's file table on the disc.

The player's image is never modified; replacements live in a virtual disc built when the game starts.

## Beyond the console's limits

A mod can do more than the PlayStation had room for without changing how
the games run. Everything below either adds hardware only the mod's own code
uses, or happens on the host where the game can't see it: with any of it on,
the game itself still runs exactly as on a console, and check mode still
compares the two engines on everything it does.

### More RAM (1.10+)

`[hardware] ram_mib = 8` fits the console with the 8 MiB of RAM Sony's
development consoles had, instead of a retail console's 2 MiB. On a retail
console the addresses from `0x80200000` to `0x807FFFFF` repeat the first
2 MiB; with 8 MiB they are memory of their own, 6 MiB of it, which the games
never touch. A mod can keep tables, models, new code and even a whole heap
there (moving a game's heap is one hook on its `InitHeap`), and `ctx:read*`,
`ctx:write*`, `dwrc.on_exec` and code the mod puts there all work as in the
first 2 MiB. The console gets 8 MiB whenever one switched-on mod asks for it;
`ctx:ram_size()` says which it has. Save states remember the size and only
load into a game running with the same (the message says which mods to
switch on or off). `dwrc-cli run --ram-mib 8` does the same without a mod.

### Data kept with each save (1.10+)

A game's save holds what the game had room for. What a mod adds (a new
Digimon raised, a flag for a new event) goes in a **side file** next to the
memory card instead, tied to that one save by its contents, so the save
itself stays exactly the game's: a card copied to a console or another
emulator still loads, without the mod's extras.

| | |
|---|---|
| `dwrc.save_data` | a table kept with each save the game writes, and replaced by the one kept with a save when the game loads it (an empty one for a save made without the mod) |
| `dwrc.save_ram(addr, len)` | also keep these bytes of RAM with each save, and write them back when it loads (at most 1 MiB in 64 ranges per mod; in the 8 MiB RAM, say). The bytes come back where the mod asks for them now: an update may move a range, as long as it keeps its length and its place in the order of the `save_ram` calls (new ranges go last). A range the mod doesn't ask for any more is left alone (1.13+; before, the bytes went back to the address they were saved from, whatever was there) |
| `dwrc.on_save(fn(ctx, info))` | after a save was written (`info.event == "saved"`) or as one is loaded (`"loaded"`, with `dwrc.save_data` and the RAM already back); `info.card` (1 or 2), `info.file` (the save file's name on the card) and `info.found` (whether this mod's data was kept with that save) |

How it works: Re:Compiled follows the memory card. When the game starts
writing, the mods' data is taken (the game gathered its own a moment before);
when the writes end, it is stored as `saves/<game>/card1.mcd.mods/<file>/<key>.json`
with a hash of each sector the game wrote. When the game reads those sectors
back, unchanged, that save is being loaded and the data comes back, in the
same frame the last sector arrives. This works however a game lays out its
saves: Digimon World keeps one per file, Digimon World 2003 keeps three in
one file and writes and reads each on its own. A save list that only reads a
little of each save (names, icons, play time) loads nothing. The newest 8
side files per card file are kept, for cards restored from a copy.

### Replacement textures (1.10+)

PNG files in the mod's `textures/` folder are drawn instead of the game's
textures. The console's video memory is never touched: the picture is drawn
a second time on the host with the replacements, and that is what the player
sees (the side strips of widescreen too). So the game, anything it reads
back from video memory, and check mode see the console's own.

A texture is known by what the game uploads to video memory: name the file
after the upload's key, as `dwrc-cli run … --dump-textures DIR` writes them
out the first time each is drawn (`0123456789abcdef.png`, decoded with the
palette it was drawn with). Edit the dumped picture and put it in
`textures/` under the same name. Its size says how it is used:

* as wide as the dump of a 4- or 8-bit texture: one pixel per texel, in any
  colours (no palette, no 16- or 256-colour limit);
* as wide as a 16-bit upload (a background, a screen): put in its place.

Alpha 0 is transparent, 255 opaque, anything between sets the console's
semi-transparency bit for that texel (it blends where the game draws the
texture semi-transparent). A replacement lasts until the game uploads, fills
or copies over its texture; a copy of the whole texture takes it along. With
several mods, later ones in the load order win.

### Sound (1.10+)

`dwrc.audio` plays WAV files from the mod's folder over the game's sound:
music, voices, anything. They are mixed into what the player hears after the
console's sound chip, so the console never hears them. To replace the game's
own music, leave its voices (or its CD audio) out of what the player hears:
the console still plays them exactly as always (the game can't tell), only
the speakers don't.

| | |
|---|---|
| `dwrc.audio.load(file)` | decode a `.wav` file now (in the main chunk, so playing it later doesn't pause the game); returns its length in seconds |
| `dwrc.audio.play(name, file [, opts])` | play it as `name` (playing a name again replaces that sound). `opts`: `loop` (default false), `loop_from` (seconds it loops back to, default 0), `from` (seconds to start at), `volume` (0 to 4, default 1). Up to 16 at once per mod |
| `dwrc.audio.stop([name])` | stop that sound, or all of them |
| `dwrc.audio.playing(name)`, `dwrc.audio.position(name)` | whether it plays, and where (seconds) |
| `dwrc.audio.set_volume(name, v)` | change its volume |
| `dwrc.audio.mute_voices(mask)` | leave these sound chip voices (bit 0 = voice 0 … bit 23) out of what is heard, reverb included; `0` brings them back |
| `dwrc.audio.mute_cd(on)` | leave the CD audio (XA music and speech) out of what is heard |

WAV files may be 8, 16, 24 or 32-bit PCM or 32-bit float, mono or stereo,
any sample rate, up to 256 MiB. Sounds play in real time, also while a mod
speeds the game up, and stop while the game is paused.

## Lua scripts

Scripts run in an isolated, sandboxed Lua 5.4 state per mod (see *Safety*). The `dwrc` table:

| | |
|---|---|
| `dwrc.game` | `"dw1"`, `"dw2"` or `"dw3"` |
| `dwrc.serial` | the disc's serial, e.g. `"SLUS-01032"` |
| `dwrc.version` | Re:Compiled version |
| `dwrc.options` | this mod's option values, by id |
| `dwrc.data` | a table saved per mod (in `mod-data/<game>/<mod>/data.json`) when the game closes or on `dwrc.save()` |
| `dwrc.buttons` | bit masks: `dwrc.buttons.Cross`, `.Start`, `.Up`, … |
| `dwrc.log(text)` | write to the log (shown in the F10 mod log); `print` does the same |
| `dwrc.on_frame(fn(ctx))` | after every video frame |
| `dwrc.on_input(fn(buttons) -> buttons)` | before every frame; return a modified controller state |
| `dwrc.on_exec(addr, fn(ctx) -> bool)` | when the CPU reaches `addr`; return `true` if you changed the PC. May also be called later (from `on_frame`, say, once the code is in memory): the hook goes in before the next frame. Several hooks on one address (from one mod or several) all run, in load order (a hook added later runs after the ones already there); once one returns `true` the PC has moved, and the rest don't run that time |
| `dwrc.save()` | write `dwrc.data` now |
| `dwrc.set_speed(n)`, `dwrc.speed()` | run the console `n` times faster than real time (1 to 4; 1 is normal). The launcher paces itself to match and still plays sound in real time |
| `dwrc.set_realtime_voices(mask)` | sound chip voices (bit 0 = voice 0 … bit 23) that keep real-time pitch and timing while sped up; the others play faster like the rest of the game |
| `dwrc.on_key(fn(ctx, key, mods))` | a key pressed on the keyboard while the game runs: `key` is its name (`"1"`, `"A"`, `"F5"`, `"Space"`…, the key's place on the keyboard, so Shift + 1 is `"1"` with `mods.shift`), `mods` has `shift`, `ctrl` and `alt`. Not called for Esc, Tab and F10 to F12, which the launcher uses, or while the game is paused (1.3+) |
| `dwrc.save_state(slot)`, `dwrc.load_state(slot)` | save the whole console to slot 1 to 99, or load it, once the current frame is done. Slots belong to the release (kept in the data folder's `states/<serial>/`), only load with the BIOS they were saved with, and never include memory cards. The player sees "Saved state 1", "Slot 3 is empty" and the like (1.3+) |
| `dwrc.on_state(fn(ctx))` | a save state was loaded, before the game goes on with it. Return a text to refuse it: the console goes back to where it was and the player sees the text. For a mod that moves things in RAM: a state holds the code and data as they were with the mod's version that made it, and playing on with another one would mix the two (check that your changes to the game's code are in RAM as this version makes them) (1.13+) |
| `dwrc.notify(text)` | show a short message over the game picture (1.3+) |
| `dwrc.show_image(name, file [, opts])` | show a PNG from the mod's folder over the game picture until `dwrc.hide_image(name)`; showing the same `name` again moves or replaces it. `opts`: `corner` (`"top_left"`, the default, `"top_right"`, `"bottom_left"` or `"bottom_right"`), `x` and `y` (distance from that corner's edges, default 4) and `scale` (default 1). Positions and sizes are in pixels of a 320×240 grid laid over the picture, whatever resolution the game uses, so an image keeps its place and size; a 64×64 image at `scale = 0.375` covers 24×24 of the grid. Images up to 256×256 and 1 MiB, 16 per mod (1.4+) |
| `dwrc.hide_image(name)` | take that image away again (1.4+) |
| `dwrc.save_data`, `dwrc.save_ram`, `dwrc.on_save` | data kept with each game save (see *Data kept with each save*, 1.10+) |
| `dwrc.audio.*` | sound played over the game's (see *Sound*, 1.10+) |
| `dwrc.disc.read(lba [, count])` | the 2048 data bytes of `count` sectors (default 1) of the virtual disc, from `lba`, as one string: the player's disc with the changes of the mods loaded before this one (1.6+) |
| `dwrc.disc.write(lba, data)` | replace sectors of the virtual disc with `data` (padded with zeros to whole sectors) (1.6+) |
| `dwrc.disc.append(data)` | add `data` after the end of the disc (and anything already added there); returns the LBA it starts at (1.6+) |
| `dwrc.disc.sectors()` | the disc's size in sectors, added ones included: the next `append` goes there (1.6+) |

| `dwrc.discs.list()` | the player's discs of the games named in `uses_games` that are in the library, as `{game, serial, title}` tables (1.6+) |
| `dwrc.discs.info(game)` | that game's `{game, serial, title}`, or `nil` when the player hasn't imported it (or it isn't in `uses_games`) (1.6+) |
| `dwrc.discs.read(game, lba [, count])` | like `dwrc.disc.read`, from the disc the player plays `game` (`"dw1"`, `"dw2"`, `"dw3"`) with, unmodded (1.6+) |
| `dwrc.discs.sectors(game)` | that disc's size in sectors (1.6+) |

`dwrc.disc` only works in a script's main chunk (not in callbacks): scripts
load while the virtual disc is built, before the game starts, so a mod can
read the game's own files from the player's disc, change them or build new
ones, and write the result to the virtual disc, for instance to point a
file table at an enlarged file. The player's image is never changed, and a
mod ships no game data: what it builds comes from the player's disc each
time the game starts. Reads and writes are limited to 32 MiB at a time.

`dwrc.discs` does the same for **other games the player owns**: a mod that
lists them in `uses_games` can read their discs while it loads (only read:
nothing is written to them), for instance to bring a model from Digimon
World 2003 into Digimon World. Each game's disc is the one the player chose
for it on the Games page. Players may not have every game, so check
`dwrc.discs.info(game)` first and do without, or say what's missing with
`dwrc.notify`. Release numbers differ (file numbers move between the
European, American and Japanese discs), so find data by `serial` or by
searching for it rather than by fixed sectors. `dwrc-cli run` takes the
other discs with `--other-disc <cue|bin>`.

The `ctx` passed to callbacks:

| | |
|---|---|
| `ctx:read8/16/32(addr)`, `ctx:read_s8/s16/s32(addr)` | read RAM / scratchpad / BIOS |
| `ctx:write8/16/32(addr, v)` | write RAM / scratchpad |
| `ctx:read_bytes(addr, n)`, `ctx:write_bytes(addr, str)` | bulk access |
| `ctx:reg(n or "a0")`, `ctx:set_reg(n, v)` | CPU registers |
| `ctx:pc()`, `ctx:set_pc(addr)` | program counter |
| `ctx:ret(value)` | return from the current function (at its first instruction) with `v0 = value` |
| `ctx:frame()` | frame counter (in `on_frame`) |
| `ctx:ram_size()` | the console's RAM in bytes: 2 MiB, or 8 MiB when a mod asks for it (1.10+) |
| `ctx:buttons()`, `ctx:pressed("Cross")` | controller state |
| `ctx:find(pattern [, from, to])` | the first word-aligned address in RAM (from `0x80000000` to `0x80200000` by default) where `pattern` occurs, or `nil`. The pattern is 32-bit words in hex with `?` for any digit: `"27bdffc8 3c02???? 8c42????"`. Handy for finding code that sits at different addresses in each game or release |

Writes that hit translated code automatically invalidate it, so scripts can patch code safely.

### Example: replacing a function

```lua
-- Make the function at 0x80045678 always return 1 (illustrative address).
dwrc.on_exec(0x80045678, function(ctx)
  return ctx:ret(1)
end)
```

### Example: changing the controller (a simple turbo)

While the turbo button is held, Cross is pressed for two frames and released
for two. The [Turbo mod](https://github.com/Jack-The-Gamer/DigimonWorldsReCompiled-mod-index/tree/HEAD/mods/Jack-The-Gamer@turbo) in the index is the full version: hold R2,
then any one or two buttons turbo for as long as they are held.

```lua
local hold, tap = dwrc.buttons[dwrc.options.hold], dwrc.buttons.Cross
local n = 0
dwrc.on_input(function(b)
  if (b & hold) ~= 0 then
    n = n + 1
    b = b & ~hold
    if n % 4 < 2 then b = b | tap else b = b & ~tap end
  else
    n = 0
  end
  return b
end)
```

### Example: save states

The [Save States mod](https://github.com/Jack-The-Gamer/DigimonWorldsReCompiled-mod-index/tree/HEAD/mods/Jack-The-Gamer@save-states)
is this, give or take its comments: keys 1 to 5 save, Shift + 1 to 5 load.

```lua
dwrc.on_key(function(ctx, key, mods)
  local slot = tonumber(key)
  if not slot or slot < 1 or slot > 5 or mods.ctrl or mods.alt then return end
  if mods.shift then dwrc.load_state(slot) else dwrc.save_state(slot) end
end)
```

### Example: a switch with a sign on screen

The [DW3 Disable Random Encounters mod](https://github.com/Jack-The-Gamer/DigimonWorldsReCompiled-mod-index/tree/HEAD/mods/Jack-The-Gamer@dw3-disable-random-encounters)
switches random battles off and on with the R key, and shows
`encounters-off.png` (a file in the mod's folder) in the top right corner
while they are off:

```lua
local off = false
dwrc.on_key(function(ctx, key, mods)
  if key ~= "R" or mods.ctrl or mods.alt or mods.shift then return end
  off = not off
  if off then
    dwrc.show_image("off", "encounters-off.png", { corner = "top_right", x = 6, y = 6, scale = 0.375 })
  else
    dwrc.hide_image("off")
  end
end)
```

### Example: running faster

`dwrc.set_speed` makes the whole console run faster. Sound would speed up
with it, so a mod that wants the music left alone also has to slow the game's
music driver back down and tell the sound chip which voices play music. The
[Fast-Forward mod](https://github.com/Jack-The-Gamer/DigimonWorldsReCompiled-mod-index/tree/HEAD/mods/Jack-The-Gamer@fast-forward)
does exactly that for all three games: it finds Sony's sound library with
`ctx:find`, lets the sequencer play on one tick in two (or three), and marks
the music's voices with `dwrc.set_realtime_voices`. The bare speed change is
one line:

```lua
dwrc.on_input(function(b)
  if (b & dwrc.buttons.L2) ~= 0 then dwrc.set_speed(2) else dwrc.set_speed(1) end
  return b
end)
```

## Finding addresses

The developer CLI (`dwrc-cli`, see [dev-tools.md](dev-tools.md)) can extract files from discs, disassemble the executable, run games headlessly with scripted input and dump VRAM/screenshots. Combined with a script that logs memory from `on_frame`, that is enough to locate game variables. Addresses differ between releases, so use `serials` to restrict mods to the release you studied, or find code by pattern with `ctx:find` and check it before patching. One game can be several releases, and players can switch between them on the Games page:

| `game` | Releases (`dwrc.serial`) |
|---|---|
| `dw1` | `SLUS-01032` (USA), `SLES-02914` (Europe), `SLPS-01797` (Japan) |
| `dw2` | `SLUS-01193` (USA), `SLPS-02844` (Japan) |
| `dw3` | `SLES-03936` (Digimon World 2003, Europe), `SLPS-03446` (Japan), `SLUS-01436` (USA) |

## Tips

* Use `if_address`/`if_bytes` on patches that touch overlay code, so they only apply while that overlay is loaded.
* Keep mods small and focused. Players can combine them.
* Never redistribute game data. Ship patches, scripts or tools that *transform* the player's own files instead.
