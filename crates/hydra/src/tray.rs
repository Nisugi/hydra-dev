//! Hydra's icon in the Windows tray, for as long as it runs, its windows
//! open or not.
//!
//! A click on it opens the hub. Its menu opens the hub, fetches a newer
//! release when one is out, starts a roster character or a team, keeps
//! Hydra starting at sign-in, and shuts Hydra down. A character or team started here has its play windows opened,
//! the hub left as it is; one already playing is listed with a `*`, and
//! chosen, has its window shown. Its tooltip says how many characters
//! play.
//!
//! The icon runs on a thread of its own, on an event loop of its own (tao):
//! eframe's runs only while the windows are open, and an icon whose loop is
//! not running answers nothing. That loop looks at the board every two
//! seconds and builds the menu again when what it offers has changed. It
//! leaves the process's DPI awareness to eframe.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use hydra_board::{Fetch, Sessions};
use hydra_session::State;
use hydra_ui::HubRequest;
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoop, EventLoopBuilder, EventLoopProxy};
use tao::platform::run_return::EventLoopExtRunReturn as _;
use tao::platform::windows::EventLoopBuilderExtWindows as _;
use tray_icon::menu::{
    CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu,
};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// How often the loop looks at the board.
const LOOK_EVERY: Duration = Duration::from_secs(2);

/// What wakes the tray's loop, besides its clock.
enum Woken {
    /// The icon was clicked.
    Clicked(TrayIconEvent),
    /// An entry of its menu was chosen.
    Chose(MenuEvent),
    /// Hydra is leaving: the icon goes.
    Close,
}

/// What an entry of the menu does.
#[derive(Clone, Debug)]
enum Does {
    Open,
    Update,
    Start(String),
    Team(String),
    SignIn,
    ShutDown,
}

/// How far a newer release has come, as the menu says it: without the
/// bytes fetched, so a fetch does not build the menu again at each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Updating {
    /// Out, or its fetch failed: it may be asked for.
    Out,
    Fetching,
    Ready,
}

/// What the menu offers, as last built: built again when this changes.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Offer {
    /// A newer release, by its version, and how far it has come.
    update: Option<(String, Updating)>,
    /// Roster characters that can be started, by the names they start by.
    characters: Vec<String>,
    /// Characters playing, each by its name and the name it is found by:
    /// chosen, its play window is shown.
    shown: Vec<(String, String)>,
    /// The teams, by name.
    teams: Vec<String>,
    /// Characters not yet closed: connecting, playing or reconnecting.
    playing: usize,
    /// Hydra starts at sign-in.
    sign_in: bool,
}

impl Offer {
    fn of(sessions: &Sessions) -> Self {
        let glance = sessions.glance(Instant::now());
        let live: Vec<_> = glance
            .seats
            .iter()
            .filter(|seat| seat.lifecycle() != State::Closed)
            .collect();
        Self {
            update: glance.update.map(|update| {
                let updating = match update.fetch {
                    Fetch::Out | Fetch::Failed(_) => Updating::Out,
                    Fetch::Fetching(..) => Updating::Fetching,
                    Fetch::Ready => Updating::Ready,
                };
                (update.version, updating)
            }),
            characters: glance.offered,
            shown: live
                .iter()
                .map(|seat| (seat.name.clone(), format!("{}:{}", seat.game, seat.name)))
                .collect(),
            teams: glance.teams.into_iter().map(|team| team.name).collect(),
            playing: live.len(),
            sign_in: crate::startup::starts_at_sign_in(),
        }
    }

    /// The tooltip.
    fn says(&self) -> String {
        match self.playing {
            0 => "Hydra: resting".to_owned(),
            1 => "Hydra: 1 character playing".to_owned(),
            n => format!("Hydra: {n} characters playing"),
        }
    }
}

/// The tray icon, running.
pub(crate) struct Tray {
    proxy: EventLoopProxy<Woken>,
    thread: std::thread::JoinHandle<()>,
}

impl Tray {
    /// Put Hydra's icon in the tray, over `sessions`: what it asks is asked
    /// on `runtime`, and `open` brings the windows up. `None`, said, when
    /// there is none.
    pub(crate) fn start(
        sessions: Sessions,
        runtime: tokio::runtime::Handle,
        open: impl Fn() + Send + 'static,
    ) -> Option<Self> {
        let (told, heard) = std::sync::mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("tray".to_owned())
            .spawn(move || {
                let mut built = EventLoopBuilder::<Woken>::with_user_event();
                built.with_any_thread(true).with_dpi_aware(false);
                let mut event_loop = built.build();
                let _ = told.send(event_loop.create_proxy());
                run(&mut event_loop, &sessions, &runtime, &open);
            });
        let thread = match thread {
            Ok(thread) => thread,
            Err(why) => {
                eprintln!("[hydra] no tray icon: {why}");
                return None;
            }
        };
        let proxy = heard.recv().ok()?;
        Some(Self { proxy, thread })
    }

    /// Take the icon away before Hydra leaves: one left behind stays in the
    /// tray until the pointer passes over it.
    pub(crate) fn close(self) {
        let _ = self.proxy.send_event(Woken::Close);
        let _ = self.thread.join();
    }
}

/// The tray's loop, until it is told to close.
fn run(
    event_loop: &mut EventLoop<Woken>,
    sessions: &Sessions,
    runtime: &tokio::runtime::Handle,
    open: &impl Fn(),
) {
    // Clicks and choices wake the loop as they come.
    let clicks = event_loop.create_proxy();
    TrayIconEvent::set_event_handler(Some(move |event| {
        let _ = clicks.send_event(Woken::Clicked(event));
    }));
    let choices = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(move |event| {
        let _ = choices.send_event(Woken::Chose(event));
    }));
    let mut icon: Option<TrayIcon> = None;
    let mut offered: Option<Offer> = None;
    let mut entries: HashMap<MenuId, Does> = HashMap::new();
    event_loop.run_return(|event, _, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + LOOK_EVERY);
        match event {
            // Made once the loop runs, on its thread, as Windows wants.
            Event::NewEvents(StartCause::Init) => {
                let mut built = TrayIconBuilder::new()
                    .with_tooltip("Hydra")
                    .with_menu_on_left_click(false);
                match picture() {
                    Ok(picture) => built = built.with_icon(picture),
                    Err(why) => eprintln!("[hydra] the tray icon has no picture: {why}"),
                }
                icon = built
                    .build()
                    .inspect_err(|why| eprintln!("[hydra] no tray icon: {why}"))
                    .ok();
            }
            Event::UserEvent(Woken::Close) => {
                // Dropped, it leaves the tray.
                icon = None;
                *flow = ControlFlow::Exit;
                return;
            }
            Event::UserEvent(Woken::Clicked(TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            })) => open(),
            Event::UserEvent(Woken::Chose(chose)) => {
                if let Some(does) = entries.get(&chose.id).cloned() {
                    act(&does, sessions, runtime, open);
                    // A change of the sign-in entry shows at once.
                    offered = None;
                }
            }
            _ => {}
        }
        let Some(icon) = &icon else { return };
        let now = Offer::of(sessions);
        if offered.as_ref() != Some(&now) {
            let (menu, built) = menu(&now);
            icon.set_menu(Some(Box::new(menu)));
            let _ = icon.set_tooltip(Some(now.says()));
            entries = built;
            offered = Some(now);
        }
    });
}

/// Do what `does` says.
fn act(does: &Does, sessions: &Sessions, runtime: &tokio::runtime::Handle, open: &impl Fn()) {
    match does {
        Does::Open => open(),
        Does::Update => sessions.fetch_update(),
        Does::Start(name) => sessions.ask(HubRequest::Add(name.clone()), runtime),
        Does::Team(name) => sessions.ask(HubRequest::LaunchTeam(name.clone()), runtime),
        Does::SignIn => {
            let on = !crate::startup::starts_at_sign_in();
            match crate::startup::start_at_sign_in(on) {
                Ok(said) | Err(said) => eprintln!("[hydra] {said}"),
            }
        }
        Does::ShutDown => sessions.ask(HubRequest::Shutdown, runtime),
    }
}

/// `text` as a menu shows it: a lone `&` would mark a shortcut key.
fn shown(text: &str) -> String {
    text.replace('&', "&&")
}

/// An entry saying `text`, which does `does`.
fn entry(entries: &mut HashMap<MenuId, Does>, text: &str, does: Does) -> MenuItem {
    let item = MenuItem::new(shown(text), true, None);
    entries.insert(item.id().clone(), does);
    item
}

/// The menu for `offer`, and what each of its entries does.
fn menu(offer: &Offer) -> (Menu, HashMap<MenuId, Does>) {
    let menu = Menu::new();
    let mut entries = HashMap::new();
    let put = |item: &dyn IsMenuItem| {
        let _ = menu.append(item);
    };
    put(&entry(&mut entries, "Open hub", Does::Open));
    if let Some((version, updating)) = &offer.update {
        let said = |text: String| MenuItem::new(shown(&text), false, None);
        match updating {
            Updating::Out => put(&entry(
                &mut entries,
                &format!("Update to Hydra {version}"),
                Does::Update,
            )),
            Updating::Fetching => put(&said(format!("Fetching Hydra {version}..."))),
            Updating::Ready => put(&said(format!("Hydra {version} runs from the next start"))),
        }
    }
    put(&PredefinedMenuItem::separator());

    let characters = Submenu::new(
        "Start a character",
        !offer.characters.is_empty() || !offer.shown.is_empty(),
    );
    for name in &offer.characters {
        let _ = characters.append(&entry(&mut entries, name, Does::Start(name.clone())));
    }
    // Those playing, marked: chosen, the play window is shown.
    for (name, key) in &offer.shown {
        let _ = characters.append(&entry(
            &mut entries,
            &format!("* {name}"),
            Does::Start(key.clone()),
        ));
    }
    put(&characters);
    let teams = Submenu::new("Start a team", !offer.teams.is_empty());
    for name in &offer.teams {
        let _ = teams.append(&entry(&mut entries, name, Does::Team(name.clone())));
    }
    put(&teams);
    put(&PredefinedMenuItem::separator());

    let sign_in = CheckMenuItem::new("Start Hydra at sign-in", true, offer.sign_in, None);
    entries.insert(sign_in.id().clone(), Does::SignIn);
    put(&sign_in);
    put(&PredefinedMenuItem::separator());

    let quit = match offer.playing {
        0 => "Shut down Hydra".to_owned(),
        1 => "Shut down Hydra and its character".to_owned(),
        n => format!("Shut down Hydra and its {n} characters"),
    };
    put(&entry(&mut entries, &quit, Does::ShutDown));
    (menu, entries)
}

/// Hydra's mark, drawn: a light H on a dark rounded square, 32 pixels a
/// side, as RGBA.
fn picture() -> Result<tray_icon::Icon, tray_icon::BadIcon> {
    const SIDE: usize = 32;
    const CORNER: usize = 6;
    const GROUND: [u8; 4] = [0x1d, 0x23, 0x2e, 0xff];
    const MARK: [u8; 4] = [0x9f, 0xe0, 0xd2, 0xff];
    const CLEAR: [u8; 4] = [0, 0, 0, 0];
    // Inside the rounded square: past each corner's quarter circle is out.
    let inside = |x: usize, y: usize| {
        let reach = |at: usize| {
            if at < CORNER {
                CORNER - at
            } else if at >= SIDE - CORNER {
                at + 1 + CORNER - SIDE
            } else {
                0
            }
        };
        let (dx, dy) = (reach(x), reach(y));
        dx == 0 || dy == 0 || dx * dx + dy * dy <= CORNER * CORNER
    };
    let mark = |x: usize, y: usize| {
        let stem = (8..12).contains(&x) || (20..24).contains(&x);
        let bar = (14..18).contains(&y) && (8..24).contains(&x);
        (7..25).contains(&y) && (stem || bar)
    };
    let mut rgba = Vec::with_capacity(SIDE * SIDE * 4);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let pixel = match (inside(x, y), mark(x, y)) {
                (false, _) => CLEAR,
                (true, true) => MARK,
                (true, false) => GROUND,
            };
            rgba.extend_from_slice(&pixel);
        }
    }
    tray_icon::Icon::from_rgba(rgba, 32, 32)
}
