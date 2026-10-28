//! A terminal attached over a real loopback connection: it says hello, is
//! drawn a screen opened on the character it named, and what it types is
//! sent on that character.
#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "the helpers fail the test on what it did not expect, as a test does"
)]

use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

use hydra_board::{Seat, Sessions};
use hydra_tui::wire::{self, Down, Key, Up};

/// A screen attached over loopback to `sessions`, opened on `seat`: the
/// terminal's end of the connection.
fn attach(sessions: &Sessions, runtime: &tokio::runtime::Runtime, seat: &str) -> TcpStream {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let port = listener.local_addr().expect("its address").port();
    let terminal = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("connected");
    let (hydra, _) = listener.accept().expect("accepted");
    let context = hydra_tui::Context {
        sessions: sessions.clone(),
        runtime: runtime.handle().clone(),
        data: std::env::temp_dir().join("hydra-tui-relay-test"),
    };
    hydra_tui::relay::serve(hydra, Some(seat.to_owned()), context);
    terminal
}

/// What is drawn until it says `wanted`, within a few seconds.
fn drawn_until(terminal: &mut TcpStream, wanted: &str) -> String {
    terminal
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("a timeout");
    let until = Instant::now() + Duration::from_secs(5);
    let mut drawn = String::new();
    while Instant::now() < until {
        match wire::read_down(terminal) {
            Ok(Down::Draw(bytes)) => {
                drawn.push_str(&String::from_utf8_lossy(&bytes));
                if drawn.contains(wanted) {
                    return drawn;
                }
            }
            Ok(_) => {}
            Err(why) => panic!("the screen ended: {why}; drawn so far: {drawn:?}"),
        }
    }
    panic!("never drew {wanted:?}: {drawn:?}");
}

#[test]
fn a_terminal_is_drawn_its_character_and_types_on_it() {
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let sessions = Sessions::default();
    let (seat, mut typed) = Seat::idle(1, "Ashryn");
    sessions.attach(seat);
    let mut terminal = attach(&sessions, &runtime, "GS3:Ashryn");
    wire::send_up(
        &mut terminal,
        &Up::Hello {
            cols: 80,
            rows: 24,
            remote: false,
            kitty: false,
        },
    )
    .expect("hello");
    let first = drawn_until(&mut terminal, "Ashryn ›");
    assert!(first.contains("Hub"), "the bar names the hub: {first:?}");
    assert_eq!(sessions.wake().terminals(), 1, "attached");
    for c in "look".chars() {
        wire::send_up(&mut terminal, &Up::Key(Key::typing(c))).expect("typed");
    }
    wire::send_up(&mut terminal, &Up::Key(Key::named("Enter"))).expect("entered");
    let until = Instant::now() + Duration::from_secs(5);
    let line = loop {
        if let Ok(line) = typed.try_recv() {
            break line;
        }
        assert!(Instant::now() < until, "nothing was sent");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(line, "look");
    wire::send_up(&mut terminal, &Up::Bye).expect("bye");
    let until = Instant::now() + Duration::from_secs(5);
    while sessions.wake().terminals() > 0 {
        assert!(Instant::now() < until, "never let go");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn ctrl_q_leaves_and_says_so() {
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let sessions = Sessions::default();
    let (seat, _sent) = Seat::idle(2, "Nisugi");
    sessions.attach(seat);
    let mut terminal = attach(&sessions, &runtime, "Nisugi");
    wire::send_up(
        &mut terminal,
        &Up::Hello {
            cols: 60,
            rows: 20,
            remote: true,
            kitty: false,
        },
    )
    .expect("hello");
    drawn_until(&mut terminal, "Nisugi ›");
    let ctrl_q = Key {
        name: "KeyQ".to_owned(),
        text: None,
        mods: wire::Mods(wire::Mods::CTRL),
    };
    wire::send_up(&mut terminal, &Up::Key(ctrl_q)).expect("ctrl+q");
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        match wire::read_down(&mut terminal) {
            Ok(Down::Bye(why)) => {
                assert!(why.contains("play on"), "{why}");
                break;
            }
            Ok(_) => {}
            Err(why) => panic!("ended without a word: {why}"),
        }
        assert!(Instant::now() < until, "never left");
    }
}

/// A screen Hydra ends lets go of its connection whole: the terminal hears
/// it closed after the goodbye, and no thread is left reading it.
#[test]
fn a_screen_ended_closes_its_connection() {
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let sessions = Sessions::default();
    let (seat, _typed) = Seat::idle(1, "Ashryn");
    sessions.attach(seat);
    let mut terminal = attach(&sessions, &runtime, "GS3:Ashryn");
    wire::send_up(
        &mut terminal,
        &Up::Hello {
            cols: 80,
            rows: 24,
            remote: false,
            kitty: false,
        },
    )
    .expect("hello");
    drawn_until(&mut terminal, "Ashryn ›");
    sessions.close();
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        assert!(Instant::now() < until, "the connection was never closed");
        match wire::read_down(&mut terminal) {
            Ok(_) => {}
            Err(why) if why.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(why) if why.kind() == std::io::ErrorKind::ConnectionReset => break,
            Err(why) => panic!("not closed but {why}"),
        }
    }
}
