//! `.inventory`: the whole inventory, from the game's inventory manager --
//! every item worn and in every container, open or not, with its weight
//! and each container's capacity -- for the Inventory panel.
//!
//! `.inventory` asks for it: `_inventory manager <token>`. A big container
//! comes a page at a time: each cursor the game sends is asked for in turn
//! (`_inventory manager <token> continue <room> <root> <last>`), no more
//! than [`IN_FLIGHT`] at once, and the tree is whole when none is left. A
//! load the game calls stale starts over, at most [`RESTARTS`] times. The
//! character's state folds the responses in as they come
//! (`InventorySnapshot`); this only asks.
//!
//! `.inventory <id>` asks for one item's detail -- look, inspect, analyze,
//! recall -- `_inventory viewitem <token> <id>`.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use hydra_protocol::{Continuation, Frame, InventoryResponse};
use hydra_session::claimant::Claimed;
use hydra_session::{Event, Notice, NoticeKind, Origin, SessionHandle};

use crate::commands::Handler;

/// The most pages asked for at once.
pub(crate) const IN_FLIGHT: usize = 4;

/// The most times a stale load starts over.
pub(crate) const RESTARTS: u32 = 2;

/// How long the game is given to answer any one request.
const ANSWER: Duration = Duration::from_secs(10);

/// A request token no other of this process's is: the game echoes it, and
/// a response to another's request is not this load's.
fn token() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    format!("hy{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// What a response to a load did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// Not one of this load's.
    Foreign,
    /// Ask these of the game.
    Send(Vec<String>),
    /// The tree is whole: so many items.
    Done(usize),
    /// It could not be loaded, and why.
    Failed(String),
}

/// One load of the whole inventory: the requests out, by token (a page's
/// with its cursor), the cursors waiting their turn, and every cursor seen.
#[derive(Debug, Default)]
pub(crate) struct Load {
    out: BTreeMap<String, Option<(String, String)>>,
    queued: VecDeque<(String, String)>,
    seen: BTreeSet<(String, String)>,
    room: String,
    items: BTreeSet<String>,
    restarts: u32,
}

impl Load {
    /// The first request.
    pub(crate) fn start(&mut self) -> Vec<String> {
        self.out.clear();
        self.queued.clear();
        self.seen.clear();
        self.items.clear();
        let token = token();
        self.out.insert(token.clone(), None);
        vec![format!("_inventory manager {token}")]
    }

    /// What `response` does to the load.
    pub(crate) fn heard(&mut self, response: &InventoryResponse) -> Step {
        if self.out.remove(&response.token).is_none() {
            return Step::Foreign;
        }
        if let Some(state) = &response.state {
            if self.restarts >= RESTARTS {
                return Step::Failed(format!("the game said the load was {state}"));
            }
            self.restarts += 1;
            return Step::Send(self.start());
        }
        if !response.room.is_empty() {
            self.room.clone_from(&response.room);
        }
        self.items
            .extend(response.items.iter().map(|item| item.id.clone()));
        for Continuation { root, last } in &response.continuations {
            let cursor = (root.clone(), last.clone());
            if self.seen.insert(cursor.clone()) {
                self.queued.push_back(cursor);
            }
        }
        let mut send = Vec::new();
        while self.out.len() < IN_FLIGHT
            && let Some((root, last)) = self.queued.pop_front()
        {
            let token = token();
            send.push(format!(
                "_inventory manager {token} continue {} {root} {last}",
                self.room
            ));
            self.out.insert(token, Some((root, last)));
        }
        if self.out.is_empty() {
            Step::Done(self.items.len())
        } else {
            Step::Send(send)
        }
    }
}

/// What a `.inventory` line asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    /// The whole inventory.
    Load,
    /// One item's detail, by its id.
    Detail(String),
    /// What it does.
    Help,
}

/// What `rest`, the line after `inventory`, asks.
pub(crate) fn asked(rest: &str) -> Asked {
    let rest = rest.trim().trim_start_matches('#');
    if rest.is_empty() || rest.eq_ignore_ascii_case("refresh") {
        Asked::Load
    } else if rest.eq_ignore_ascii_case("help") {
        Asked::Help
    } else {
        Asked::Detail(rest.to_owned())
    }
}

/// What `.inventory help` says.
const HELP: &[&str] = &[
    "inventory        the whole inventory, for the Inventory panel: every item worn and in every container",
    "inventory <id>   one item's detail: look, inspect, analyze, recall",
];

/// The `.inventory` family.
pub(crate) fn family(handle: SessionHandle) -> Handler {
    let loading = Arc::new(AtomicBool::new(false));
    Arc::new(move |line: &str, _| {
        let line = line.trim();
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        if !(word.eq_ignore_ascii_case("inventory") || word.eq_ignore_ascii_case("inv")) {
            return None;
        }
        let say = |kind, lines: Vec<String>| {
            handle.say(Notice::prose(kind, lines).answering());
        };
        match asked(rest) {
            Asked::Help => handle.say(
                Notice::table(
                    NoticeKind::Info,
                    HELP.iter().map(|&line| line.to_owned()).collect(),
                )
                .answering(),
            ),
            Asked::Detail(id) => {
                let line = format!("_inventory viewitem {} {id}", token());
                let handle = handle.clone();
                crate::commands::spawn(async move {
                    let _ = handle.send(&line, Origin::Player, ANSWER).await;
                });
            }
            Asked::Load => {
                if loading.swap(true, Ordering::AcqRel) {
                    say(
                        NoticeKind::Info,
                        vec!["The inventory is loading already.".to_owned()],
                    );
                } else {
                    let handle = handle.clone();
                    let loading = Arc::clone(&loading);
                    crate::commands::spawn(async move {
                        let said = load(&handle).await;
                        loading.store(false, Ordering::Release);
                        handle.say(said.answering());
                    });
                }
            }
        }
        Some(Claimed::Done)
    })
}

/// Load the whole inventory on `handle`'s character: what to say of it.
async fn load(handle: &SessionHandle) -> Notice {
    let mut events = handle.subscribe();
    let mut load = Load::default();
    let send = |lines: Vec<String>| {
        for line in lines {
            let handle = handle.clone();
            crate::commands::spawn(async move {
                let _ = handle.send(&line, Origin::Player, ANSWER).await;
            });
        }
    };
    send(load.start());
    loop {
        let heard = tokio::time::timeout(ANSWER, events.recv()).await;
        let event = match heard {
            Err(_) => {
                return Notice::line(
                    NoticeKind::Warn,
                    "Inventory: the game did not answer, so it is not whole.",
                );
            }
            Ok(Err(tokio::sync::broadcast::error::RecvError::Lagged(_))) => continue,
            Ok(Err(_)) => {
                return Notice::line(NoticeKind::Warn, "Inventory: the session ended.");
            }
            Ok(Ok(event)) => event,
        };
        let Event::Frame(frame) = event else {
            continue;
        };
        let Frame::InventoryManager(response) = *frame else {
            continue;
        };
        match load.heard(&response) {
            Step::Foreign => {}
            Step::Send(lines) => send(lines),
            Step::Done(items) => {
                return Notice::line(NoticeKind::Info, format!("Inventory: {items} items."));
            }
            Step::Failed(why) => {
                return Notice::line(NoticeKind::Warn, format!("Inventory: not loaded: {why}."));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use hydra_protocol::Parser;

    use super::*;

    /// The response the game sends to the request `line`, its items
    /// `items` (`(id, parent)`), cut off at `cursors`.
    fn answer(line: &str, items: &[(&str, &str)], cursors: &[(&str, &str)]) -> InventoryResponse {
        let words: Vec<&str> = line.split_whitespace().collect();
        let echo = match words.as_slice() {
            [_, _, _, "continue", place, top, after] => {
                format!(" room='{place}' root='{top}' after='{after}'")
            }
            _ => " room='7'".to_owned(),
        };
        let mut markup = format!("<inventoryManager id='{}'{echo}>", words[2]);
        for (id, parent) in items {
            let loc = if *parent == "player" {
                "worn,player".to_owned()
            } else {
                format!("in,{parent}")
            };
            let _ = write!(
                markup,
                "<i id='{id}' loc='{loc}' name=\"a,plain,thing\" weight='1'/>"
            );
        }
        for (root, last) in cursors {
            let _ = write!(markup, "<continuation root='{root}' last='{last}'/>");
        }
        markup.push_str("</inventoryManager>");
        let frames = Parser::new().parse_line(&markup);
        frames
            .into_iter()
            .find_map(|frame| match frame {
                Frame::InventoryManager(response) => Some(response),
                _ => None,
            })
            .expect("a response")
    }

    /// The first request, then each cursor asked for as it comes, with the
    /// room the first response named; whole when every page is in.
    #[test]
    fn a_load_asks_for_each_page_until_the_tree_is_whole() {
        let mut load = Load::default();
        let first = load.start();
        assert_eq!(first.len(), 1);
        assert!(first[0].starts_with("_inventory manager hy"), "{first:?}");
        let Step::Send(pages) = load.heard(&answer(
            &first[0],
            &[("1", "player"), ("2", "1")],
            &[("1", "2")],
        )) else {
            panic!("pages to ask");
        };
        assert_eq!(pages.len(), 1);
        assert!(pages[0].ends_with(" continue 7 1 2"), "{pages:?}");
        let Step::Send(next) = load.heard(&answer(&pages[0], &[("3", "1")], &[("1", "3")])) else {
            panic!("another page");
        };
        assert!(next[0].ends_with(" continue 7 1 3"), "{next:?}");
        assert_eq!(
            load.heard(&answer(&next[0], &[("4", "1")], &[])),
            Step::Done(4)
        );
    }

    /// No more than four pages are asked at once; the rest wait their turn,
    /// and a cursor sent twice is asked once.
    #[test]
    fn no_more_than_four_pages_are_out_at_once() {
        let mut load = Load::default();
        let first = load.start();
        let cursors = [
            ("a", "1"),
            ("b", "1"),
            ("c", "1"),
            ("d", "1"),
            ("e", "1"),
            ("a", "1"),
        ];
        let Step::Send(pages) = load.heard(&answer(&first[0], &[("1", "player")], &cursors)) else {
            panic!("pages to ask");
        };
        assert_eq!(pages.len(), IN_FLIGHT);
        let Step::Send(fifth) = load.heard(&answer(&pages[0], &[], &[])) else {
            panic!("the fifth's turn");
        };
        assert_eq!(fifth.len(), 1);
        assert!(fifth[0].ends_with(" e 1"), "{fifth:?}");
        for page in pages[1..].iter().chain(&fifth) {
            let _ = load.heard(&answer(page, &[], &[]));
        }
        assert!(load.out.is_empty(), "every page in, the repeat never asked");
    }

    /// A stale load starts over with a fresh request, at most twice; then
    /// it fails. Another's response is not this load's.
    #[test]
    fn a_stale_load_starts_over_then_fails() {
        let mut load = Load::default();
        let mut line = load.start().remove(0);
        let stale = |line: &str| {
            let words: Vec<&str> = line.split_whitespace().collect();
            let markup = format!(
                "<inventoryManager id='{}' room='7' state='stale'></inventoryManager>",
                words[2]
            );
            Parser::new()
                .parse_line(&markup)
                .into_iter()
                .find_map(|frame| match frame {
                    Frame::InventoryManager(response) => Some(response),
                    _ => None,
                })
                .expect("a response")
        };
        assert_eq!(
            load.heard(&answer("_inventory manager someone", &[], &[])),
            Step::Foreign
        );
        for _ in 0..RESTARTS {
            let Step::Send(again) = load.heard(&stale(&line)) else {
                panic!("started over");
            };
            line = again[0].clone();
        }
        assert!(matches!(load.heard(&stale(&line)), Step::Failed(_)));
    }

    #[test]
    fn a_line_asks_the_whole_or_one_item() {
        assert_eq!(asked(""), Asked::Load);
        assert_eq!(asked("refresh"), Asked::Load);
        assert_eq!(asked("#309585704"), Asked::Detail("309585704".to_owned()));
        assert_eq!(asked("help"), Asked::Help);
    }

    /// `.inventory` on a running character: the request goes out, the
    /// game's cursor is asked for, and the character's state holds the
    /// whole tree.
    #[tokio::test(start_paused = true)]
    async fn inventory_loads_the_whole_tree_into_the_state() {
        use hydra_net::AnsweringSource;
        use hydra_session::Session;
        let (source, game) = AnsweringSource::new(
            b"<prompt time=\"1000\">&gt;</prompt>
",
        );
        let session = Session::new(source);
        let handle = session.handle();
        let login = crate::account::Login {
            character: "Ashryn".to_owned(),
            account: "a".to_owned(),
            game_code: "GSX".to_owned(),
        };
        let alone = crate::relay::alone(&handle, &login.game_code, &login.character);
        crate::commands::install(
            &handle,
            &login,
            alone,
            &crate::lich_command::Lichs::default(),
            hydra_session::stream_rules::StreamRules::default(),
        );
        let running = tokio::spawn(session.run());
        tokio::time::sleep(Duration::from_millis(10)).await;
        let asked = |game: &hydra_net::TranscriptHandle, start: &str| {
            game.lines()
                .into_iter()
                .rfind(|line| line.starts_with(start))
                .expect(start)
        };
        let typed = handle.clone();
        tokio::spawn(async move { typed.send(".inventory", Origin::Player, ANSWER).await });
        tokio::time::sleep(Duration::from_millis(50)).await;
        let first = asked(&game, "_inventory manager hy");
        let token = first.rsplit(' ').next().expect("a token").to_owned();
        game.say(
            format!(
                "<inventoryManager id='{token}' room='7'><i id='1' loc='worn,player' name=\"a,plain,cloak\" weight='4' in_max='2000'/><i id='2' loc='in,1' name=\"a,gold,ring\" weight='0'/><continuation root='1' last='2'/></inventoryManager>
<prompt time=\"1001\">&gt;</prompt>
"
            )
            .as_bytes(),
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
        let page = asked(&game, "_inventory manager");
        assert!(page.ends_with(" continue 7 1 2"), "{page}");
        let words: Vec<&str> = page.split_whitespace().collect();
        game.say(
            format!(
                "<inventoryManager id='{}' room='7' root='1' after='2'><i id='3' loc='in,1' name=\"a,pink,pearl\" weight='0'/></inventoryManager>
<prompt time=\"1002\">&gt;</prompt>
",
                words[2]
            )
            .as_bytes(),
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
        let state = handle.snapshot().await.expect("a snapshot").state;
        assert!(state.inventory_snapshot.is_complete());
        assert_eq!(state.inventory_snapshot.contents_of("1").count(), 2);
        running.abort();
    }
}
