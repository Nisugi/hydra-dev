//! **The ready signals wait for the game to be ready.**
//!
//! The game takes two `<c>` signals after the client's banner, and stops at
//! `<settingsInfo>` without them. Sent on a timer, they can arrive while the
//! game is still validating the login, and are lost: a team of four logging
//! in within one second left three stopped there, waiting for the player's
//! first command. The handshake now sends them once `<settingsInfo>` says
//! the game is ready, and the session still reads what came before it.
//!
//! The stand-in game here drops any signal sent while it validates, as the
//! game did, and goes on only for signals sent after its `<settingsInfo>`.

use std::time::Duration;

use hydra_net::{ByteSource, LaunchPayload, connect_game};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

/// How long the stand-in game takes to validate the login.
const VALIDATING: Duration = Duration::from_millis(700);

#[tokio::test]
async fn the_ready_signals_wait_for_the_games_settings() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let port = listener.local_addr().expect("its address").port();
    let game = tokio::spawn(async move {
        let (socket, _) = listener.accept().await.expect("the client");
        let (read, mut write) = socket.into_split();
        let mut lines = BufReader::new(read).lines();
        let key = lines.next_line().await.expect("read").expect("the key");
        let _banner = lines.next_line().await.expect("read").expect("the banner");
        write
            .write_all(b"<mode id=\"GAME\"/>\nPlease wait for validation.\n")
            .await
            .expect("written");
        // Validating: a signal sent now is lost.
        let too_soon = tokio::time::timeout(VALIDATING, lines.next_line())
            .await
            .is_ok();
        write
            .write_all(b"<settingsInfo  client='1.0.1.28' instance='GS4'/>\n")
            .await
            .expect("written");
        let signals = [
            lines.next_line().await.expect("read"),
            lines.next_line().await.expect("read"),
        ];
        write
            .write_all(b"<mode id=\"GAME\"/>\nWelcome to GemStone IV\n")
            .await
            .expect("written");
        (key, too_soon, signals)
    });

    let payload = LaunchPayload {
        gamehost: "127.0.0.1".to_owned(),
        gameport: port,
        key: "one-shot".to_owned(),
    };
    let mut source = connect_game(&payload).await.expect("connected");
    let mut heard = Vec::new();
    let mut buf = [0u8; 256];
    while !String::from_utf8_lossy(&heard).contains("Welcome") {
        let read = tokio::time::timeout(Duration::from_secs(5), source.read(&mut buf))
            .await
            .expect("the game went on")
            .expect("read");
        assert!(
            read > 0,
            "the game closed: {}",
            String::from_utf8_lossy(&heard)
        );
        heard.extend_from_slice(&buf[..read]);
    }
    let (key, too_soon, signals) = game.await.expect("the stand-in game");
    assert_eq!(key, "one-shot");
    assert!(!too_soon, "no signal while the game validated");
    assert_eq!(signals, [Some("<c>".to_owned()), Some("<c>".to_owned())]);
    let heard = String::from_utf8_lossy(&heard);
    assert!(
        heard.starts_with("<mode id=\"GAME\"/>\nPlease wait for validation.\n<settingsInfo"),
        "what came before the game was ready is read first, whole: {heard}"
    );
}
