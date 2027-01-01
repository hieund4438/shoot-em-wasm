//! Hosts the bomb mode for a local network: one program that offers the game's page and runs the
//! match that everybody joins from it.

mod room;

use std::{
    net::IpAddr,
    sync::mpsc::{Receiver, Sender, TryRecvError, channel},
    time::{Duration, Instant},
};

use axum::{
    Router,
    body::Bytes,
    extract::{
        State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
    serve::ListenerExt,
};
use sim::lan::{ToServer, unpack};
use tokio::{net::TcpListener, sync::mpsc};

use room::{Id, Room};

const PORT: u16 = 8080;
/// Largest message a page has reason to send, in bytes.
const MOST: usize = 512;
/// Messages waiting for a slow connection.
const WAITING: usize = 32;
const PING: Duration = Duration::from_secs(4);
const GONE: Duration = Duration::from_secs(12);

const HELP: &str = "Hosts Shoot 'em WASM for everybody on your local network.

Usage: shoot-em-lan [--port <number>] [--no-open]

  --port <number>  Use this port. Without it, the first free one from 8080 on.
  --no-open        Do not open the game in this computer's browser.";

enum News {
    Connected(Id, mpsc::Sender<Vec<u8>>),
    Said(Id, ToServer),
    Gone(Id),
}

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

#[tokio::main]
async fn main() {
    let options = match options(std::env::args().skip(1)) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}\n\n{HELP}");
            std::process::exit(2);
        }
    };
    if let Err(e) = serve(options).await {
        eprintln!("\nThe server cannot run: {e}");
        // Started with a double click, the window would close before anyone can read this.
        if cfg!(windows) {
            eprintln!("Press Enter to close.");
            let _ = std::io::stdin().read_line(&mut String::new());
        }
        std::process::exit(1);
    }
}

async fn serve(options: Options) -> std::io::Result<()> {
    let listener = match options.port {
        Some(port) => TcpListener::bind(("0.0.0.0", port)).await?,
        None => first_free().await?,
    };
    let port = listener.local_addr()?.port();
    let (news, inbox) = channel();
    std::thread::spawn(move || run(inbox));

    let all = addresses();
    if all.is_empty() {
        println!("Shoot 'em WASM is ready, but this computer does not seem to be on a network.");
    } else {
        println!("Shoot 'em WASM is ready. Players on your network open one of these in a browser:\n");
        for ip in all {
            println!("    http://{ip}:{port}");
        }
    }
    println!("\nOn this computer: http://localhost:{port}");
    println!("If Windows asks about the firewall, allow access on private networks.");
    println!("Keep this window open while you play. Close it to stop the server.");
    if options.open {
        open(&format!("http://localhost:{port}"));
    }

    // Small messages have to leave at once.
    let listener = listener.tap_io(|io| {
        let _ = io.set_nodelay(true);
    });
    axum::serve(listener, router(news)).await
}

async fn first_free() -> std::io::Result<TcpListener> {
    let mut last = None;
    for port in PORT..PORT + 10 {
        match TcpListener::bind(("0.0.0.0", port)).await {
            Ok(l) => return Ok(l),
            Err(e) => last = Some(e),
        }
    }
    Err(last.expect("tried at least one port"))
}

/// This computer's addresses, the likeliest first.
fn addresses() -> Vec<IpAddr> {
    // Nothing is sent: this only asks which address would be used to get out.
    let main = std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| s.connect("192.0.2.1:9").and_then(|_| s.local_addr()))
        .map(|a| a.ip())
        .ok()
        .filter(|ip| !ip.is_loopback() && !ip.is_unspecified());
    let others: Vec<IpAddr> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .iter()
        .filter(|i| !i.is_loopback() && !i.is_link_local())
        .map(|i| i.ip())
        .filter(|ip| ip.is_ipv4() && Some(*ip) != main)
        .collect();
    main.into_iter().chain(others).collect()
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

/// The room's own thread: 60 even ticks per second.
fn run(inbox: Receiver<News>) {
    let mut room = Room::default();
    let tick = Duration::from_secs(1) / sim::HZ;
    let mut next = Instant::now();
    loop {
        loop {
            match inbox.try_recv() {
                Ok(News::Connected(id, out)) => room.connect(id, out),
                Ok(News::Said(id, message)) => room.hear(id, message),
                Ok(News::Gone(id)) => room.disconnect(id),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }
        room.step();
        next += tick;
        let now = Instant::now();
        if now > next + Duration::from_millis(250) {
            // The computer slept or was overloaded: go on from here instead of rushing after it.
            next = now;
        }
        std::thread::sleep(next.saturating_duration_since(now));
    }
}

macro_rules! embedded {
    ($name:literal, $kind:literal) => {
        get(|| async {
            let headers = [
                (header::CONTENT_TYPE, $kind),
                (header::CONTENT_ENCODING, "gzip"),
                // A page from an older server would not understand this one.
                (header::CACHE_CONTROL, "no-store"),
            ];
            (headers, Bytes::from_static(include_bytes!(concat!(env!("OUT_DIR"), "/", $name, ".gz"))))
        })
    };
}

fn router(news: Sender<News>) -> Router {
    Router::new()
        .route("/", embedded!("index.html", "text/html; charset=utf-8"))
        .route("/style.css", embedded!("style.css", "text/css"))
        .route("/game.js", embedded!("game.js", "text/javascript"))
        .route("/game_bg.wasm", embedded!("game_bg.wasm", "application/wasm"))
        .route("/lan", get(join))
        .with_state(news)
}

async fn join(headers: HeaderMap, State(news): State<Sender<News>>, ws: WebSocketUpgrade) -> Response {
    if !same_origin(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    ws.max_message_size(MOST).on_upgrade(|socket| talk(socket, news))
}

/// Other websites open in a player's browser have no business here.
fn same_origin(headers: &HeaderMap) -> bool {
    let text = |name| headers.get(name).and_then(|v| v.to_str().ok());
    let origin = text(header::ORIGIN).and_then(|o| o.split_once("://")).map(|(_, host)| host);
    origin.is_some() && origin == text(header::HOST)
}

/// Carry messages between one page and the room until either is gone.
async fn talk(mut socket: WebSocket, news: Sender<News>) {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let (out, mut waiting) = mpsc::channel(WAITING);
    if news.send(News::Connected(id, out)).is_err() {
        return;
    }
    let mut ping = tokio::time::interval(PING);
    let mut heard = Instant::now();
    loop {
        tokio::select! {
            message = socket.recv() => {
                let Some(Ok(message)) = message else { break };
                heard = Instant::now();
                if let Message::Binary(bytes) = message {
                    let Some(said) = unpack(&bytes) else { break };
                    let _ = news.send(News::Said(id, said));
                }
            }
            Some(bytes) = waiting.recv() => {
                // A laptop that lost its Wi-Fi does not say so.
                let sent = tokio::time::timeout(GONE, socket.send(Message::Binary(bytes.into()))).await;
                if !matches!(sent, Ok(Ok(()))) {
                    break;
                }
            }
            _ = ping.tick() => {
                if heard.elapsed() > GONE || socket.send(Message::Ping(Bytes::new())).await.is_err() {
                    break;
                }
            }
        }
    }
    let _ = news.send(News::Gone(id));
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

    #[test]
    fn only_its_own_page_may_connect() {
        let ask = |origin: Option<&str>| {
            let mut h = HeaderMap::new();
            h.insert(header::HOST, "192.168.1.5:8080".parse().unwrap());
            if let Some(o) = origin {
                h.insert(header::ORIGIN, o.parse().unwrap());
            }
            same_origin(&h)
        };
        assert!(ask(Some("http://192.168.1.5:8080")));
        assert!(!ask(Some("https://example.com")));
        assert!(!ask(None));
    }
}
