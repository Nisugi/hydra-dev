//! The page's server end to end, on this computer alone: a character over a
//! scripted game, seated on a board, and a page on the socket.
#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "the helpers fail the test on what it did not expect, as a test does"
)]

use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use hydra_board::{Highlights, Seat, Sessions, Wake};
use hydra_net::AnsweringSource;
use hydra_session::Session;
use hydra_ui::HubControl;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;

const PAIRING: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const PROMPT: &[u8] = b"<prompt time=\"100\">&gt;</prompt>\n";

type Socket = tokio_tungstenite::WebSocketStream<TcpStream>;

/// A board with one character seated over a scripted game, and the page's
/// server on it: the board, the game, and the server's port.
async fn served() -> (Sessions, hydra_net::TranscriptHandle, u16) {
    let (source, game) = AnsweringSource::logged_in(PROMPT);
    game.answer(
        "look",
        b"<nav rm='7'/><streamWindow id='room' title='Room' subtitle=\" - [Town Square]\"/>[Town Square]\n<prompt time=\"101\">&gt;</prompt>\n",
    );
    let session = Session::new(source);
    let handle = session.handle();
    let sessions = Sessions::new(Wake::default());
    let seat = Seat::start(
        (4, "Tester", "GS3"),
        &handle,
        handle.subscribe(),
        &tokio::runtime::Handle::current(),
        (
            Wake::default(),
            Highlights::default(),
            std::sync::Arc::default(),
        ),
    );
    sessions.attach(seat);
    sessions.offer(vec!["Other".to_owned()]);
    let control: HubControl =
        Arc::new(|request| Box::pin(async move { format!("Asked: {request:?}") }));
    sessions.control(control);
    tokio::spawn(session.run());
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let port = listener.local_addr().expect("bound").port();
    sessions.want_web(Some(port));
    // The character's touch wheel: one slice.
    let data = std::env::temp_dir().join(format!("hydra-web-socket-{port}"));
    std::fs::create_dir_all(&data).expect("a data folder");
    std::fs::write(
        data.join("controller.toml"),
        "[[controller_wheels.touch]]\nlabel = \"Look\"\ncommand = \"look\"\n",
    )
    .expect("a controller file");
    std::fs::write(
        data.join("hotbars.toml"),
        "[[bars]]\nname = \"combat\"\n\n[[bars.buttons]]\nid = \"hide\"\nlabel = \"Hide\"\ncommand = \"hide\"\n",
    )
    .expect("a hotbars file");
    let server = hydra_web::Server {
        sessions: sessions.clone(),
        pairing: PAIRING.into(),
        data: data.as_path().into(),
    };
    let wanted = sessions.web_wanted();
    tokio::spawn(async move {
        hydra_web::accept(listener, &server, (wanted, port)).await;
    });
    (sessions, game, port)
}

async fn open(port: u16) -> Socket {
    let stream = TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("connects");
    let (socket, _) = tokio_tungstenite::client_async(format!("ws://127.0.0.1:{port}/ws"), stream)
        .await
        .expect("a socket");
    socket
}

async fn say(socket: &mut Socket, said: Value) {
    socket
        .send(Message::text(said.to_string()))
        .await
        .expect("sent");
}

/// The next message whose `t` is `kind`, the others passed over.
async fn next(socket: &mut Socket, kind: &str) -> Value {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            match socket.next().await {
                Some(Ok(Message::Text(text))) => {
                    let told: Value = serde_json::from_str(&text).expect("JSON");
                    if told["t"] == kind {
                        return told;
                    }
                }
                Some(Ok(_)) => {}
                other => panic!("the socket ended waiting for {kind}: {other:?}"),
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("no {kind} came"))
}

fn texts(lines: &Value) -> Vec<String> {
    lines
        .as_array()
        .expect("lines")
        .iter()
        .map(|line| {
            line["runs"]
                .as_array()
                .expect("runs")
                .iter()
                .map(|run| run["text"].as_str().unwrap_or_default())
                .collect()
        })
        .collect()
}

/// A page that does not say the pairing is refused, and told nothing more.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_without_the_pairing_is_refused() {
    let (_sessions, _game, port) = served().await;
    let mut socket = open(port).await;
    say(&mut socket, json!({"t": "hello", "pairing": "nope"})).await;
    let refused = next(&mut socket, "refused").await;
    assert!(
        refused["why"]
            .as_str()
            .is_some_and(|why| why.contains("not paired"))
    );
    assert!(
        !matches!(socket.next().await, Some(Ok(Message::Text(_)))),
        "nothing after"
    );
}

/// Paired, the page sees the hub; shown the character, it is given the
/// story, and what it types reaches the game and comes back in the story.
#[tokio::test(flavor = "multi_thread")]
async fn a_paired_page_plays_the_character_from_the_hub() {
    let (_sessions, game, port) = served().await;
    let mut socket = open(port).await;
    say(&mut socket, json!({"t": "hello", "pairing": PAIRING})).await;
    next(&mut socket, "welcome").await;
    let hub = next(&mut socket, "hub").await;
    assert_eq!(hub["cards"][0]["name"], "Tester");
    assert_eq!(hub["offered"], json!(["Other"]));

    say(&mut socket, json!({"t": "attach", "id": 4})).await;
    let attached = next(&mut socket, "attached").await;
    assert_eq!(attached["name"], "Tester");
    assert_eq!(
        (&attached["story_lines"], &attached["stream_lines"]),
        (&json!(1000), &json!(500)),
        "the scrollback unless the General page says"
    );
    assert_eq!(attached["streams"][1]["id"], "thoughts");
    assert_eq!(attached["streams"][1]["name"], "Thoughts");
    say(&mut socket, json!({"t": "send", "line": "look"})).await;
    let mut story = Vec::new();
    while !story.iter().any(|line: &String| line == "[Town Square]") {
        let lines = next(&mut socket, "lines").await;
        let from = usize::try_from(lines["from"].as_u64().expect("from")).expect("small");
        story.truncate(from);
        story.extend(texts(&lines["lines"]));
    }
    assert_eq!(game.lines(), ["look"]);
    assert!(story.contains(&">look".to_owned()), "{story:?}");
    let view = next(&mut socket, "view").await;
    assert_eq!(view["vitals"][0]["label"], "Health");
}

/// A layout request is kept for the character it names, whoever the page
/// shows by then -- here none, from the hub -- in the layout every character
/// shares while it has none of its own; and refused for one not on the
/// table.
#[tokio::test(flavor = "multi_thread")]
async fn a_layout_save_is_kept_for_the_character_it_names() {
    let (_sessions, _game, port) = served().await;
    let mut socket = open(port).await;
    say(&mut socket, json!({"t": "hello", "pairing": PAIRING})).await;
    next(&mut socket, "welcome").await;
    let envelope = r#"{"storage_version":1,"revision":5,"layout":{"version":1}}"#;
    let save = |ask: u32, character: &str| json!({"t": "layout", "ask": ask, "method": "PUT", "body": envelope, "character": character});
    say(&mut socket, save(1, "GS3:Tester")).await;
    let kept = next(&mut socket, "layout").await;
    assert_eq!(
        (&kept["ask"], &kept["status"], &kept["shared"]),
        (&json!(1), &json!(200), &json!(true))
    );
    let file = std::env::temp_dir()
        .join(format!("hydra-web-socket-{port}"))
        .join("layouts")
        .join("web.json");
    assert_eq!(
        std::fs::read_to_string(&file).expect("kept"),
        envelope,
        "the shared one, though the page shows nobody"
    );
    say(&mut socket, save(2, "GS3:Nobody")).await;
    let refused = next(&mut socket, "layout").await;
    assert_eq!(
        (&refused["ask"], &refused["status"]),
        (&json!(2), &json!(409))
    );
}

/// The hub's requests go to what answers the window's, and its answer is
/// said to the page.
#[tokio::test(flavor = "multi_thread")]
async fn a_launch_is_asked_as_the_hub_asks_it() {
    let (_sessions, _game, port) = served().await;
    let mut socket = open(port).await;
    say(&mut socket, json!({"t": "hello", "pairing": PAIRING})).await;
    next(&mut socket, "welcome").await;
    say(&mut socket, json!({"t": "launch", "name": "Other"})).await;
    let said = next(&mut socket, "said").await;
    assert_eq!(said["text"], "Asked: AddHeadless(\"Other\")");
    say(&mut socket, json!({"t": "launch_team", "name": "Hunt"})).await;
    let said = next(&mut socket, "said").await;
    assert_eq!(said["text"], "Asked: LaunchTeam(\"Hunt\")");
}

/// A page on the device Hydra runs on may log a character in: told so as
/// it is welcomed, its account's characters listed and one logged in as
/// the window's hub asks, the password never printed.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_here_logs_a_character_in() {
    let (_sessions, _game, port) = served().await;
    let mut socket = open(port).await;
    say(&mut socket, json!({"t": "hello", "pairing": PAIRING})).await;
    let welcome = next(&mut socket, "welcome").await;
    assert_eq!(welcome["login"], true, "on this device");
    let typed = json!({"account": "acct", "password": "hunter2", "game": "GS3", "remember": true});
    let mut asked = typed.clone();
    asked["t"] = json!("characters");
    say(&mut socket, asked).await;
    let said = next(&mut socket, "said").await;
    let text = said["text"].as_str().unwrap_or_default();
    assert!(
        text.starts_with("Asked: Characters(Account { account: \"acct\""),
        "{text}"
    );
    let mut login = typed;
    login["t"] = json!("login");
    login["character"] = json!("Tester");
    say(&mut socket, login).await;
    let said = next(&mut socket, "said").await;
    let text = said["text"].as_str().unwrap_or_default();
    assert!(
        text.starts_with("Asked: Login(Login { account: \"acct\""),
        "{text}"
    );
    assert!(text.contains("character: \"Tester\""), "{text}");
    assert!(
        !text.contains("hunter2"),
        "the password is never printed: {text}"
    );
}

/// The teams kept are on the page's hub, each character by its name.
#[tokio::test(flavor = "multi_thread")]
async fn the_teams_are_on_the_hub() {
    let (sessions, _game, port) = served().await;
    sessions.teams(vec![hydra_ui::TeamCard {
        name: "Hunt".to_owned(),
        members: vec!["GS3:Tester".to_owned(), "GS3:Other".to_owned()],
        mode: hydra_ui::TeamMode::Gui,
    }]);
    let mut socket = open(port).await;
    say(&mut socket, json!({"t": "hello", "pairing": PAIRING})).await;
    next(&mut socket, "welcome").await;
    let hub = next(&mut socket, "hub").await;
    assert_eq!(
        hub["teams"],
        json!([{"name": "Hunt", "members": ["Tester", "Other"]}])
    );
}

/// The page's own files are served, and nothing else.
#[tokio::test(flavor = "multi_thread")]
async fn the_page_is_served() {
    let (_sessions, _game, port) = served().await;
    let get = |path: &'static str| async move {
        let mut stream = TcpStream::connect(("127.0.0.1", port))
            .await
            .expect("connects");
        stream
            .write_all(format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes())
            .await
            .expect("asked");
        let mut answer = String::new();
        stream.read_to_string(&mut answer).await.expect("answered");
        answer
    };
    let page = get("/").await;
    assert!(page.starts_with("HTTP/1.1 200 OK"), "{page}");
    assert!(page.contains("<script type=\"module\" src=\"/app.js\">"));
    assert!(get("/app.js").await.starts_with("HTTP/1.1 200 OK"));
    assert!(get("/../Cargo.toml").await.starts_with("HTTP/1.1 404"));
}

/// Shown a character, the page is given its touch wheel without its
/// commands; a slice fired by its place sends the command the file holds.
#[tokio::test(flavor = "multi_thread")]
async fn a_touch_wheel_slice_sends_what_the_file_says() {
    let (_sessions, game, port) = served().await;
    let mut socket = open(port).await;
    say(&mut socket, json!({"t": "hello", "pairing": PAIRING})).await;
    next(&mut socket, "welcome").await;
    say(&mut socket, json!({"t": "attach", "id": 4})).await;
    let wheel = next(&mut socket, "wheel").await;
    assert_eq!(wheel["wheel"]["name"], "touch");
    assert_eq!(wheel["wheel"]["slices"][0]["label"], "Look");
    assert!(
        wheel["wheel"]["slices"][0].get("command").is_none(),
        "no commands"
    );
    say(
        &mut socket,
        json!({"t": "wheel", "wheel": "touch", "path": [0]}),
    )
    .await;
    tokio::time::timeout(Duration::from_secs(10), async {
        while game.lines().is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the command sent");
    assert_eq!(game.lines(), ["look"]);
}

/// Shown a character, the page is given its hotbars as they look; a button
/// pressed sends what it sends now.
#[tokio::test(flavor = "multi_thread")]
async fn a_hotbar_button_pressed_sends_its_command() {
    let (_sessions, game, port) = served().await;
    let mut socket = open(port).await;
    say(&mut socket, json!({"t": "hello", "pairing": PAIRING})).await;
    next(&mut socket, "welcome").await;
    say(&mut socket, json!({"t": "attach", "id": 4})).await;
    let hotbars = next(&mut socket, "hotbars").await;
    assert_eq!(hotbars["bars"][0]["name"], "combat");
    assert_eq!(hotbars["bars"][0]["slots"][0]["label"], "Hide");
    say(
        &mut socket,
        json!({"t": "hotbar", "bar": "combat", "button": "hide"}),
    )
    .await;
    tokio::time::timeout(Duration::from_secs(10), async {
        while game.lines().is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the command sent");
    assert_eq!(game.lines(), ["hide"]);
}

/// A button of the page's own sends the lines the page keeps for it; one
/// that would press a hotbar is refused and said.
#[tokio::test]
async fn a_pages_button_sends_what_the_page_says() {
    let (_sessions, game, port) = served().await;
    let mut socket = open(port).await;
    say(&mut socket, json!({"t": "hello", "pairing": PAIRING})).await;
    next(&mut socket, "welcome").await;
    say(&mut socket, json!({"t": "attach", "id": 4})).await;
    next(&mut socket, "attached").await;
    say(
        &mut socket,
        json!({"t": "button", "command": ".hotbar combat hide"}),
    )
    .await;
    let said = next(&mut socket, "said").await;
    assert_eq!(said["text"], "Not sent: a button never presses a hotbar.");
    assert!(game.lines().is_empty(), "nothing sent for a refused button");
    say(
        &mut socket,
        json!({"t": "button", "command": "prep 1101\r\ncast"}),
    )
    .await;
    tokio::time::timeout(Duration::from_secs(10), async {
        while game.lines().len() < 2 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the lines sent");
    assert_eq!(game.lines(), ["prep 1101", "cast"]);
}

/// The phone's buttons copied to the computer are read back with when
/// they changed; what is not JSON is refused and said.
#[tokio::test]
async fn the_phones_own_are_kept_on_the_computer_and_read_back() {
    let (_sessions, _game, port) = served().await;
    let mut socket = open(port).await;
    say(&mut socket, json!({"t": "hello", "pairing": PAIRING})).await;
    next(&mut socket, "welcome").await;
    say(&mut socket, json!({"t": "phone_get", "kind": "buttons"})).await;
    let none = next(&mut socket, "phone").await;
    assert_eq!(none["text"], serde_json::Value::Null);
    say(
        &mut socket,
        json!({"t": "phone_put", "kind": "buttons", "text": "{\"version\":1,\"groups\":[]}"}),
    )
    .await;
    let said = next(&mut socket, "said").await;
    assert_eq!(said["text"], "The buttons are kept on this computer.");
    let kept = next(&mut socket, "phone").await;
    assert_eq!(kept["kind"], "buttons");
    assert_eq!(kept["text"], "{\"version\":1,\"groups\":[]}");
    assert!(kept["changed"].as_u64().unwrap_or(0) > 0);
    say(
        &mut socket,
        json!({"t": "phone_put", "kind": "wheel", "text": "{nope"}),
    )
    .await;
    let said = next(&mut socket, "said").await;
    assert!(
        said["text"]
            .as_str()
            .unwrap_or("")
            .starts_with("The wheel do not read")
    );
}

/// A phone's highlights merged into the computer's are kept by name and
/// read back as the file; the merge is said as done.
#[tokio::test]
async fn a_phones_highlights_merge_into_the_computers() {
    let (sessions, _game, port) = served().await;
    let mut socket = open(port).await;
    say(&mut socket, json!({"t": "hello", "pairing": PAIRING})).await;
    next(&mut socket, "welcome").await;
    say(
        &mut socket,
        json!({"t": "highlights_merge", "text": "[highlight.Rat]\ntext = 'rat'\ncolor = '#ff0000'\n"}),
    )
    .await;
    let done = next(&mut socket, "highlighted").await;
    assert_eq!(done["done"], true, "{done}");
    assert_eq!(
        done["text"],
        "1 trigger added, 0 replaced; none taken away."
    );
    let text = next(&mut socket, "highlights_text").await;
    assert!(
        text["text"]
            .as_str()
            .unwrap_or("")
            .contains("[highlight.Rat]")
    );
    assert!(sessions.highlights().file().rules.contains_key("Rat"));
}

/// The page's highlights editor is given the highlights; one it saves is
/// made at once to the highlights every story looks through, and the
/// editor is given them again.
#[tokio::test(flavor = "multi_thread")]
async fn a_highlight_saved_from_the_page_is_made_at_once() {
    let (sessions, _game, port) = served().await;
    let mut socket = open(port).await;
    say(&mut socket, json!({"t": "hello", "pairing": PAIRING})).await;
    next(&mut socket, "welcome").await;
    say(&mut socket, json!({"t": "highlights", "open": true})).await;
    let listed = next(&mut socket, "highlights").await;
    assert_eq!(listed["rules"], json!([]));
    let form = json!({"find": "kobold", "color": "#ff0000"});
    say(
        &mut socket,
        json!({"t": "highlight_save", "name": "Kobold", "form": form}),
    )
    .await;
    let done = next(&mut socket, "highlighted").await;
    assert_eq!(done["done"], true, "{done}");
    assert_eq!(done["kept"], "Kobold");
    let listed = next(&mut socket, "highlights").await;
    assert_eq!(listed["rules"][0]["name"], "Kobold");
    assert_eq!(listed["rules"][0]["form"]["color"], "#ff0000");
    let file = sessions.highlights().file();
    assert_eq!(file.rules["Kobold"].text.as_deref(), Some("kobold"));
    say(
        &mut socket,
        json!({"t": "highlight_save", "name": "Bad", "form": {"find": "(", "pattern": true}}),
    )
    .await;
    let refused = next(&mut socket, "highlighted").await;
    assert_eq!(refused["done"], false);
}

/// The page's inventory is given the tree; an act from an item's menu
/// sends what the window's panel sends, and one the menu does not offer
/// is refused.
#[tokio::test(flavor = "multi_thread")]
async fn an_inventory_act_sends_what_the_panel_sends() {
    let (_sessions, game, port) = served().await;
    game.say(
        concat!(
            r"<inventoryManager id='hy1' room='7'>",
            r#"<i id='800' loc='righthand,player' name="a,steel,broadsword" weight='8'/>"#,
            "</inventoryManager>\n",
        )
        .as_bytes(),
    );
    let mut socket = open(port).await;
    say(&mut socket, json!({"t": "hello", "pairing": PAIRING})).await;
    next(&mut socket, "welcome").await;
    say(&mut socket, json!({"t": "attach", "id": 4})).await;
    next(&mut socket, "attached").await;
    say(&mut socket, json!({"t": "inventory", "open": true})).await;
    // The page may ask before the tree is read: it is sent again once it is.
    let mut tree = next(&mut socket, "inventory").await;
    while tree["items"].as_array().is_none_or(Vec::is_empty) {
        tree = next(&mut socket, "inventory").await;
    }
    assert_eq!(tree["items"][0]["id"], "800", "{tree}");
    say(
        &mut socket,
        json!({"t": "inventory_act", "id": "800", "act": "open"}),
    )
    .await;
    let refused = next(&mut socket, "said").await;
    assert!(
        refused["text"]
            .as_str()
            .is_some_and(|text| text.starts_with("Not sent"))
    );
    say(
        &mut socket,
        json!({"t": "inventory_act", "id": "800", "act": "right"}),
    )
    .await;
    tokio::time::timeout(Duration::from_secs(10), async {
        while game.lines().is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the act sent");
    assert_eq!(game.lines(), ["_drag #800 RIGHT"]);
}

/// A page that stops reading cannot hold its connection: a write it does
/// not take ends the connection in time, so the server never waits on it
/// for ever, its silence and the web page's switch unheard.
#[tokio::test(start_paused = true)]
async fn a_page_that_stops_reading_is_let_go() {
    use tokio_tungstenite::WebSocketStream;
    use tokio_tungstenite::tungstenite::protocol::Role;
    let (near, far) = tokio::io::duplex(64);
    let data = std::env::temp_dir().join(format!("hydra-web-stalled-{}", std::process::id()));
    let server = hydra_web::Server {
        sessions: Sessions::new(Wake::default()),
        pairing: PAIRING.into(),
        data: data.as_path().into(),
    };
    let (_wanted, watched) = tokio::sync::watch::channel(Some(1));
    let answering = tokio::spawn(async move {
        let socket = WebSocketStream::from_raw_socket(far, Role::Server, None).await;
        hydra_web::client::run(socket, server, (watched, 1), false).await;
    });
    let mut page = WebSocketStream::from_raw_socket(near, Role::Client, None).await;
    page.send(Message::text(
        json!({"t": "hello", "pairing": PAIRING}).to_string(),
    ))
    .await
    .expect("said");
    // From here the page reads nothing: Hydra's answers fill the pipe.
    tokio::time::timeout(Duration::from_mins(1), answering)
        .await
        .expect("let go in time")
        .expect("ran");
    drop(page);
}

/// The page's trainer lists the goal profiles kept beside the character's
/// layout, and a profile deleted from it is gone from the file and the
/// list, the others kept.
#[tokio::test(flavor = "multi_thread")]
async fn a_profile_deleted_on_the_page_is_gone_from_the_file() {
    use hydra_board::trainer::GoalProfiles;
    let (sessions, _game, port) = served().await;
    let layouts = std::env::temp_dir()
        .join(format!("hydra-web-socket-{port}"))
        .join("layouts");
    let instance = sessions.glance(std::time::Instant::now()).seats[0]
        .instance
        .clone();
    let goals = std::collections::BTreeMap::from([(0, 3)]);
    for name in ["normal", "spare"] {
        GoalProfiles::change(
            &layouts,
            instance.as_deref(),
            "Tester",
            (name, Some(goals.clone())),
        );
    }
    hydra_board::store::flush();
    let mut socket = open(port).await;
    say(&mut socket, json!({"t": "hello", "pairing": PAIRING})).await;
    next(&mut socket, "welcome").await;
    say(&mut socket, json!({"t": "attach", "id": 4})).await;
    next(&mut socket, "attached").await;
    say(&mut socket, json!({"t": "trainer", "open": true})).await;
    let shown = next(&mut socket, "trainer").await;
    assert_eq!(shown["profiles"], json!(["normal", "spare"]));
    say(
        &mut socket,
        json!({"t": "trainer_profile", "act": "delete", "name": "spare"}),
    )
    .await;
    let shown = next(&mut socket, "trainer").await;
    assert_eq!(shown["profiles"], json!(["normal"]));
    hydra_board::store::flush();
    let kept = GoalProfiles::load(&layouts, instance.as_deref(), "Tester");
    assert_eq!(kept.names(), ["normal"]);
}
