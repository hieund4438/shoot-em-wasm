//! Compresses the page in dist/ so that it travels inside the server.

use std::{env, fs, io::Write, path::Path};

use flate2::{Compression, write::GzEncoder};

fn main() {
    let dist = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../dist");
    let out = env::var("OUT_DIR").unwrap();
    println!("cargo::rerun-if-changed={}", dist.display());
    for name in ["index.html", "style.css", "game.js", "game_bg.wasm"] {
        let path = dist.join(name);
        println!("cargo::rerun-if-changed={}", path.display());
        let mut bytes = fs::read(&path).unwrap_or_else(|_| {
            println!("cargo::warning=dist/{name} is missing. Run ./build.sh first, or the server has no game to offer.");
            vec![]
        });
        if name == "index.html" {
            // Tells the page that it can reach a LAN server where it came from.
            bytes = String::from_utf8(bytes).unwrap().replacen("<head>", "<head>\n<meta name=\"lan\">", 1).into_bytes();
        }
        let mut gz = GzEncoder::new(vec![], Compression::best());
        gz.write_all(&bytes).unwrap();
        fs::write(Path::new(&out).join(format!("{name}.gz")), gz.finish().unwrap()).unwrap();
    }
}
