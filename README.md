# Shoot 'em WASM

A first-person shooter for the browser and for Windows, written in Rust with [Bevy](https://bevyengine.org) 0.20. Play alone against bots, or with up to ten people over a local network.

- **In the browser**: the game compiled to WebAssembly (WebGL2), with a menu and HUD in [Leptos](https://leptos.dev) 0.8. It has all three game modes, and also plays on phones and tablets.
- **Desktop app**: a native Windows program that needs no browser. It has the arena and the bomb mode, and can host matches for others.
- **Local network**: the bomb mode for up to ten people. Browsers and desktop apps play in the same match.

## Game modes

- **Arena**: an .io-style free-for-all against 11 bots, which also fight each other, collect EXP and level up. There are 25 levels. Each one adds health, and every second level brings a new gun, from a Glock 17 to an M134 Minigun. Standing still makes shots more accurate, while running or jumping spreads them and makes the gun kick. Dying costs half of the EXP towards the next level, never a level. Your level is saved in the browser, or on your computer in the desktop app.
- **5v5 bomb mode**: you and four bots against five others, on a map with two bomb sites. There are five maps: Depot, an open yard with containers; Borgo, a small Italian town with alleys, a market, stairs and a house to fight through; Dust, a larger 100 m × 100 m desert town with Long A, Mid doors, a catwalk overpass and B tunnels; Medina, a walled desert market town with a covered bazaar, a rampart walk and a palace courtyard; and Serra, a Mediterranean hill village with stone lanes, a church square on a terrace and a footbridge over the middle lane. Attackers plant the bomb and guard it for 35 seconds, defenders stop or defuse it. Kills and rounds earn money for guns, armor and a defuse kit, and guns have recoil. An announcer tells when the bomb is planted or defused and who wins. Everybody carries a pistol, a knife and, once bought, a bigger gun. Whoever goes down leaves their best gun on the ground until the end of the round, with the rounds that were in it, and anyone can take it. You choose how many rounds a match has, from 2 to 30 (10 unless you change it). All of them are played, the sides swap after half of them (rounded down), and a match can end in a draw.
- **20-second time loop**: clear each wave within 20 seconds. When time runs out it rewinds, and recordings of your earlier runs fight alongside you. Six waves, up to six loops each.

In the arena and the bomb mode you always have a knife. It reaches two metres, takes down almost anyone with one stab in the back, and lets you run faster while you hold it.

## Sound

Wear headphones: shots, steps and the bomb come from where they happen, in front or behind, above or below. In the arena and the bomb mode, running can be heard from up to 26 metres away. Walking is much quieter, a knife in hand helps too, and a landing after a jump is the loudest step of all. Every gun has its own sound, so you can tell what an opponent holds. Walls make everything behind them quieter and duller. Bots do not listen.

## Controls

| Action | Keyboard and mouse | Touch |
| --- | --- | --- |
| Move | WASD or arrow keys | Drag on the left side |
| Walk quietly | Hold Shift | Drag only a little |
| Aim | Mouse | Drag on the right side, or tilt the phone (turn it on in the menu) |
| Shoot | Left click | Fire button, or automatic when aimed at a target |
| Jump | Space | Jump button |
| Reload | R | Reload button |
| Change weapons (not in the time loop) | 1 to 3, mouse wheel, or Q for the last one | Arrows button |
| Plant or defuse (bomb mode only) | Hold E | Hold the bomb button |
| Pick up a gun (bomb mode only) | E | Tap the bomb button |
| Buy before a round (bomb mode only) | 1 to 9, then Enter to start | Tap in the shop |
| Rewind early (time loop only) | Q | Rewind button |
| Pause | Esc or P | Pause button |

## Download and play

Get `shoot-em-wasm.html` from the [latest release](https://github.com/hieund4438/shoot-em-wasm/releases/latest) and open it in a desktop browser with WebGL2, such as Chrome, Edge or Firefox. It is the whole game in one file, with nothing to install, and it also works offline.

## Desktop app

`shoot-em.exe`, in `shoot-em-desktop.zip` of the [latest release](https://github.com/hieund4438/shoot-em-wasm/releases/latest), is a native Windows program that plays the arena, and the bomb mode alone with bots or over a local network. The time loop is only in the browser so far.

- **Host a match** starts a match and shows its address. Others join from the desktop app or open the address in a browser.
- To join, type the address that the host sees, such as `192.168.1.5:8080`, and choose **Join**. A server started with `shoot-em-lan` works too.
- Everybody needs the same version of the game.
- Keys are the same as in the browser, except that only Esc pauses. In the shop, press a number to buy and Enter when you are done. F11 switches fullscreen.
- `--host` and `--join <address>` skip the first screen.

The notes about Windows warnings, the firewall and guest Wi-Fi below apply here as well.

## Play over a local network

One computer hosts the match, and everybody plays in a browser or in the desktop app. Nothing else has to be installed.

1. Choose **Host a match** in the desktop app, which shows an address such as `192.168.1.5:8080`. Without the desktop app, start the server `shoot-em-lan` instead, which opens the game in that computer's browser and prints the addresses. It is not among the downloads, so [build it](#build-and-run) first.
2. Other players on the same network open one of those addresses. If there are several, the first is the likeliest to work.
3. Everybody enters a name and joins a team, and anyone who is in can choose the map and the number of rounds and start the match. Bots take the free places.

People can join during a match, and when somebody leaves, a bot takes over. A round starts once everybody has pressed the ready button, or after 15 seconds. The match does not stop while somebody has the menu open.

- **Windows** may warn about an unknown app, because the program is not signed: choose **More info**, then **Run anyway**. When the firewall asks, allow access on private networks.
- Guest Wi-Fi often keeps devices from reaching each other.
- Tilt aiming does not work this way, because browsers allow it only on secure pages.
- Anyone on the network can join, and there is no password. The server is not meant for the open internet.
- `shoot-em-lan --port 9000` picks a port, and `--no-open` keeps the browser closed.

## Build and run

You need Rust and Node.js, and Bash to run the build script. `rustup` fetches the Rust version in `rust-toolchain.toml` by itself.

```sh
cargo install wasm-bindgen-cli --version 0.2.132 --locked   # must match Cargo.lock
./build.sh
npx http-server dist
```

Then open the address that `http-server` prints.

- The first release build takes several minutes. `FAST=1 ./build.sh` makes later rebuilds quicker, at the cost of a larger file.
- If `wasm-opt` from [Binaryen](https://github.com/WebAssembly/binaryen) is on your `PATH`, release builds use it to shrink the file. This step is slow.
- `node package.mjs` packs `dist/` into the single file that releases offer.
- Tilt aiming needs a secure page (HTTPS or localhost).
- `cargo run --release -p server` starts the LAN server. It contains the page from `dist/`, so run `build.sh` first. To build the `.exe` on Linux, install `mingw-w64` and add `--target x86_64-pc-windows-gnu` to `cargo build --release -p server`.
- `cargo run --release -p desktop` starts the desktop app. It also contains the page from `dist/`, for the browsers that join a match it hosts, and its `.exe` is built the same way with `-p desktop`. On Linux it needs the ALSA development files (`libasound2-dev` on Debian and Ubuntu).

## Project layout

| Path | Contents |
| --- | --- |
| `sim/` | All game rules, with no engine code. Fixed 60 ticks per second. |
| `sim/src/io.rs` | Arena mode: map, bots, guns, EXP and levels |
| `sim/src/raid.rs`, `sim/src/raid/` | Bomb mode: rounds and the bomb, with the list of maps, the shop, fights and bots in files of their own |
| `sim/src/town.rs` | The Borgo map: walls, stairs, props and where bots go |
| `sim/src/dust.rs` | The Dust map: a larger desert town inspired by classic 5v5 bomb layouts |
| `sim/src/medina.rs` | The Medina map: a walled desert market town with a bazaar and a palace courtyard |
| `sim/src/serra.rs` | The Serra map: a hill village with a church square and a footbridge |
| `sim/src/knife.rs` | The knife of the arena and the bomb mode |
| `sim/src/nav.rs` | How bots find their way, over stairs and bridges too |
| `sim/src/lib.rs`, `sim/src/level.rs` | Time-loop mode, plus the movement shared by all modes |
| `sim/src/lan.rs` | What the LAN server and the players' pages or desktop apps send each other |
| `server/` | The LAN server: offers the page, and runs the match at 60 ticks per second |
| `game/` | Bevy rendering, what a HUD has to show, what everything sounds like, and the announcer's voice |
| `app/` | The page, in Leptos: menu, HUD, controls and sound. This is the crate that gets compiled to WebAssembly. |
| `desktop/` | The desktop app: menu, HUD, controls and sound with Bevy and without a browser |
| `web/` | HTML with the loading screen, and the style sheet |
| `build.sh`, `package.mjs` | Build the page, and pack it into a single file |
| `.github/` | The workflow that tests, builds and releases, and the text for release notes |

## Tests

```sh
cargo test --release -p sim -p game -p server -p desktop -- --nocapture
```

On Linux the desktop app's tests need the ALSA development files too. Three of the tests let bots play the game and print the results, which helps with balancing: how many loops each wave takes, how long it takes to reach levels 5, 10, 15, 20 and 25, and how bomb-mode rounds end. Another one prints how soon the two teams can see each other on each map.

## Releases

GitHub Actions tests and builds every pull request and starts the desktop app on Windows, and the built downloads are attached to the run for a week. To publish a new version:

1. Raise `version` in the `Cargo.toml` of all five crates, for example to `0.5.0`, and run `cargo check -p sim` so that `Cargo.lock` follows.
2. Merge that into `main`.

If `main` has a version without a tag yet, the [build workflow](.github/workflows/build.yml) tags it and publishes a release with `shoot-em-wasm.html` and `shoot-em-desktop.zip`. The notes are the text in [`.github/release-notes.md`](.github/release-notes.md), followed by the pull requests since the last version. They can be edited on GitHub afterwards.

## License

[MIT](LICENSE). The fonts in `desktop/fonts/` are under the SIL Open Font License, which is included there. Where the [head measurements](desktop/hrtf/README.md) for 3D sound and the [announcer's voice](game/voice/README.md) come from is written next to them.
