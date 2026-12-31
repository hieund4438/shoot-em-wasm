# Vòng lặp 20 giây (time-loop arena)

FPS chạy trên trình duyệt, viết bằng Rust + Bevy 0.20, build ra WebAssembly (WebGL2).

- `sim/`: toàn bộ luật chơi, không phụ thuộc engine, chạy 60 tick/giây và tất định. Bản đồ, địch và các đợt ở `sim/src/level.rs`.
- `game/`: phần vẽ bằng Bevy (`view.rs`) và các hàm nối với trang web (`lib.rs`).
- `web/index.html`: điều khiển, HUD, âm thanh, menu.

## Build

    rustup target add wasm32-unknown-unknown
    cargo install wasm-bindgen-cli --version 0.2.132 --locked   # phải trùng bản trong Cargo.lock
    npm i -g binaryen                                            # wasm-opt, để giảm dung lượng
    ./build.sh          # FAST=1 ./build.sh bỏ qua bước nén
    npx http-server dist

## Test

    cargo test --release -p sim -- --nocapture

Test cuối cho một bot vụng về chơi hết 6 đợt và in số vòng nó cần, dùng để chỉnh độ khó.
