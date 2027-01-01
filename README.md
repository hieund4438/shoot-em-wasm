# Shoot 'em WASM

FPS chạy trên trình duyệt, viết bằng Rust + Bevy 0.20, build ra WebAssembly (WebGL2).

- `sim/`: toàn bộ luật chơi, không phụ thuộc engine, chạy 60 tick/giây và tất định. Đấu trường 25 cấp (bot, EXP, súng, bản đồ) ở `sim/src/io.rs`; chế độ vòng lặp 20 giây ở `sim/src/lib.rs` và `sim/src/level.rs`.
- `game/`: phần vẽ bằng Bevy (`view.rs`, `view_io.rs`, mẫu súng ở `guns.rs`) và các hàm nối với trang web (`lib.rs`).
- `web/index.html`: điều khiển, HUD, âm thanh, menu.

## Build

    rustup target add wasm32-unknown-unknown
    cargo install wasm-bindgen-cli --version 0.2.132 --locked   # phải trùng bản trong Cargo.lock
    npm i -g binaryen                                            # wasm-opt, để giảm dung lượng
    ./build.sh          # FAST=1 ./build.sh build nhanh khi đang sửa, file lớn hơn
    npx http-server dist

## Test

    cargo test --release -p sim -- --nocapture

Hai test cho bot tự chơi và in kết quả, dùng để chỉnh độ khó: số vòng cần cho mỗi đợt, và thời gian lên cấp 5/10/15/20/25.

## Giấy phép

[MIT](LICENSE)
