//! Hydra's web page: the hub and each character, served to the home
//! network, for a phone, a tablet or another computer's browser.
//!
//! The page is a frontend beside the window, over the same board
//! ([`Sessions`]): the same characters, each shown from its seat's story.
//! It is served while the window's *Web page* setting is on, on its port,
//! and moved or stopped the moment that changes ([`serve`]). A device plays
//! only once it has said the pairing ([`pairing`]), which is in the
//! address the hub shows.
//!
//! The page's files are plain HTML, CSS and JavaScript modules built into
//! Hydra (`assets/`): nothing to build, nothing fetched from elsewhere.

pub mod client;
pub mod follow;
pub mod highlights;
pub mod http;
pub mod injuries;
pub mod inventory;
pub mod pairing;
pub mod tasks;
pub mod wire;
pub mod workspace;

use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hydra_gui::{Sessions, WebAt};
use tokio::net::TcpListener;
use tokio::sync::watch;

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

/// Serve the page while it is wanted, on the port it is wanted on, to the
/// home network; the pairing kept in `data`. Where it is, or why it is
/// not, is told to the board for the hub. Returns when the board is gone.
pub async fn serve(sessions: Sessions, data: PathBuf) {
    let mut wanted = sessions.web_wanted();
    loop {
        let port = *wanted.borrow_and_update();
        match port {
            None => sessions.web_at(None),
            Some(port) => match listen(port, &data).await {
                Ok((listener, pairing)) => {
                    let ip = lan_address().unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
                    sessions.web_at(Some(WebAt::Listening(format!(
                        "http://{ip}:{port}/#pairing={pairing}"
                    ))));
                    let server = Server {
                        sessions: sessions.clone(),
                        pairing: pairing.into(),
                        data: data.as_path().into(),
                    };
                    tokio::select! {
                        () = accept(listener, &server, (wanted.clone(), port)) => {}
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

/// A listener on every address of this computer at `port`, and the
/// pairing kept in `data`.
async fn listen(port: u16, data: &std::path::Path) -> Result<(TcpListener, String), String> {
    let pairing = pairing::pairing(data)?;
    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port))
        .await
        .map_err(|why| format!("The web page cannot be served on port {port}: {why}"))?;
    Ok((listener, pairing))
}

/// Answer each connection to `listener`, until it fails.
pub async fn accept(
    listener: TcpListener,
    server: &Server,
    wanted: (watch::Receiver<Option<u16>>, u16),
) {
    while let Ok((stream, _)) = listener.accept().await {
        let _ = stream.set_nodelay(true);
        tokio::spawn(hydra_mem::task(
            hydra_mem::Part::WebPage,
            http::answer(stream, server.clone(), (wanted.0.clone(), wanted.1)),
        ));
    }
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
