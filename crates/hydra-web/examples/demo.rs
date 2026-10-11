//! The web page over one scripted character, on this computer alone, to
//! look at a page without the game: `cargo run -p hydra-web --example demo`,
//! then open the address it prints. Stops after the seconds given, else on
//! Ctrl+C.

use std::sync::Arc;
use std::time::Duration;

use hydra_board::{Seat, Sessions, Wake};
use hydra_net::AnsweringSource;
use hydra_session::Session;
use hydra_ui::highlight::HighlightFile;
use tokio::net::TcpListener;

const PAIRING: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// What the scripted game says once logged in, after a room as the game
/// sent one: its ways out, the hands, the gauges, two conditions, thoughts,
/// and a line.
const SCENE: &[&[u8]] = &[
    b"<compass><dir value=\"n\"/><dir value=\"e\"/><dir value=\"out\"/></compass>\n",
    b"<right exist=\"40\" noun=\"broadsword\">steel broadsword</right><left>Empty</left><spell>Elemental Defense I</spell>\n",
    b"<progressBar id='health' value='87' text='health 113/130' /><progressBar id='mana' value='54' text='mana 27/50' /><progressBar id='stamina' value='100' text='stamina 60/60' /><progressBar id='spirit' value='100' text='spirit 10/10' />\n",
    b"<indicator id='IconSTANDING' visible='y'/><indicator id='IconHIDDEN' visible='y'/>\n",
    b"<pushStream id='thoughts'/>[General]-GSIV:Aster: \"Anyone near the square?\"\n<popStream/>\n",
    b"<pushStream id='thoughts'/>You hear the faint thoughts of Briar echo in your mind: \"On my way.\"\n<popStream/>\n",
    b"A kobold snarls at you!\n",
    b"<dialogData id='injuries'><image id='leftArm' name='Scar2'/><image id='leftArm' name='Injury1'/><image id='head' name='Injury2'/><image id='rightLeg' name='Scar3'/></dialogData>\n",
    b"<pushStream id='bounty'/>You have been tasked to suppress kobold activity in the Lower Trollfang near Wehnimer's Landing.  You need to kill 12 more of them to complete your task.\n<popStream/>\n",
    b"<objectives action='full-refresh'><objective id='24330' type='QUEST' state='available' name=\"Shadow's Descent\" location='The Rift' description='Something stirs below the Rift.'/></objectives>\n",
    concat!(
        r"<inventoryManager id='hy1' room='7'>",
        r#"<i id='706' loc='worn,player' name="a nacreous,plumille,cloak" weight='4' in_max='200'/>"#,
        r#"<i id='758' loc='in,706' name="a sapphire-set,platinum,crown" weight='12'/>"#,
        r#"<i id='760' loc='in,706' name="a,leather,pouch" weight='1'/>"#,
        r#"<i id='759' loc='in,760' name="a,gold,ring" weight='5'/>"#,
        r#"<i id='698' loc='worn,player' name="a scorched,glowbark long,bow" weight='3'/>"#,
        r#"<i id='800' loc='righthand,player' name="a,steel,broadsword" weight='8'/>"#,
        r#"<i id='900' loc='room' name="a,wooden,crate" weight='-1' in_max='500'/>"#,
        "</inventoryManager>\n",
    )
    .as_bytes(),
    b"<prompt time=\"1700000000\">&gt;</prompt>\n",
];

/// The demo's highlights.
const DEMO_HIGHLIGHTS: &str = r##"
[highlight.Kobold]
category = "Creatures"
text = "kobold"
color = "#e8a33c"
whole_word = true

[highlight.Briar]
category = "Friends"
text = "Briar"
color = "#8ca8ff"
alert = true

[highlight.stunned]
regex = "^You are stunned"
line = true
background = "#5a1e1e"
send = "stand"
approved = "stand"
"##;

#[tokio::main]
async fn main() {
    let seconds: Option<u64> = std::env::args().nth(1).and_then(|s| s.parse().ok());
    let (source, game) = AnsweringSource::logged_in(b"<prompt time=\"1700000001\">&gt;</prompt>\n");
    game.answer(
        "look",
        b"[Wehnimer's, Town Square Central]\nThis is the heart of the town.\n<prompt time=\"1700000002\">&gt;</prompt>\n",
    );
    let session = Session::new(source);
    let handle = session.handle();
    let sessions = Sessions::new(Wake::default());
    let seat = Seat::start(
        (4, "Tester", "GS3"),
        &handle,
        handle.subscribe(),
        &tokio::runtime::Handle::current(),
        (Wake::default(), sessions.highlights(), sessions.merged()),
    );
    sessions.attach(seat);
    tokio::spawn(session.run());
    tokio::time::sleep(Duration::from_millis(300)).await;
    game.say(include_bytes!(
        "../../hydra-protocol/tests/fixtures/room_populated.xml"
    ));
    for said in SCENE {
        game.say(said);
    }
    game.say(include_bytes!(
        "../../hydra-protocol/tests/fixtures/effect_dialogs.xml"
    ));
    // The spell list's window, declared as the game declares it: its lines
    // go nowhere while it is closed.
    game.say(b"<streamWindow id='Spells' title='Spells' ifClosed='' resident='false'/>\n");
    game.say(include_bytes!(
        "../../hydra-protocol/tests/fixtures/spells_known.xml"
    ));
    game.say(b"<prompt time=\"1700000003\">&gt;</prompt>\n");

    let bound = match TcpListener::bind("127.0.0.1:0").await {
        Ok(listener) => listener.local_addr().map(|at| (listener, at.port())),
        Err(why) => Err(why),
    };
    let (listener, port) = match bound {
        Ok(bound) => bound,
        Err(why) => {
            eprintln!("no port to serve on: {why}");
            return;
        }
    };
    sessions.want_web(Some(port));
    let data = std::env::temp_dir().join("hydra-web-demo");
    // A hotbar of three buttons.
    let _ = std::fs::create_dir_all(&data).and_then(|()| {
        std::fs::write(
            data.join("hotbars.toml"),
            "[[bars]]\nname = \"combat\"\ntitle = \"Combat\"\ncolumns = 3\n\n\
             [[bars.buttons]]\nid = \"hide\"\nlabel = \"Hide\"\ncommand = \"hide\"\n\n\
             [[bars.buttons]]\nid = \"look\"\nlabel = \"Look\"\ncommand = \"look\"\n\n\
             [[bars.buttons]]\nid = \"search\"\nlabel = \"Search\"\ncommand = \"search\"\n",
        )
    });
    // A touch wheel for the page's puck: two slices and a folder.
    let _ = std::fs::create_dir_all(&data).and_then(|()| {
        std::fs::write(
            data.join("controller.toml"),
            "[[controller_wheels.touch]]\nlabel = \"Look\"\ncommand = \"look\"\n\n\
             [[controller_wheels.touch]]\nlabel = \"Hide\"\ncommand = \"hide\"\n\n\
             [[controller_wheels.touch]]\nlabel = \"Stance\"\n\
             [[controller_wheels.touch.slices]]\nlabel = \"Offensive\"\ncommand = \"stance offensive\"\n\
             [[controller_wheels.touch.slices]]\nlabel = \"Defensive\"\ncommand = \"stance defensive\"\n",
        )
    });
    // Three highlights: one with a send, which the page leaves as it is.
    let _ = sessions.highlights().change(&data, |file| {
        *file = HighlightFile::parse(DEMO_HIGHLIGHTS)?;
        Ok(String::new())
    });
    let server = hydra_web::Server {
        sessions: sessions.clone(),
        pairing: PAIRING.into(),
        data: Arc::from(data.as_path()),
    };
    println!("http://127.0.0.1:{port}/#pairing={PAIRING}&show=4");
    let wanted = sessions.web_wanted();
    let serving = hydra_web::accept(listener, &server, (wanted, port));
    match seconds {
        Some(seconds) => {
            let _ = tokio::time::timeout(Duration::from_secs(seconds), serving).await;
        }
        None => serving.await,
    }
}
