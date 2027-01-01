//! The connection to a LAN server, on a thread of its own. It speaks the same messages over the same
//! WebSocket as the page does.

use std::{
    sync::{
        Mutex, PoisonError,
        mpsc::{Receiver, Sender, channel},
    },
    time::{Duration, Instant},
};

use futures_util::{SinkExt, StreamExt};
use sim::lan::{ToPage, ToServer, pack, unpack};
use tokio::{
    net::TcpStream,
    sync::mpsc::{UnboundedReceiver, UnboundedSender, error::TryRecvError, unbounded_channel},
    time::{interval, sleep, timeout},
};
use tokio_tungstenite::{
    client_async,
    tungstenite::{
        Message,
        client::IntoClientRequest,
        http::{HeaderValue, header::ORIGIN},
    },
};

const PORT: u16 = 8080;
const PATIENCE: Duration = Duration::from_secs(4);
/// The server pings every four seconds, so after this long without a word it is gone.
const GONE: Duration = Duration::from_secs(12);
const AGAIN: Duration = Duration::from_secs(2);

pub enum News {
    Online,
    Message(ToPage),
    /// The connection is lost or did not come about. It keeps trying.
    Offline,
    /// Trying again is no use.
    Refused(&'static str),
}

/// Dropping this closes the connection.
pub struct Link {
    out: UnboundedSender<ToServer>,
    inbox: Mutex<Receiver<News>>,
}

impl Link {
    /// Connect to `host`, which [`address`] made, and again whenever the connection is lost.
    pub fn open(host: String) -> Self {
        let (out, waiting) = unbounded_channel();
        let (news, inbox) = channel();
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
            match runtime {
                Ok(runtime) => runtime.block_on(stay(&host, waiting, &news)),
                Err(_) => drop(news.send(News::Refused("This computer did not allow a network connection."))),
            }
        });
        Self { out, inbox: Mutex::new(inbox) }
    }

    pub fn send(&self, message: ToServer) {
        let _ = self.out.send(message);
    }

    pub fn news(&self) -> Vec<News> {
        self.inbox.lock().unwrap_or_else(PoisonError::into_inner).try_iter().collect()
    }
}

/// Host and port from what somebody typed or copied out of a browser.
pub fn address(typed: &str) -> Option<String> {
    let rest = typed.trim();
    let rest = rest.split_once("://").map_or(rest, |(_, r)| r);
    let rest = rest.split('/').next()?;
    let (host, port) = match rest.split_once(':') {
        Some((host, port)) => (host, port.parse().ok().filter(|p| *p > 0)?),
        None => (rest, PORT),
    };
    let fine = !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || ".-".contains(c));
    fine.then(|| format!("{host}:{port}"))
}

enum End {
    /// The player left.
    Left,
    Lost,
    Refused(&'static str),
}

async fn stay(host: &str, mut waiting: UnboundedReceiver<ToServer>, news: &Sender<News>) {
    loop {
        match talk(host, &mut waiting, news).await {
            End::Left => return,
            End::Refused(why) => return drop(news.send(News::Refused(why))),
            End::Lost => {
                if news.send(News::Offline).is_err() {
                    return;
                }
            }
        }
        sleep(AGAIN).await;
        // Whatever was meant for the lost connection is old by now.
        loop {
            match waiting.try_recv() {
                Ok(_) => {}
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }
    }
}

async fn talk(host: &str, waiting: &mut UnboundedReceiver<ToServer>, news: &Sender<News>) -> End {
    const NOT_A_GAME: End = End::Refused("Something answers at this address, but it is not this game.");
    let Ok(Ok(stream)) = timeout(PATIENCE, TcpStream::connect(host)).await else { return End::Lost };
    // Small messages have to leave at once.
    let _ = stream.set_nodelay(true);
    let Ok(mut request) = format!("ws://{host}/lan").into_client_request() else { return NOT_A_GAME };
    let Ok(origin) = HeaderValue::from_str(&format!("http://{host}")) else { return NOT_A_GAME };
    // The server takes only players who come from its own page or know its address.
    request.headers_mut().insert(ORIGIN, origin);
    let mut socket = match timeout(PATIENCE, client_async(request, stream)).await {
        Ok(Ok((socket, _))) => socket,
        Ok(Err(tokio_tungstenite::tungstenite::Error::Io(_))) | Err(_) => return End::Lost,
        Ok(Err(_)) => return NOT_A_GAME,
    };
    if news.send(News::Online).is_err() {
        return End::Left;
    }
    let mut heard = Instant::now();
    let mut check = interval(Duration::from_secs(1));
    loop {
        tokio::select! {
            message = socket.next() => {
                let Some(Ok(message)) = message else { return End::Lost };
                heard = Instant::now();
                if let Message::Binary(bytes) = message {
                    let Some(message) = unpack(&bytes) else {
                        return End::Refused("That game is a different version. Everybody needs the same one.");
                    };
                    if news.send(News::Message(message)).is_err() {
                        return End::Left;
                    }
                }
            }
            message = waiting.recv() => {
                let Some(message) = message else {
                    let _ = timeout(AGAIN, socket.close(None)).await;
                    return End::Left;
                };
                if !matches!(timeout(GONE, socket.send(Message::Binary(pack(&message).into()))).await, Ok(Ok(()))) {
                    return End::Lost;
                }
            }
            _ = check.tick() => {
                if heard.elapsed() > GONE {
                    return End::Lost;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::{Input, raid::{Stage, TEAM}};

    #[test]
    fn understands_addresses() {
        for (typed, host) in [
            (" 192.168.1.5 ", "192.168.1.5:8080"),
            ("http://192.168.1.5:9000/", "192.168.1.5:9000"),
            ("living-room", "living-room:8080"),
        ] {
            assert_eq!(address(typed).as_deref(), Some(host));
        }
        for typed in ["", "  ", "a b", "a:x", "a:0", "a:99999", "http://", "a@b"] {
            assert_eq!(address(typed), None, "{typed}");
        }
    }

    /// Waits for news that `f` likes.
    fn wait<T>(link: &Link, mut f: impl FnMut(News) -> Option<T>) -> T {
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end {
            if let Some(found) = link.news().into_iter().find_map(&mut f) {
                return found;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!("nothing came");
    }

    #[test]
    fn two_desktops_play_a_round_on_a_real_server() {
        let server = server::start(None).unwrap();
        let links = [0, 1].map(|side| {
            let link = Link::open(format!("127.0.0.1:{}", server.port));
            wait(&link, |n| matches!(n, News::Online).then_some(()));
            link.send(ToServer::Name(format!("Player {side}")));
            link.send(ToServer::Join(side));
            wait(&link, |n| matches!(n, News::Message(ToPage::Lobby(l)) if l.you == Some(side * TEAM)).then_some(()));
            link
        });
        links[0].send(ToServer::Start);
        for link in &links {
            link.send(ToServer::Act(Input::default()));
            wait(link, |n| matches!(n, News::Message(ToPage::Snapshot(_))).then_some(()));
            link.send(ToServer::Ready);
        }
        for link in &links {
            wait(link, |n| matches!(n, News::Message(ToPage::Snapshot(s)) if s.stage == Stage::Live).then_some(()));
        }
        let [a, b] = links;
        drop(b);
        wait(&a, |n| matches!(n, News::Message(ToPage::Lobby(l)) if l.places[TEAM].is_none()).then_some(()));
        // The one who hosts goes away.
        drop(server);
        wait(&a, |n| matches!(n, News::Offline).then_some(()));
    }
}
