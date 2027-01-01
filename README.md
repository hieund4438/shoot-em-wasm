# Shoot 'em WASM

A first-person shooter that runs in the browser, written in Rust with [Bevy](https://bevyengine.org) 0.20 and compiled to WebAssembly (WebGL2). The menu and HUD around it use [Leptos](https://leptos.dev) 0.8. No server needed.

## Game modes

- **Arena**: an .io-style free-for-all against 11 bots, which also fight each other, collect EXP and level up. There are 25 levels. Each one adds health, and every second level brings a new gun, from a Glock 17 to an M134 Minigun. Standing still makes shots more accurate, while running or jumping spreads them and makes the gun kick. Dying costs half of the EXP towards the next level, never a level. Your level is saved in the browser.
- **5v5 bomb mode**: you and four bots against five others, on a map with two bomb sites. There are two maps: Depot, an open yard with containers, and Borgo, a small Italian town with alleys, a market, stairs and a house to fight through. Attackers plant the bomb and guard it for 35 seconds, defenders stop or defuse it. Kills and rounds earn money for guns, armor and a defuse kit, and guns have recoil. Sides swap after five rounds, and the first team to six wins.
- **20-second time loop**: clear each wave within 20 seconds. When time runs out it rewinds, and recordings of your earlier runs fight alongside you. Six waves, up to six loops each.

## Controls

| Action | Keyboard and mouse | Touch |
| --- | --- | --- |
| Move | WASD or arrow keys | Drag on the left side |
| Aim | Mouse | Drag on the right side, or tilt the phone (turn it on in the menu) |
| Shoot | Left click | Fire button, or automatic when aimed at a target |
| Jump | Space | Jump button |
| Reload | R | Reload button |
| Plant or defuse (bomb mode only) | Hold E | Hold the bomb button |
| Buy before a round (bomb mode only) | 1 to 9, then Enter to start | Tap in the shop |
| Rewind early (time loop only) | Q | Rewind button |
| Pause | Esc or P | Pause button |

## Download and play

Get `shoot-em-wasm.html` from the [latest release](https://github.com/hieund4438/shoot-em-wasm/releases/latest) and open it in a desktop browser with WebGL2, such as Chrome, Edge or Firefox. It is the whole game in one file, with nothing to install, and it also works offline.

## Build and run

You need Rust and Node.js, and Bash to run the build script.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.132 --locked   # must match Cargo.lock
./build.sh
npx http-server dist
```

Then open the address that `http-server` prints.

- The first release build takes several minutes. `FAST=1 ./build.sh` makes later rebuilds quicker, at the cost of a larger file.
- If `wasm-opt` from [Binaryen](https://github.com/WebAssembly/binaryen) is on your `PATH`, release builds use it to shrink the file. This step is slow.
- `node package.mjs` packs `dist/` into the single file that releases offer.
- Tilt aiming needs a secure page (HTTPS or localhost).

## Project layout

| Path | Contents |
| --- | --- |
| `sim/` | All game rules, with no engine code. Fixed 60 ticks per second. |
| `sim/src/io.rs` | Arena mode: map, bots, guns, EXP and levels |
| `sim/src/raid.rs` | Bomb mode: maps, rounds, money, guns with recoil, and bots |
| `sim/src/town.rs` | The Borgo map: walls, stairs, props and where bots go |
| `sim/src/nav.rs` | How bots find their way, over stairs and bridges too |
| `sim/src/lib.rs`, `sim/src/level.rs` | Time-loop mode, plus the movement shared by all modes |
| `game/` | Bevy rendering |
| `app/` | The page, in Leptos: menu, HUD, controls and sound. This is the crate that gets compiled to WebAssembly. |
| `web/` | HTML with the loading screen, and the style sheet |

## Tests

```sh
cargo test --release -p sim -- --nocapture
```

Three of the tests let bots play the game and print the results, which helps with balancing: how many loops each wave takes, how long it takes to reach levels 5, 10, 15, 20 and 25, and how bomb-mode rounds end.

## License

[MIT](LICENSE)
