//! The LAN server as a program of its own. Players use it from their browsers.

const HELP: &str = "Hosts Shoot 'em WASM for everybody on your local network.

Usage: shoot-em-lan [--port <number>] [--no-open]

  --port <number>  Use this port. Without it, the first free one from 8080 on.
  --no-open        Do not open the game in this computer's browser.";

struct Options {
    port: Option<u16>,
    open: bool,
}

fn options(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut o = Options { port: None, open: true };
    while let Some(arg) = args.next() {
        match &*arg {
            "--no-open" => o.open = false,
            "--port" => {
                let port = args.next().and_then(|p| p.parse().ok()).filter(|p| *p > 0);
                o.port = Some(port.ok_or("--port needs a number from 1 to 65535.")?);
            }
            _ => return Err(format!("Unknown option {arg}")),
        }
    }
    Ok(o)
}

fn main() {
    let options = match options(std::env::args().skip(1)) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}\n\n{HELP}");
            std::process::exit(2);
        }
    };
    if let Err(e) = serve(options) {
        eprintln!("\nThe server cannot run: {e}");
        // Started with a double click, the window would close before anyone can read this.
        if cfg!(windows) {
            eprintln!("Press Enter to close.");
            let _ = std::io::stdin().read_line(&mut String::new());
        }
        std::process::exit(1);
    }
}

fn serve(options: Options) -> std::io::Result<()> {
    let server = server::start(options.port)?;
    let port = server.port;
    if server.addresses.is_empty() {
        println!("Shoot 'em WASM is ready, but this computer does not seem to be on a network.");
    } else {
        println!("Shoot 'em WASM is ready. Players on your network open one of these in a browser:\n");
        for ip in &server.addresses {
            println!("    http://{ip}:{port}");
        }
    }
    println!("\nOn this computer: http://localhost:{port}");
    println!("If Windows asks about the firewall, allow access on private networks.");
    println!("Keep this window open while you play. Close it to stop the server.");
    if options.open {
        open(&format!("http://localhost:{port}"));
    }
    loop {
        std::thread::park();
    }
}

fn open(url: &str) {
    let (program, args): (_, &[&str]) = if cfg!(windows) {
        ("explorer", &[url])
    } else if cfg!(target_os = "macos") {
        ("open", &[url])
    } else {
        ("xdg-open", &[url])
    };
    // Without a browser the addresses above still work.
    let _ = std::process::Command::new(program)
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_options() {
        let read = |line: &str| options(line.split_whitespace().map(String::from));
        let o = read("--port 9000 --no-open").ok().unwrap();
        assert_eq!((o.port, o.open), (Some(9000), false));
        assert!(read("").ok().unwrap().open);
        for bad in ["--port", "--port x", "--port 0", "--huh"] {
            assert!(read(bad).is_err(), "{bad}");
        }
    }
}
