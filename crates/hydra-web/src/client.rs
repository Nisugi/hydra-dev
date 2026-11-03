//! One page on the socket: paired first, then shown the hub or a character,
//! and what it asks done.
//!
//! The page shows a character from its seat, as the window does: the same
//! story, so what was said before the page came is there, and the
//! highlights and triggers have already run, once, in the seat's feed. A
//! line typed on the page is sent as one typed in the window; a link's
//! command, or an object menu's entry, is checked as a line from the game
//! is ([`hydra_ui::game_line`]).
//!
//! What changed is looked for every `TICK` while the page shows a
//! character, and every `HUB_TICK` on the hub: each message is sent only
//! when it differs from the last of its kind. The streams the page shows
//! (`thoughts`, `familiar`) are followed as the story is, once it names them.
//! Its layout is kept with the other layouts ([`crate::layout`]).
//! Its highlights editor changes the highlights as the window's does
//! ([`crate::highlights`]).

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use hydra_board::Seat;
use hydra_session::Generation;
use hydra_session::notes;
use hydra_ui::{HubRequest, RunLink, game_line, link_command, object_menu};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::watch;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;

use crate::follow::{Follow, StreamFollow};
use crate::wire::{self, HubOut, In, Out};
use crate::{Server, pairing};

/// How often a page showing a character is told what changed.
const TICK: Duration = Duration::from_millis(100);
/// How often a page showing the hub is.
const HUB_TICK: Duration = Duration::from_millis(500);
/// How long a page has to say its pairing.
const HELLO_FOR: Duration = Duration::from_secs(10);

/// The most a hello may be: a pairing and its wrapping, nothing like a
/// kilobyte. Longer, it is refused before it is read.
const HELLO_MOST: usize = 1024;

/// How often a quiet connection is pinged, and how long one may say nothing
/// -- no message, no pong -- before it is taken for gone: a phone that
/// slept or left the network, which would otherwise be followed for ever.
const PING_EVERY: Duration = Duration::from_secs(30);
const SILENT_FOR: Duration = Duration::from_secs(90);
/// The longest a write to the page, or its close, is waited on: a page
/// that stops reading has its connection ended past it, so the loop that
/// hears its silence and the web page's switch is never held.
const WRITE_FOR: Duration = Duration::from_secs(10);
/// How long an object's menu is waited for.
const MENU_FOR: Duration = Duration::from_secs(10);
/// How often a panel open on the page, the inventory or the tasks, is
/// looked at for a change.
const PANEL_EVERY: Duration = Duration::from_millis(300);
/// How often a page's hotbars files are looked at for a change.
const HOTBARS_EVERY: Duration = Duration::from_secs(1);

/// How often Hydra's General page's picture settings are read again, while a
/// character is shown.
const PICTURES_EVERY: Duration = Duration::from_secs(2);
/// An object's menu asked of the game, until it answers.
struct Asking {
    /// The number the answer carries as its `id`.
    number: u32,
    /// The object's id and noun.
    exist: String,
    noun: String,
    /// The connection it was asked on.
    generation: Option<Generation>,
    /// The answers the story had heard when it was asked.
    after: Option<u64>,
    /// When it was asked.
    since: Instant,
}

/// A character the page shows.
struct Shown {
    seat: Arc<Seat>,
    follow: Follow,
    /// The last view sent, as sent.
    view: Option<String>,
    asking: Option<Asking>,
    /// The streams the page shows, by id.
    streams: BTreeMap<String, StreamFollow>,
    /// Its hotbars, as last read.
    hotbars: Hotbars,
    /// The look of its Targets widget, as its layout last said.
    targets: TargetsLookFile,
    /// Its inventory, while the page's is open.
    inventory: Option<Inventory>,
    /// Its tasks, while the page's are open.
    tasks: Option<Watched>,
    /// Its skill trainer, while the page's is open.
    trainer: Option<TrainerPanel>,
    /// The notes, while the page's are open.
    notes: Option<Watched>,
    /// When it was shown: its banners' keys count from here.
    since: Instant,
    /// The banners last sent, without their time left.
    banners: Option<String>,
}

/// The most ranks a step on the page's trainer moves.
const STEP_MOST: u32 = 1000;

/// The look of a character's Targets widget and its effect chips, from
/// its layout file, read again when the file changes, looked at every
/// [`HOTBARS_EVERY`]: the page's Targets panel and its chips follow the
/// window's widgets.
#[derive(Default)]
struct TargetsLookFile {
    look: hydra_board::targets::TargetsLook,
    /// The chips the layout places; the two the page always had when none.
    chips: Vec<hydra_board::chips::Chip>,
    /// When the layout last changed, as last looked.
    changed: Option<std::time::SystemTime>,
    /// When it was last looked at.
    looked: Option<Instant>,
    /// The character's settings, for how its creatures' tags look.
    looks: hydra_board::looks::Looks,
    /// How its creatures' tags look while `.targetid` shows them.
    tags: Option<hydra_model::targetid::Style>,
}

impl TargetsLookFile {
    /// Read the layout again if it changed since last looked, at most
    /// every [`HOTBARS_EVERY`].
    fn fresh(&mut self, data: &std::path::Path, seat: &Seat) {
        if self.looked.is_some_and(|at| at.elapsed() < HOTBARS_EVERY) {
            return;
        }
        let first = self.looked.is_none();
        self.looked = Some(Instant::now());
        self.tags = seat.instance.as_deref().and_then(|instance| {
            let who = (instance, seat.name.as_str());
            let _ = self.looks.sorting_now(data, who);
            self.looks.tags(data, who)
        });
        let layouts = data.join("layouts");
        let changed = std::fs::metadata(hydra_board::kept::file(
            &layouts,
            seat.instance.as_deref(),
            &seat.name,
        ))
        .and_then(|meta| meta.modified())
        .ok();
        if !first && changed == self.changed {
            return;
        }
        self.changed = changed;
        self.look =
            hydra_board::targets::TargetsLook::load(&layouts, seat.instance.as_deref(), &seat.name);
        self.chips = hydra_board::chips::Chip::load(&layouts, seat.instance.as_deref(), &seat.name);
    }

    /// The page's view of `snapshot`, the targets and chips as this says.
    fn view(
        &self,
        snapshot: &hydra_session::Snapshot,
        lifecycle: hydra_session::State,
    ) -> wire::View {
        wire::view(snapshot, lifecycle, (&self.look, self.tags), &self.chips)
    }
}

/// A character's skill trainer, open on the page.
#[derive(Default)]
struct TrainerPanel {
    /// Its goal profiles, read when it opened and kept as the page changes
    /// them.
    profiles: hydra_board::trainer::GoalProfiles,
    watched: Watched,
}

impl TrainerPanel {
    /// The panel for `seat`, opened now: its profiles read from `data`.
    fn open(data: &std::path::Path, seat: &Seat) -> Self {
        let profiles = hydra_board::trainer::GoalProfiles::load(
            &data.join("layouts"),
            seat.instance.as_deref(),
            &seat.name,
        );
        Self {
            profiles,
            watched: Watched::default(),
        }
    }

    /// The trainer to send the page, as `seat` has it, when it is time to
    /// look and it changed.
    fn changed(&mut self, seat: &Seat) -> Option<Out> {
        if !self.watched.due() {
            return None;
        }
        let out = crate::trainer::trainer(&seat.trainer(), self.profiles.names());
        self.watched
            .changed(&out)
            .then(|| Out::Trainer(Box::new(out)))
    }
}

/// A panel open on the page: looked at every [`PANEL_EVERY`] at most, and
/// sent only when it is other than as last sent.
#[derive(Default)]
struct Watched {
    /// When it was last looked at; none, it is looked at next.
    looked: Option<Instant>,
    /// What was last sent, as sent.
    sent: Option<String>,
}

impl Watched {
    /// Whether it is time to look again; if so, looked at now.
    fn due(&mut self) -> bool {
        if self.looked.is_some_and(|at| at.elapsed() < PANEL_EVERY) {
            return false;
        }
        self.looked = Some(Instant::now());
        true
    }

    /// Whether `out` is other than as last sent; if so, it is the last.
    fn changed(&mut self, out: &impl serde::Serialize) -> bool {
        let said = serde_json::to_string(out).unwrap_or_default();
        if self.sent.as_ref() == Some(&said) {
            return false;
        }
        self.sent = Some(said);
        true
    }
}

/// A character's inventory, open on the page.
#[derive(Default)]
struct Inventory {
    /// The item inspected.
    item: Option<String>,
    watched: Watched,
}

impl Inventory {
    /// The inventory to send the page, as `state` has it, when it changed.
    fn changed(&mut self, state: &hydra_model::GameState) -> Option<Out> {
        if !self.watched.due() {
            return None;
        }
        let out = crate::inventory::inventory(state, true, self.item.as_deref());
        self.watched
            .changed(&out)
            .then(|| Out::Inventory(Box::new(out)))
    }
}

/// The banners to send the page, as `story` has them, when they changed
/// since they were last sent (`last`), or `look` did; `since` keys them.
fn banners_changed(
    story: &hydra_ui::Story,
    look: &hydra_board::banner::Look,
    (since, last): (Instant, &mut Option<String>),
    now: Instant,
) -> Option<Out> {
    let lasting = Duration::from_secs(u64::from(look.seconds));
    let banners = wire::banners(&story.alerts_within(now, lasting), look, since, now);
    let Out::Banners { banners: sent, .. } = &banners else {
        return None;
    };
    let said = serde_json::to_string(&(
        sent.iter().map(|b| (b.key, &b.text)).collect::<Vec<_>>(),
        format!("{look:?}"),
    ))
    .unwrap_or_default();
    (last.as_ref() != Some(&said)).then(|| {
        *last = Some(said);
        banners
    })
}

/// The tasks to send the page, as `story` and `state` have them, when
/// they are open on it and changed.
fn tasks_changed(
    tasks: Option<&mut Watched>,
    story: &hydra_ui::Story,
    state: Option<&hydra_model::GameState>,
) -> Option<Out> {
    let watched = tasks?;
    if !watched.due() {
        return None;
    }
    let out = crate::tasks::tasks(story, state);
    watched.changed(&out).then(|| Out::Tasks(Box::new(out)))
}

/// The notes to send the page, as the file under `data` has them, when
/// they are open on it and changed.
fn notes_changed(notes: Option<&mut Watched>, data: &std::path::Path) -> Option<Out> {
    let watched = notes?;
    if !watched.due() {
        return None;
    }
    let out = crate::notes::read(data);
    watched.changed(&out).then(|| Out::Notes(Box::new(out)))
}

/// A character's hotbars as the page has them: read again when a file of
/// them changes, looked at every [`HOTBARS_EVERY`].
#[derive(Default)]
struct Hotbars {
    file: hydra_ui::hotbar::HotbarFile,
    /// The macros its buttons may name.
    macros: hydra_ui::macros::MacroFile,
    /// When each macro last ran, and where.
    runs: hydra_ui::macros::Runs,
    problems: Vec<String>,
    /// When each file last changed, as last looked.
    changed: Vec<Option<std::time::SystemTime>>,
    /// When the files were last looked at.
    looked: Option<Instant>,
    /// The bars last sent, as sent.
    sent: Option<String>,
}

impl Hotbars {
    /// The bars to send the page, as `story` has the character now, when
    /// they look other than as last sent.
    fn changed_bars(&mut self, story: &hydra_ui::Story) -> Option<Out> {
        let world = story.world()?;
        let bars = wire::hotbars(&self.file, &self.macros, &world);
        let said = serde_json::to_string(&bars).unwrap_or_default();
        if self.sent.as_ref() == Some(&said) {
            return None;
        }
        self.sent = Some(said);
        Some(Out::Hotbars {
            bars,
            problems: self.problems.clone(),
        })
    }

    /// Read the files again if one changed since last looked, at most
    /// every [`HOTBARS_EVERY`].
    fn fresh(&mut self, data: &std::path::Path, seat: &Seat) {
        if self.looked.is_some_and(|at| at.elapsed() < HOTBARS_EVERY) {
            return;
        }
        self.looked = Some(Instant::now());
        let changed: Vec<Option<std::time::SystemTime>> =
            hydra_board::hotbars_paths(data, seat.instance.as_deref(), &seat.name)
                .iter()
                .chain(hydra_board::macros_paths(data, seat.instance.as_deref(), &seat.name).iter())
                .map(|path| {
                    std::fs::metadata(path)
                        .and_then(|meta| meta.modified())
                        .ok()
                })
                .collect();
        if self.looked.is_some() && !self.changed.is_empty() && changed == self.changed {
            return;
        }
        self.changed = changed;
        let (file, mut problems) =
            hydra_board::hotbars_for(data, seat.instance.as_deref(), &seat.name);
        let (macros, macro_problems) =
            hydra_board::macros_for(data, seat.instance.as_deref(), &seat.name);
        problems.extend(macro_problems);
        self.file = file;
        self.macros = macros;
        self.problems = problems;
        self.sent = None;
    }
}

/// One paired page.
struct Page {
    server: Server,
    shown: Option<Shown>,
    /// The last hub and theme sent, as sent.
    hub: Option<String>,
    theme: Option<String>,
    /// The theme the page chose to wear, and its colours; none, the
    /// window's.
    worn: Option<(String, hydra_ui::theme::Palette)>,
    /// The page's highlights editor, while it is open.
    highlights: Option<Editing>,
    /// What to send it next.
    out: Vec<Out>,
    /// It is on the device Hydra runs on: it may log a character in.
    here: bool,
    /// The story's picture settings, and when they were last read.
    pictures: (Option<Instant>, wire::Pictures),
    /// How banners float, as the *Banners* page says, and when it was last
    /// read.
    banner: (Option<Instant>, hydra_board::banner::Look),
}

/// The page's highlights editor, open.
#[derive(Default)]
struct Editing {
    /// The highlights' generation last sent it; none, none sent yet.
    sent: Option<u64>,
}

/// Answer the page on `socket` until it goes, or the web page is no longer
/// wanted on `port` (`wanted`): only once it has said the pairing. A page
/// on the device Hydra runs on (`here`) may log a character in.
pub async fn run<S>(
    socket: WebSocketStream<S>,
    server: Server,
    (mut wanted, port): (watch::Receiver<Option<u16>>, u16),
    here: bool,
) where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let (mut sink, mut stream) = socket.split();
    let hello = tokio::time::timeout(HELLO_FOR, stream.next()).await;
    let paired = match hello {
        Ok(Some(Ok(Message::Text(text)))) if text.len() <= HELLO_MOST => {
            match serde_json::from_str::<In>(&text) {
                Ok(In::Hello { pairing: said }) => pairing::matches(&said, &server.pairing),
                _ => false,
            }
        }
        _ => false,
    };
    if !paired {
        let refused = Out::Refused {
            why: "This device is not paired: open the address the hub shows.".to_owned(),
        };
        if sent(&mut sink, message(&refused)).await {
            closed(&mut sink).await;
        }
        return;
    }
    // Read off the runtime's threads: a stalled disk holds this page alone.
    let folder = server.data.join("themes");
    let themes =
        tokio::task::spawn_blocking(move || hydra_ui::theme::Themes::load(&folder).names())
            .await
            .unwrap_or_default();
    let mut page = Page {
        server,
        shown: None,
        hub: None,
        theme: None,
        worn: None,
        highlights: None,
        out: vec![Out::Welcome { login: here }, Out::Themes { names: themes }],
        here,
        pictures: (None, wire::Pictures::default()),
        banner: (None, hydra_board::banner::BannerFile::default().look()),
    };
    let mut tick = tokio::time::interval(TICK);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut ping = tokio::time::interval(PING_EVERY);
    ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut hub_due = Instant::now();
    let mut heard = Instant::now();
    loop {
        page.look(&mut hub_due);
        for out in page.out.drain(..) {
            if !sent(&mut sink, message(&out)).await {
                return;
            }
        }
        tokio::select! {
            said = stream.next() => match said {
                Some(Ok(Message::Text(text))) => {
                    heard = Instant::now();
                    if let Ok(asked) = serde_json::from_str::<In>(&text) {
                        page.asked(asked).await;
                        hub_due = Instant::now();
                    }
                }
                Some(Ok(Message::Close(_)) | Err(_)) | None => return,
                Some(Ok(_)) => heard = Instant::now(),
            },
            _ = tick.tick() => {}
            _ = ping.tick() => {
                if heard.elapsed() > SILENT_FOR {
                    closed(&mut sink).await;
                    return;
                }
                if !sent(&mut sink, Message::Ping(Vec::new().into())).await {
                    return;
                }
            }
            changed = wanted.changed() => {
                if changed.is_err() || *wanted.borrow() != Some(port) {
                    closed(&mut sink).await;
                    return;
                }
            }
        }
    }
}

/// What the panels open on the page have to say of `shown` -- its
/// inventory, its skill trainer -- each only when it changed, and the link
/// its `goals web` brought.
fn panels(shown: &mut Shown, snapshot: Option<&hydra_session::Snapshot>) -> Vec<Out> {
    let mut out = Vec::new();
    if let (Some(inventory), Some(snapshot)) = (&mut shown.inventory, snapshot) {
        out.extend(inventory.changed(&snapshot.state));
    }
    if let Some(panel) = &mut shown.trainer {
        out.extend(panel.changed(&shown.seat));
    }
    out.extend(offered(&shown.seat));
    out
}

/// How many lines `seat`'s story and streams keep, as its settings file in
/// `data` says.
fn scrollback_of(data: &std::path::Path, seat: &Seat) -> hydra_ui::story::Scrollback {
    use hydra_ui::story::Scrollback;
    seat.instance
        .as_deref()
        .and_then(|instance| hydra_session::settings_store::load(data, instance, &seat.name).ok())
        .and_then(|file| file.section::<Scrollback>(Scrollback::SECTION).ok())
        .unwrap_or_default()
}

/// The skill manager's link a page's `goals web` brought, offered.
fn offered(seat: &Seat) -> Option<Out> {
    seat.page_link().map(|url| Out::Offer {
        text: "The skill manager".to_owned(),
        url,
    })
}

/// `message` sent on `sink` within [`WRITE_FOR`]: whether it went.
async fn sent<K>(sink: &mut K, message: Message) -> bool
where
    K: futures_util::Sink<Message> + Unpin,
{
    matches!(
        tokio::time::timeout(WRITE_FOR, sink.send(message)).await,
        Ok(Ok(()))
    )
}

/// `sink` closed, waited on [`WRITE_FOR`] at most.
async fn closed<K>(sink: &mut K)
where
    K: futures_util::Sink<Message> + Unpin,
{
    let _ = tokio::time::timeout(WRITE_FOR, sink.close()).await;
}

/// `out` as a text message.
fn message(out: &Out) -> Message {
    Message::text(serde_json::to_string(out).unwrap_or_default())
}

impl Page {
    /// Queue the highlights, while the page's editor is open, when they
    /// changed since it was last given them.
    fn look_highlights(&mut self) {
        let Some(editing) = &mut self.highlights else {
            return;
        };
        let highlights = self.server.sessions.highlights();
        let generation = highlights.generation();
        if editing.sent == Some(generation) {
            return;
        }
        editing.sent = Some(generation);
        let (categories, rules) = crate::highlights::listed(&highlights.file());
        self.out.push(Out::Highlights {
            categories,
            rules,
            sounds: crate::highlights::sounds(&self.server.data),
        });
    }

    /// Queue the colours the page wears, when they changed since it was
    /// last given them: its own theme's, or the window's.
    fn look_theme(&mut self) {
        let palette = match &self.worn {
            Some((_, palette)) => Some(palette.clone()),
            None => self.server.sessions.palette(),
        };
        if let Some(palette) = palette {
            let colors = palette.by_name();
            let names = wire::names(&palette);
            let prompt = wire::prompt_looks(&palette);
            let said = serde_json::to_string(&(&colors, &names, &prompt)).unwrap_or_default();
            if self.theme.as_ref() != Some(&said) {
                self.theme = Some(said);
                self.out.push(Out::Theme {
                    colors,
                    names,
                    prompt,
                });
            }
        }
    }

    /// The story's picture settings, read again from Hydra's General page's file
    /// at most every [`PICTURES_EVERY`].
    fn pictures_now(&mut self) -> wire::Pictures {
        let (read, pictures) = &mut self.pictures;
        if read.is_none_or(|at| at.elapsed() >= PICTURES_EVERY) {
            *read = Some(Instant::now());
            *pictures = wire::Pictures::load(&self.server.data);
        }
        pictures.clone()
    }

    /// How banners float, read again from Hydra's settings file at most
    /// every [`PICTURES_EVERY`].
    fn banner_now(&mut self) -> hydra_board::banner::Look {
        let (read, look) = &mut self.banner;
        if read.is_none_or(|at| at.elapsed() >= PICTURES_EVERY) {
            *read = Some(Instant::now());
            *look = hydra_board::own::Own::load(&self.server.data).banner();
        }
        *look
    }

    /// Whether the shown character is still on the table; when it is not,
    /// the page is told and shows none.
    fn still_seated(&mut self, now: Instant) -> bool {
        let Some(shown) = &self.shown else {
            return false;
        };
        let seated = self
            .server
            .sessions
            .glance(now)
            .seats
            .iter()
            .any(|seat| Arc::ptr_eq(seat, &shown.seat));
        if !seated {
            self.shown = None;
            self.hub = None;
            self.out.push(Out::Detached {
                why: "That character is no longer on the table.".to_owned(),
            });
        }
        seated
    }

    /// Queue what changed since the page was last told.
    fn look(&mut self, hub_due: &mut Instant) {
        self.look_theme();
        self.look_highlights();
        let now = Instant::now();
        if self.shown.is_none() && now >= *hub_due {
            *hub_due = now + HUB_TICK;
            let hub = self.hub_now();
            let said = serde_json::to_string(&hub).unwrap_or_default();
            if self.hub.as_ref() != Some(&said) {
                self.hub = Some(said);
                self.out.push(Out::Hub(hub));
            }
        }
        if self.shown.is_none() {
            return;
        }
        let pictures = self.pictures_now();
        let banner = self.banner_now();
        if !self.still_seated(now) {
            return;
        }
        let Some(shown) = &mut self.shown else {
            return;
        };
        let snapshot = shown.seat.snapshot();
        shown.hotbars.fresh(&self.server.data, &shown.seat);
        shown.targets.fresh(&self.server.data, &shown.seat);
        let (lines, answer, streams) = {
            let story = shown.seat.story();
            self.out.extend(banners_changed(
                &story,
                &banner,
                (shown.since, &mut shown.banners),
                now,
            ));
            if let Some(out) = shown.hotbars.changed_bars(&story) {
                self.out.push(out);
            }
            let state = snapshot.as_ref().map(|snapshot| &snapshot.state);
            self.out
                .extend(tasks_changed(shown.tasks.as_mut(), &story, state));
            self.out
                .extend(notes_changed(shown.notes.as_mut(), &self.server.data));
            let streams: Vec<Out> = shown
                .streams
                .iter_mut()
                .filter_map(|(id, follow)| {
                    let (from, lines) = follow.take(story.streams.get(id)?)?;
                    Some(Out::Stream {
                        id: id.clone(),
                        from,
                        lines,
                    })
                })
                .collect();
            let answer = shown.asking.as_ref().and_then(|asking| {
                let number = asking.number.to_string();
                story
                    .menu
                    .as_ref()
                    .filter(|(count, menu)| Some(*count) > asking.after && menu.id == number)
                    .map(|(_, menu)| menu.clone())
            });
            (shown.follow.take(&story, &pictures), answer, streams)
        };
        if let Some((from, lines)) = lines {
            self.out.push(Out::Lines { from, lines });
        }
        self.out.extend(streams);
        if let Some(snapshot) = &snapshot {
            let view = shown.targets.view(snapshot, shown.seat.lifecycle());
            let said = serde_json::to_string(&view).unwrap_or_default();
            if shown.view.as_ref() != Some(&said) {
                shown.view = Some(said);
                self.out.push(Out::View(Box::new(view)));
            }
        }
        self.out.extend(panels(shown, snapshot.as_deref()));
        if let Some(asking) = &shown.asking {
            let generation = snapshot.as_ref().map(|snapshot| snapshot.generation);
            if let Some(menu) = answer {
                let groups = object_menu(
                    &menu,
                    (&asking.exist, &asking.noun),
                    snapshot.as_ref().map(|snapshot| &snapshot.state),
                );
                self.out.push(Out::Menu {
                    noun: asking.noun.clone(),
                    groups: wire::menu(groups),
                });
                shown.asking = None;
            } else if generation != asking.generation || asking.since.elapsed() > MENU_FOR {
                shown.asking = None;
            }
        }
    }

    /// What the page's skill trainer asked of the shown character's, done
    /// as the window's widget does it: a goal stepped, every goal put back,
    /// the goals applied, or a profile loaded, saved or deleted.
    fn trainer_asked(&mut self, asked: In) {
        use hydra_board::trainer::{Change, GoalProfiles};
        let Some(shown) = &mut self.shown else {
            return;
        };
        let seat = Arc::clone(&shown.seat);
        match asked {
            In::TrainerStep { id, up, times } => seat.change_goals(Change::Step {
                id,
                up,
                times: times.clamp(1, STEP_MOST),
            }),
            In::TrainerReset => seat.change_goals(Change::Reset),
            In::TrainerApply => seat.apply_goals(
                &tokio::runtime::Handle::current(),
                self.server.sessions.wake(),
            ),
            In::TrainerProfile { act, name } => {
                let Some(panel) = &mut shown.trainer else {
                    return;
                };
                let name = name.trim().to_owned();
                if name.is_empty() {
                    return;
                }
                let goals = match act.as_str() {
                    "load" => {
                        if let Some(goals) = panel.profiles.profiles.get(&name).cloned() {
                            seat.change_goals(Change::Aim { name, goals });
                        }
                        return;
                    }
                    "save" => match seat.trainer().goals {
                        Some(read) => Some(read.targets()),
                        None => return,
                    },
                    "delete" => None,
                    _ => return,
                };
                match &goals {
                    Some(goals) => {
                        panel.profiles.profiles.insert(name.clone(), goals.clone());
                    }
                    None => {
                        panel.profiles.profiles.remove(&name);
                    }
                }
                GoalProfiles::change(
                    &self.server.data.join("layouts"),
                    seat.instance.as_deref(),
                    &seat.name,
                    (&name, goals),
                );
            }
            _ => {}
        }
    }

    /// A layout request answered: the character's layout read, kept, or
    /// its sharing changed (`crate::layout`); refused for a character not on
    /// the table.
    async fn layout(
        &mut self,
        ask: u32,
        method: &str,
        body: Option<&str>,
        character: Option<&str>,
    ) {
        let (status, body, shared) = match self.layout_of(character) {
            Some(files) => crate::layout::answer(&files, method, body).await,
            None => (409, None, false),
        };
        self.out.push(Out::Layout {
            ask,
            status,
            body,
            shared,
        });
    }

    /// The layout files a request is for: the character it names,
    /// `GAME:Name`, when that one is on the table, though the page shows
    /// another by now; one naming none, the character shown. `None` for a
    /// character not on the table, or none shown.
    fn layout_of(&self, character: Option<&str>) -> Option<crate::layout::Files> {
        let seat = match character {
            Some(named) => self
                .server
                .sessions
                .glance(Instant::now())
                .seats
                .iter()
                .find(|seat| format!("{}:{}", seat.game, seat.name).eq_ignore_ascii_case(named))
                .map(Arc::clone)?,
            None => Arc::clone(&self.shown.as_ref()?.seat),
        };
        Some(crate::layout::files(
            &self.server.data,
            (&seat.game, seat.instance.as_deref()),
            &seat.name,
        ))
    }

    /// The hub as it is now.
    fn hub_now(&self) -> HubOut {
        let glance = self.server.sessions.glance(Instant::now());
        HubOut {
            cards: glance
                .seats
                .iter()
                .map(|seat| {
                    wire::card(
                        (seat.id, &seat.name, &seat.game),
                        seat.lifecycle(),
                        seat.snapshot().as_deref(),
                    )
                })
                .collect(),
            offered: glance.offered,
            teams: glance
                .teams
                .iter()
                .map(|team| wire::TeamOut {
                    name: team.name.clone(),
                    members: team
                        .members
                        .iter()
                        .map(|member| {
                            member
                                .split_once(':')
                                .map_or(member.as_str(), |(_, name)| name)
                                .to_owned()
                        })
                        .collect(),
                })
                .collect(),
            said: glance.said,
            listing: glance
                .listing
                .filter(|_| self.here)
                .map(|listing| wire::ListingOut {
                    account: listing.account,
                    game: listing.game,
                    characters: listing.characters,
                }),
        }
    }

    /// Do what the page asked.
    async fn asked(&mut self, asked: In) {
        match asked {
            In::Hello { .. } => {}
            In::Hub => {
                self.shown = None;
                self.hub = None;
            }
            In::Attach { id } => self.attach(id),
            In::Send { line } => {
                if let Some(shown) = &self.shown {
                    shown.seat.typed(&line, true);
                }
            }
            In::Clip { text } => {
                if let Some(shown) = &self.shown {
                    hydra_board::clip::keep_copied(std::slice::from_ref(&shown.seat), &text);
                }
            }
            In::Link { link } => self.link(link),
            In::Choose { command } => self.game_said(&command),
            asked @ (In::Characters { .. } | In::Login { .. }) => self.logging_in(asked).await,
            In::Launch { name } => self.request(HubRequest::AddHeadless(name)).await,
            In::LaunchTeam { name } => self.request(HubRequest::LaunchTeam(name)).await,
            In::Reconnect { id } => self.request(HubRequest::Reconnect(id)).await,
            In::Remove { id } => self.request(HubRequest::Remove(id)).await,
            In::Streams { ids } => {
                if let Some(shown) = &mut self.shown {
                    let mut was = std::mem::take(&mut shown.streams);
                    shown.streams = ids
                        .into_iter()
                        .map(|id| {
                            let follow = was.remove(&id).unwrap_or_default();
                            (id, follow)
                        })
                        .collect();
                }
            }
            In::Wheel { wheel, path } => self.wheel(&wheel, &path),
            In::Theme { name } => self.wear(name),
            In::Hotbar { bar, button } => self.press(&bar, &button),
            In::Button { command } => self.button(&command),
            In::HighlightsText => self.highlights_text(),
            In::HighlightsMerge { text } => self.highlights_merge(text),
            In::PhoneGet { kind } => self.phone(&kind),
            In::PhonePut { kind, text } => self.phone_put(&kind, &text),
            asked @ (In::PushPair { .. } | In::PushForget { .. }) => self.push_asked(asked),
            asked @ (In::Inventory { .. }
            | In::Tasks { .. }
            | In::Notes { .. }
            | In::NoteNew { .. }
            | In::NoteWrite { .. }
            | In::NoteForget { .. }) => self.panel(asked),
            asked @ (In::TrainerStep { .. }
            | In::TrainerReset
            | In::TrainerApply
            | In::TrainerProfile { .. }) => self.trainer_asked(asked),
            In::Trainer { open } => {
                if let Some(shown) = &mut self.shown {
                    shown.trainer =
                        open.then(|| TrainerPanel::open(&self.server.data, &shown.seat));
                }
            }
            In::InventoryAct { id, act } => self.inventory_act(&id, &act),
            In::InventoryRefresh => {
                if let Some(shown) = &self.shown {
                    let symbol = shown.seat.symbol().unwrap_or('.');
                    shown.seat.send(&format!("{symbol}inventory"));
                }
            }
            In::Highlights { open } => self.highlights = open.then(Editing::default),
            In::HighlightSave { was, name, form } => {
                let kept = name.trim().to_owned();
                self.highlight(Some(kept), move |file| {
                    crate::highlights::save(file, (was.as_deref(), &name), &form)
                });
            }
            In::HighlightSwitch { name, on } => {
                self.highlight(None, move |file| file.switch(&name, on));
            }
            In::HighlightRemove { name } => self.highlight(None, move |file| {
                file.remove(&name).map(|name| format!("{name} taken away."))
            }),
            In::Layout {
                ask,
                method,
                body,
                character,
            } => {
                self.layout(ask, &method, body.as_deref(), character.as_deref())
                    .await;
            }
        }
    }

    /// Show the character seated as `id`, from the end of its story.
    fn attach(&mut self, id: u32) {
        let glance = self.server.sessions.glance(Instant::now());
        let Some(seat) = glance.seats.into_iter().find(|seat| seat.id == id) else {
            self.out.push(Out::Detached {
                why: "That character is no longer on the table.".to_owned(),
            });
            return;
        };
        let follow = Follow::from_end(&seat.story());
        // The character's scrollback, kept by its story and the page alike.
        let scrollback = scrollback_of(&self.server.data, &seat);
        seat.story().scrollback(scrollback);
        self.out.push(Out::Attached {
            id,
            name: seat.name.clone(),
            game: seat.game.clone(),
            streams: wire::streams(&self.server.sessions.own_streams()),
            story_lines: scrollback.story(),
            stream_lines: scrollback.streams(),
        });
        self.out.push(Out::Doll(Box::new(crate::injuries::doll())));
        self.out.push(Out::Wheel {
            wheel: hydra_board::touch_wheel(
                &self.server.data,
                seat.instance.as_deref(),
                &seat.name,
            ),
        });
        self.shown = Some(Shown {
            seat,
            follow,
            view: None,
            asking: None,
            streams: BTreeMap::new(),
            hotbars: Hotbars::default(),
            targets: TargetsLookFile::default(),
            inventory: None,
            tasks: None,
            trainer: None,
            notes: None,
            since: Instant::now(),
            banners: None,
        });
    }

    /// The page's panels: the inventory, the tasks and the notes opened or
    /// closed; a note made, edited or taken out, which has the notes sent
    /// again at once.
    fn panel(&mut self, asked: In) {
        match asked {
            In::Inventory { open } => {
                if let Some(shown) = &mut self.shown {
                    shown.inventory = open.then(Inventory::default);
                }
            }
            In::Tasks { open } => {
                if let Some(shown) = &mut self.shown {
                    shown.tasks = open.then(Watched::default);
                }
            }
            In::Notes { open } => {
                if let Some(shown) = &mut self.shown {
                    shown.notes = open.then(Watched::default);
                }
            }
            In::NoteNew { name } => {
                let name = name.trim().to_owned();
                if let Some(shown) = &mut self.shown
                    && !name.is_empty()
                    && !name.contains(char::is_whitespace)
                    && let Some(instance) = shown.seat.instance.as_deref()
                {
                    let who = (instance, shown.seat.name.as_str());
                    let _ = notes::write(&self.server.data, who, &name, "", &notes::stamp());
                    shown.notes = shown.notes.take().map(|_| Watched::default());
                }
            }
            In::NoteWrite { who, name, text } => {
                let _ = notes::rewrite(&self.server.data, &who, &name, &text, &notes::stamp());
                if let Some(shown) = &mut self.shown {
                    shown.notes = shown.notes.take().map(|_| Watched::default());
                }
            }
            In::NoteForget { who, name } => {
                let _ = notes::remove(&self.server.data, &who, &name);
                if let Some(shown) = &mut self.shown {
                    shown.notes = shown.notes.take().map(|_| Watched::default());
                }
            }
            _ => {}
        }
    }

    /// A link tapped: a command sent; an object's own command sent, or its
    /// menu asked for. A web address the page opens itself.
    fn link(&mut self, link: RunLink) {
        let Some(shown) = &mut self.shown else {
            return;
        };
        match link {
            RunLink::Command { command } => self.game_said(&command),
            RunLink::Url { .. } => {}
            RunLink::Object { exist, noun, coord } => {
                let snapshot = shown.seat.snapshot();
                let state = snapshot.as_ref().map(|snapshot| &snapshot.state);
                if let Some(command) = coord
                    .as_deref()
                    .and_then(|coord| link_command(coord, (&exist, &noun), state))
                {
                    self.game_said(&command);
                    return;
                }
                let number = shown.seat.next_menu();
                let after = shown.seat.story().menu.as_ref().map(|(count, _)| *count);
                shown.seat.send(&format!("_menu #{exist} {number}"));
                shown.asking = Some(Asking {
                    number,
                    exist,
                    noun,
                    generation: snapshot.as_ref().map(|snapshot| snapshot.generation),
                    after,
                    since: Instant::now(),
                });
            }
        }
    }

    /// The hotbar `bar`'s button `button` pressed: what it sends now, sent
    /// as typed; or why nothing is, said.
    fn press(&mut self, bar: &str, button: &str) {
        let Some(shown) = self.shown.as_mut() else {
            return;
        };
        let pressed = {
            let story = shown.seat.story();
            let hotbars = &mut shown.hotbars;
            match story.world() {
                Some(world) => hydra_board::hotbar_command(
                    &hotbars.file,
                    (&hotbars.macros, &mut hotbars.runs),
                    (bar, button),
                    &world,
                    shown.seat.symbol().unwrap_or('.'),
                ),
                None => Err("Not yet: the character is not known yet.".to_owned()),
            }
        };
        // A button's command is a chain: run by the session, as the window
        // runs it.
        match pressed.and_then(|command| hydra_session::steps::steps(&command)) {
            Ok(steps) => shown.seat.run_steps(steps),
            Err(why) => self.out.push(Out::Said { text: why }),
        }
    }

    /// A phone's highlights merged into this computer's, and the file said
    /// again.
    fn highlights_merge(&mut self, text: String) {
        if text.len() > 1024 * 1024 {
            self.out.push(Out::Said {
                text: "The copy is too big to merge.".to_owned(),
            });
            return;
        }
        self.highlight(None, move |file| crate::highlights::merge(file, &text));
        self.highlights_text();
    }

    /// The phone's `kind` kept on this computer, and said again.
    fn phone_put(&mut self, kind: &str, text: &str) {
        let said = match crate::phone::keep(&self.server.data, kind, text) {
            Ok(said) | Err(said) => said,
        };
        self.out.push(Out::Said { text: said });
        self.phone(kind);
    }

    /// The app pairing this phone for push to phone, or forgetting it.
    fn push_asked(&mut self, asked: In) {
        let text = match asked {
            In::PushPair {
                device,
                sandbox,
                name,
                key,
            } => {
                self.push_pair(hydra_board::push::Phone {
                    name,
                    device,
                    sandbox,
                    key,
                    added: 0,
                });
                return;
            }
            In::PushForget { device } => {
                match hydra_board::push::forget(&self.server.data, &device) {
                    Ok(true) => "Push: this phone gets no more pushes.".to_owned(),
                    Ok(false) => "Push: this phone was not paired for push.".to_owned(),
                    Err(why) => why,
                }
            }
            _ => return,
        };
        self.out.push(Out::Said { text });
    }

    /// `phone` paired for push to phone; the app told this desktop's id.
    fn push_pair(&mut self, phone: hydra_board::push::Phone) {
        let name = phone.name.clone();
        match hydra_board::push::pair(&self.server.data, phone) {
            // Forgotten by the player: turned away, and nothing said.
            Ok(paired) if paired.forgotten => {}
            Ok(paired) => {
                self.out.push(Out::PushPaired {
                    desktop: paired.desktop,
                });
                if paired.fresh {
                    self.out.push(Out::Said {
                        text: format!("Push: {name} is paired; a trigger set to push reaches it."),
                    });
                }
            }
            Err(text) => self.out.push(Out::Said { text }),
        }
    }

    /// The highlights file as this computer keeps it, said.
    fn highlights_text(&mut self) {
        let text = self.server.sessions.highlights().file().to_toml();
        self.out.push(Out::HighlightsText {
            text,
            changed: crate::highlights::changed(&self.server.data),
        });
    }

    /// What this computer keeps as the phone's `kind`, said.
    fn phone(&mut self, kind: &str) {
        let kept = crate::phone::kept(&self.server.data, kind);
        self.out.push(Out::Phone {
            kind: kind.to_owned(),
            text: kept.as_ref().map(|(text, _)| text.clone()),
            changed: kept.map(|(_, changed)| changed),
        });
    }

    /// A button of the page's own pressed, or a slice of its own wheel:
    /// `command`'s lines sent as typed, once checked; or say why not.
    fn button(&mut self, command: &str) {
        let Some(shown) = &self.shown else {
            return;
        };
        match hydra_board::button_lines(command, shown.seat.symbol().unwrap_or('.')) {
            Ok(lines) => {
                for line in &lines {
                    shown.seat.send(line);
                }
            }
            Err(why) => self.out.push(Out::Said { text: why }),
        }
    }

    /// The act `act` on the inventory's item `id`, when its menu offers
    /// it: sent as the window's Inventory panel sends it.
    fn inventory_act(&mut self, id: &str, act: &str) {
        let Some(shown) = &mut self.shown else {
            return;
        };
        let Some(snapshot) = shown.seat.snapshot() else {
            return;
        };
        let Some(act) = crate::inventory::offered(&snapshot.state.inventory_snapshot, id, act)
        else {
            self.out.push(Out::Said {
                text: "Not sent: that item does not offer that; Refresh the inventory.".to_owned(),
            });
            return;
        };
        if act == hydra_ui::inventory::Act::Inspect
            && let Some(inventory) = &mut shown.inventory
        {
            inventory.item = Some(id.to_owned());
            inventory.watched.looked = None;
        }
        let line = match act.sent(id) {
            hydra_ui::inventory::Sent::Game(line) | hydra_ui::inventory::Sent::Quietly(line) => {
                line
            }
            hydra_ui::inventory::Sent::Hydra(line) => {
                format!("{}{line}", shown.seat.symbol().unwrap_or('.'))
            }
        };
        shown.seat.send(&line);
    }

    /// `change` made to the highlights, as the window's editor makes it;
    /// what it did said, with the highlight `kept` when one was saved.
    fn highlight<F>(&mut self, kept: Option<String>, change: F)
    where
        F: Fn(&mut hydra_ui::highlight::HighlightFile) -> Result<String, String> + Send + 'static,
    {
        let done = self
            .server
            .sessions
            .highlights()
            .change(&self.server.data, change);
        self.out.push(match done {
            Ok(text) => Out::Highlighted {
                done: true,
                text,
                kept,
            },
            Err(text) => Out::Highlighted {
                done: false,
                text,
                kept: None,
            },
        });
    }

    /// Wear the theme `name` on this page, or the window's (`None`); a
    /// theme that cannot be worn is said, and the window's worn.
    fn wear(&mut self, name: Option<String>) {
        self.worn = None;
        if let Some(name) = name {
            match hydra_ui::theme::Themes::load(&self.server.data.join("themes")).outfit(&name) {
                Ok(outfit) => self.worn = Some((name, outfit.palette)),
                Err(why) => self.out.push(Out::Said {
                    text: format!("{name} cannot be worn: {why}"),
                }),
            }
        }
    }

    /// The touch wheel's slice at `path` fired: its command, read from the
    /// character's files, sent as typed, each line of it in turn; or why
    /// not, said.
    fn wheel(&mut self, wheel: &str, path: &[usize]) {
        let Some(shown) = &self.shown else {
            return;
        };
        let seat = &shown.seat;
        match hydra_board::touch_command(
            &self.server.data,
            (seat.instance.as_deref(), &seat.name),
            wheel,
            path,
        ) {
            Ok(command) => {
                for line in command.split(['\r', '\n']).map(str::trim) {
                    if !line.is_empty() {
                        seat.send(line);
                    }
                }
            }
            Err(why) => self.out.push(Out::Said { text: why }),
        }
    }

    /// Send `line`, which the game gave, once checked; or say why not.
    fn game_said(&mut self, line: &str) {
        let Some(shown) = &self.shown else {
            return;
        };
        let symbols = (
            shown.seat.symbol().unwrap_or('.'),
            shown.seat.lich_symbol().unwrap_or(';'),
        );
        match game_line(line, symbols) {
            Ok(line) => shown.seat.send(line),
            Err(why) => self.out.push(Out::Said {
                text: format!("Not sent: {why}"),
            }),
        }
    }

    /// Ask the binary for `request`, as the hub does, and say its answer.
    /// The login form's requests: an account's characters listed, or one
    /// logged in. Refused for a page on another device.
    async fn logging_in(&mut self, asked: In) {
        if self.refused_here() {
            return;
        }
        match asked {
            In::Characters {
                account,
                password,
                game,
                remember,
            } => {
                let account = hydra_ui::Account {
                    account,
                    password: hydra_ui::Password::new(password.0),
                    game,
                    remember,
                };
                self.request(HubRequest::Characters(account)).await;
            }
            In::Login {
                account,
                password,
                game,
                character,
                remember,
            } => {
                let login = hydra_ui::Login {
                    account,
                    password: hydra_ui::Password::new(password.0),
                    game,
                    character,
                    remember,
                };
                self.request(HubRequest::Login(login)).await;
            }
            _ => {}
        }
    }

    /// Whether a login is refused, as one is from a page on another
    /// device: a password crosses the home network in the clear.
    fn refused_here(&mut self) -> bool {
        if !self.here {
            self.out.push(Out::Said {
                text: "A character is logged in from the device Hydra runs on.".to_owned(),
            });
        }
        !self.here
    }

    async fn request(&mut self, request: HubRequest) {
        let Some(control) = self.server.sessions.answerer() else {
            self.out.push(Out::Said {
                text: "Hydra is not ready for that yet.".to_owned(),
            });
            return;
        };
        let text = control(request).await;
        if !text.is_empty() {
            self.out.push(Out::Said { text });
        }
        self.hub = None;
    }
}
