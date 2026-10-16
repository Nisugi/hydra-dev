//! Hydra's web page: the hub and each character, served to the home
//! network, for a phone, a tablet or another computer's browser.
//!
//! The page is a frontend beside the window, over the same board
//! ([`Sessions`]): the same characters, each shown from its seat's story.
//! It is served while the window's *Web page* setting is on, on its port,
//! and moved or stopped the moment that changes ([`serve`]). A device plays
//! only once it has said the pairing ([`pairing`]), which is in the
//! address the hub shows. While it is served it is announced on the home
//! network (`bonjour`), so the HydraFE app lists this computer.
//!
//! The page's files are plain HTML, CSS and JavaScript modules built into
//! Hydra (`assets/`): nothing to build, nothing fetched from elsewhere.

mod bonjour;
pub mod client;
pub mod follow;
pub mod highlights;
pub mod http;
pub mod injuries;
pub mod inventory;
pub mod notes;
pub mod pairing;
pub mod phone;
pub mod tasks;
pub mod trainer;
pub mod wire;
pub mod workspace;

use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use hydra_board::{Sessions, WebAt};
use tokio::net::TcpListener;
use tokio::sync::watch;

/// How long after the listener fails it is listened for again.
const LISTEN_AGAIN_AFTER: Duration = Duration::from_secs(1);

/// What every connection to the page's server shares.
#[derive(Clone, Debug)]
pub struct Server {
    /// The board the window shares.
    pub sessions: Sessions,
    /// The pairing a page must say.
    pub pairing: Arc<str>,
    /// The data folder, where each character's workspace is kept.
    pub data: Arc<Path>,
}

/// Who the page is served to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// Every device on the home network, the page announced there.
    HomeNetwork,
    /// The device Hydra runs on alone (`127.0.0.1`), not announced: the
    /// app on a phone that runs Hydra itself.
    ThisDevice,
}

/// Serve the page while it is wanted, on the port it is wanted on, to the
/// home network; the pairing kept in `data`. Where it is, or why it is
/// not, is told to the board for the hub. Returns when the board is gone.
pub async fn serve(sessions: Sessions, data: PathBuf) {
    serve_to(sessions, data, Reach::HomeNetwork).await;
}

/// [`serve`], to the devices `reach` says.
pub async fn serve_to(sessions: Sessions, data: PathBuf, reach: Reach) {
    let mut wanted = sessions.web_wanted();
    loop {
        let port = *wanted.borrow_and_update();
        match port {
            None => sessions.web_at(None),
            Some(port) => match listen(port, &data, reach).await {
                Ok((listener, pairing)) => {
                    let lan = match reach {
                        Reach::HomeNetwork => lan_address(),
                        Reach::ThisDevice => None,
                    };
                    let ip = lan.unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
                    sessions.web_at(Some(WebAt::Listening(format!(
                        "http://{ip}:{port}/#pairing={pairing}"
                    ))));
                    // Announced on the home network for as long as this
                    // listener is served.
                    let _announced = (reach == Reach::HomeNetwork)
                        .then(|| {
                            bonjour::Announced::start(port, lan)
                                .map_err(|why| {
                                    eprintln!(
                                        "[hydra] the web page is not announced on the network: {why}"
                                    );
                                })
                                .ok()
                        })
                        .flatten();
                    let server = Server {
                        sessions: sessions.clone(),
                        pairing: pairing.into(),
                        data: data.as_path().into(),
                    };
                    tokio::select! {
                        // The listener failed: listened for again after a
                        // moment, unless the setting changes meanwhile.
                        () = accept(listener, &server, (wanted.clone(), port)) => {
                            tokio::select! {
                                () = tokio::time::sleep(LISTEN_AGAIN_AFTER) => continue,
                                changed = wanted.changed() => {
                                    if changed.is_err() {
                                        return;
                                    }
                                    continue;
                                }
                            }
                        }
                        changed = wanted.changed() => {
                            if changed.is_err() {
                                return;
                            }
                            continue;
                        }
                    }
                }
                Err(why) => sessions.web_at(Some(WebAt::Failed(why))),
            },
        }
        if wanted.changed().await.is_err() {
            return;
        }
    }
}

/// A listener at `port` on every address of this computer, or on this
/// device alone, as `reach` says; and the pairing kept in `data`.
async fn listen(
    port: u16,
    data: &std::path::Path,
    reach: Reach,
) -> Result<(TcpListener, String), String> {
    let pairing = pairing::pairing(data)?;
    let on = match reach {
        Reach::HomeNetwork => Ipv4Addr::UNSPECIFIED,
        Reach::ThisDevice => Ipv4Addr::LOCALHOST,
    };
    let listener = TcpListener::bind((on, port))
        .await
        .map_err(|why| format!("The web page cannot be served on port {port}: {why}"))?;
    Ok((listener, pairing))
}

/// The most connections served at once: a home network's phones and
/// browsers are a handful, and anyone on it could otherwise open thousands.
const CONNECTIONS_MOST: usize = 32;

/// Answer each connection to `listener`, until the listener fails. A
/// connection that fails on its way in is passed over; one past
/// `CONNECTIONS_MOST` is closed at once.
pub async fn accept(
    listener: TcpListener,
    server: &Server,
    wanted: (watch::Receiver<Option<u16>>, u16),
) {
    let serving = Arc::new(tokio::sync::Semaphore::new(CONNECTIONS_MOST));
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                let Ok(permit) = Arc::clone(&serving).try_acquire_owned() else {
                    drop(stream);
                    continue;
                };
                let _ = stream.set_nodelay(true);
                let answer = http::answer(stream, server.clone(), (wanted.0.clone(), wanted.1));
                tokio::spawn(hydra_mem::task(hydra_mem::Part::WebPage, async move {
                    answer.await;
                    drop(permit);
                }));
            }
            Err(why) if one_connections(&why) => {}
            Err(why) => {
                eprintln!("[hydra] the web page stopped listening: {why}");
                return;
            }
        }
    }
}

/// Whether `why` is one connection's failure on its way in, not the
/// listener's.
fn one_connections(why: &std::io::Error) -> bool {
    matches!(
        why.kind(),
        ErrorKind::ConnectionAborted
            | ErrorKind::ConnectionReset
            | ErrorKind::ConnectionRefused
            | ErrorKind::Interrupted
            | ErrorKind::TimedOut
            | ErrorKind::WouldBlock
    )
}

/// This computer's address on the home network: the one its traffic out
/// leaves from. A socket is pointed at an address reserved for examples;
/// nothing is sent.
fn lan_address() -> Option<IpAddr> {
    let socket = std::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_unspecified()).then_some(ip)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A connection that fails on its way in is passed over; anything
    /// else ends the listening, to be listened for again.
    #[test]
    fn only_one_connections_failure_is_passed_over() {
        assert!(one_connections(&std::io::Error::from(
            ErrorKind::ConnectionReset
        )));
        assert!(!one_connections(&std::io::Error::other(
            "the listener is gone"
        )));
    }
}
