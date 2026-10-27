//! The walk: every reachable room entered once, asked the verbs on its
//! first arrival, and every exit of every room tried once in each
//! direction, depth first, on the survey's own map.
//!
//! In a room with an exit left to try, the first is sent. In one with
//! none, the nearest room that has one is reached over the edges already
//! walked. When no room has one, the survey is done. A refused exit is
//! logged with the game's words and never sent again; one the game asks
//! a wait or a stand for is sent again after it. Dead, the character says
//! `healme` and goes on from where it stands. Hurt, it rests where it is.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use hydra_model::GameState;
use hydra_model::movement::{MoveFeedback, classify};
use hydra_protocol::frame::LinkKind;
use hydra_session::ask::{Listener, Lost};
use hydra_session::{Origin, SessionHandle};
use tokio_util::sync::CancellationToken;

use crate::graph::{Graph, Seen, is_direction};
use crate::log::{
    Body, EdgeRecord, EdgeResult, EventRecord, Happening, Log, RoomRecord, Sid, VerbRecord, Via,
    file_name, newest, read, stamp_now,
};
use crate::probes;

/// How long a verb's or a move's answer is waited for.
const ANSWER_WAIT: Duration = Duration::from_secs(4);

/// How long after an arrival the room's text is waited for.
const ROOM_WAIT: Duration = Duration::from_secs(2);

/// How long a move that has had no answer at all is waited for before it
/// is taken to have done nothing: a slow server answers late, not never.
const MOVE_WAIT: Duration = Duration::from_secs(20);

/// Health below this and the character rests before going on.
const REST_BELOW: u32 = 40;

/// Rested up to this, or [`REST_MOST`], and the walk goes on.
const RESTED_AT: u32 = 70;

/// The longest a rest lasts.
const REST_MOST: Duration = Duration::from_mins(3);

/// The longest `healme` is waited for.
const HEAL_WAIT: Duration = Duration::from_mins(1);

/// The verbs a dead end that shows no way out is tried with, after `out`
/// and the way back: what the game has rooms leave by with nothing named.
const ESCAPES: [&str; 7] = ["search", "jump", "dive", "lay", "swim", "crawl", "climb"];

/// The longest a stun is waited out.
const STUN_WAIT: Duration = Duration::from_mins(1);

/// How long a room that shows no way out is given for the game to move
/// the character on by itself, as a fall or a current does.
const TRANSIT_WAIT: Duration = Duration::from_secs(15);

/// How long the player must have sent nothing before the walk, having
/// yielded to them, goes on.
const PLAYER_QUIET: Duration = Duration::from_secs(5);

/// How many times an exit the game asked a wait or a stand for is sent
/// again.
const RETRIES: usize = 3;

/// How a survey is to run.
#[derive(Clone, Debug)]
pub struct Setting {
    /// Where the run files go.
    pub dir: PathBuf,
    /// The game instance, for the records.
    pub server: String,
    /// The character, for the records and the file name.
    pub character: String,
    /// A new run, or one resumed.
    pub resume: Resume,
}

/// Which run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Resume {
    /// A new run from this room.
    #[default]
    New,
    /// The newest run of this character's, gone on with.
    Newest,
    /// That run file, gone on with.
    File(PathBuf),
}

/// What the walk tells as it goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Progress {
    /// The run file, opened or resumed.
    Started {
        /// The file.
        path: PathBuf,
        /// Whether resumed.
        resumed: bool,
    },
    /// A room first entered.
    Room {
        /// Its id.
        sid: Sid,
        /// Its title.
        title: String,
        /// Rooms so far.
        rooms: usize,
        /// Exits left to try, over every room.
        untried: usize,
    },
    /// The character died, and `healme` is sent.
    Died,
    /// It is back.
    Healed,
    /// Something to know, in words.
    Note(String),
}

/// How a run ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary {
    /// The run file.
    pub path: PathBuf,
    /// Rooms seen.
    pub rooms: usize,
    /// Edges that arrived.
    pub edges: usize,
    /// Exits left to try.
    pub untried: usize,
    /// Whether every exit was tried.
    pub done: bool,
}

/// Who hears the progress.
pub type Teller = Arc<dyn Fn(Progress) + Send + Sync>;

/// Run a survey on `handle`'s character as `setting` says, until it is
/// done or `stop` is cancelled.
///
/// # Errors
///
/// The session could not be joined, the run file could not be opened or
/// written, or the connection went.
pub async fn survey(
    handle: SessionHandle,
    setting: Setting,
    stop: CancellationToken,
    tell: Teller,
) -> Result<Summary, String> {
    let listener = Listener::join(&handle, stop.clone())
        .await
        .ok_or_else(|| "the session has ended".to_owned())?;
    let mut walk = Walk::open(listener, &setting, stop, tell)?;
    let ended = walk.run().await;
    let done = matches!(ended, Ok(true));
    let here = walk.here.clone();
    let _ = walk.log.write(Body::Event(EventRecord {
        sid: here,
        what: Happening::Stopped,
    }));
    let summary = Summary {
        path: walk.log.path().to_path_buf(),
        rooms: walk.graph.len(),
        edges: walk.graph.edges(),
        untried: walk.graph.untried(),
        done,
    };
    match ended {
        Ok(_) | Err(Lost::Stopped) => Ok(summary),
        Err(Lost::Connection) => Err(format!(
            "the connection went; {} rooms are in {}",
            summary.rooms,
            summary.path.display()
        )),
    }
}

/// The walk under way.
struct Walk {
    listener: Listener,
    log: Log,
    graph: Graph,
    /// The room the character stands in.
    here: Sid,
    /// The cast that tests magic, when the character knows a spell for it.
    cast: Option<String>,
    /// Whether SENSE is asked: a Ranger's.
    ranger: bool,
    /// The words of the thing each `go` of a room names, by room and
    /// command: found again in the room and sent by its id, since a
    /// noun can name two things and an id names one.
    names: HashMap<(Sid, String), String>,
    /// How many lines the player had sent when the walk last looked: more
    /// means the player is moving the character, and the walk waits.
    player_sent: u64,
    /// The model's count of arrivals the walk last acted on: more means
    /// the character moved outside a step, and the state says where.
    acted_on: u32,
    /// How often a route's edge led somewhere else, by room and command:
    /// forgotten at the second time, since once can be the player's doing.
    misses: HashMap<(Sid, String), u32>,
    stop: CancellationToken,
    tell: Teller,
}

impl Walk {
    /// The run file opened, new or resumed, and the starting room known.
    fn open(
        listener: Listener,
        setting: &Setting,
        stop: CancellationToken,
        tell: Teller,
    ) -> Result<Self, String> {
        std::fs::create_dir_all(&setting.dir).map_err(|why| why.to_string())?;
        let resumed = match &setting.resume {
            Resume::New => None,
            Resume::File(path) => Some(path.clone()),
            Resume::Newest => Some(
                newest(&setting.dir, &setting.server, &setting.character)
                    .ok_or_else(|| "there is no run of this character's to resume".to_owned())?,
            ),
        };
        let (path, run, graph) = if let Some(path) = resumed {
            let records = read(&path)?;
            // A file with no record of a run is not one: resumed, it would
            // only be written to.
            let Some(first) = records.first() else {
                return Err(format!("{} is not a survey run", path.display()));
            };
            let run = first.run.clone();
            (path, run, Graph::from_records(&records))
        } else {
            let stamp = stamp_now();
            (
                setting
                    .dir
                    .join(file_name(&setting.server, &setting.character, &stamp)),
                stamp,
                Graph::default(),
            )
        };
        let resumed = !graph.is_empty();
        let log = Log::open(
            path.clone(),
            run,
            setting.server.clone(),
            setting.character.clone(),
        )?;
        let state = listener.state();
        let ranger = state
            .character
            .identity
            .profession
            .as_deref()
            .is_some_and(|profession| profession.eq_ignore_ascii_case("Ranger"));
        let cast = probes::CAST_SPELLS
            .iter()
            .find(|number| state.known_spells.knows(**number) == Some(true))
            .map(|number| format!("incant {number}"));
        tell(Progress::Started {
            path: path.clone(),
            resumed,
        });
        if cast.is_none() {
            tell(Progress::Note(
                "no 101 or 601 in the spell list, so magic is not tested".to_owned(),
            ));
        }
        Ok(Self {
            listener,
            log,
            graph,
            here: String::new(),
            cast,
            ranger,
            names: HashMap::new(),
            player_sent: 0,
            acted_on: 0,
            misses: HashMap::new(),
            stop,
            tell,
        })
    }

    /// The walk, to its end or a stop.
    /// `true` when every exit is tried; `false` when the walk is stuck in a
    /// room it knows no way out of.
    async fn run(&mut self) -> Result<bool, Lost> {
        self.settle_here().await?;
        loop {
            if self.stop.is_cancelled() {
                return Err(Lost::Stopped);
            }
            self.recover().await?;
            self.yield_to_player().await?;
            if self.moved_outside_a_step().await? {
                continue;
            }
            if let Some(cmd) = self.graph.next_untried(&self.here) {
                self.step(&cmd).await?;
                continue;
            }
            let Some(route) = self.graph.route_to_untried(&self.here) else {
                // Nothing left from where the walk believes it stands:
                // first, where it really stands. A late answer can have
                // moved it without the walk knowing.
                if self.resynced().await? {
                    continue;
                }
                if self.graph.untried() == 0 {
                    return Ok(true);
                }
                if self.waited_for_transit().await? {
                    continue;
                }
                // Exits are left elsewhere, but no walked edge leads out of
                // here: a dead end reached by a path that shows no way
                // back. The obvious ways are tried before giving up.
                if self.escaped().await? {
                    continue;
                }
                // Stuck. The player is asked to walk the character out, and
                // the walk goes on by itself from wherever that is.
                (self.tell)(Progress::Note(format!(
                    "stuck in {} with no known way out; walk me out and I go on from there",
                    self.here
                )));
                let arrivals = self.listener.state().arrivals;
                while self.listener.state().arrivals == arrivals {
                    self.listener.hold(Duration::from_secs(1)).await?;
                }
                if !self.resynced().await? {
                    return Ok(false);
                }
                continue;
            };
            for (cmd, expected) in route {
                let from = self.here.clone();
                if cmd.is_empty() {
                    // The game does this step itself: waited for.
                    let arrivals = self.listener.state().arrivals;
                    let until = std::time::Instant::now() + MOVE_WAIT;
                    while self.listener.state().arrivals == arrivals
                        && std::time::Instant::now() < until
                    {
                        self.listener.hold(Duration::from_millis(200)).await?;
                    }
                    if !self.resynced().await? || self.here != expected {
                        self.graph.forget_edge(&from, "");
                        break;
                    }
                    continue;
                }
                let landed = self.step(&cmd).await?;
                if landed.as_deref() != Some(expected.as_str()) {
                    // Not where the edge led before: planned again from
                    // wherever this is. Once can be the player's doing;
                    // twice, the edge is no longer trusted.
                    let misses = self.misses.entry((from.clone(), cmd.clone())).or_default();
                    *misses += 1;
                    if *misses >= 2 {
                        self.graph.forget_edge(&from, &cmd);
                    }
                    break;
                }
            }
        }
    }

    /// The room the character stands in, known or new: on a resume by its
    /// words alone, on a start the first room.
    async fn settle_here(&mut self) -> Result<(), Lost> {
        self.wait_for_room().await?;
        self.acted_on = self.listener.state().arrivals;
        let seen = seen(self.listener.state());
        if let Some(sid) = self.graph.identify(&seen, None) {
            self.here = sid;
            self.refresh_exits();
            let _ = self.log.write(Body::Event(EventRecord {
                sid: self.here.clone(),
                what: Happening::Resumed,
            }));
            return Ok(());
        }
        let resumed = !self.graph.is_empty();
        self.here = self.enter(seen, None).await?;
        if resumed {
            let _ = self.log.write(Body::Event(EventRecord {
                sid: self.here.clone(),
                what: Happening::Resumed,
            }));
        }
        Ok(())
    }

    /// A room first entered: asked the verbs, its exits listed, recorded.
    /// Its id.
    async fn enter(&mut self, seen: Seen, via: Option<Via>) -> Result<Sid, Lost> {
        let mut record = RoomRecord {
            uid: seen.uid.clone(),
            title: seen.title.clone(),
            desc: seen.desc.clone(),
            compass: seen.compass.clone(),
            via: via.clone(),
            ..RoomRecord::default()
        };
        let state = self.listener.state();
        record.paths = state
            .room
            .component("room exits")
            .map(hydra_protocol_plain)
            .unwrap_or_default();
        record.roommeta = state
            .room
            .meta
            .as_ref()
            .map(|meta| meta.attrs.iter().cloned().collect())
            .unwrap_or_default();
        let objects: Vec<(String, String)> = things(state)
            .into_iter()
            .map(|(text, noun, _)| (text, noun))
            .collect();
        let sid = self.graph.add_room(seen.clone(), seen.compass.clone(), via);
        record.sid.clone_from(&sid);
        record.pos = self.graph.room(&sid).and_then(|room| room.pos);

        let mut ways = self.ask_verbs(&sid, &mut record, &objects).await?;
        // Ways out the room's objects name, locked doors among them.
        ways.extend(
            objects
                .iter()
                .filter(|(_, noun)| probes::is_portal_noun(noun))
                .cloned(),
        );
        let commands = probes::go_commands(&ways);
        for (cmd, text) in &commands {
            self.names.insert((sid.clone(), cmd.clone()), text.clone());
        }
        self.graph
            .add_exits(&sid, commands.into_iter().map(|(cmd, _)| cmd));
        record.exits = self
            .graph
            .room(&sid)
            .map(|room| room.exits.clone())
            .unwrap_or_default();
        let _ = self.log.write(Body::Room(Box::new(record)));
        (self.tell)(Progress::Room {
            sid: sid.clone(),
            title: seen.title,
            rooms: self.graph.len(),
            untried: self.graph.untried(),
        });
        Ok(sid)
    }

    /// The verbs asked in a room first entered, each logged as it answers,
    /// what they say of the room put on its record. The nouns they name as
    /// ways out.
    async fn ask_verbs(
        &mut self,
        sid: &str,
        record: &mut RoomRecord,
        objects: &[(String, String)],
    ) -> Result<Vec<(String, String)>, Lost> {
        let mut ways: Vec<(String, String)> = Vec::new();
        let verbs: Vec<String> = [probes::SPLASH, probes::FORAGE_SENSE]
            .into_iter()
            .map(str::to_owned)
            .chain(self.ranger.then(|| probes::SENSE.to_owned()))
            .chain(self.ranger.then(|| probes::TRACK_AREA.to_owned()))
            .chain(self.cast.clone())
            .chain([probes::LOCATION.to_owned(), probes::ANAL_ROOM.to_owned()])
            .collect();
        for verb in verbs {
            self.recover().await?;
            let reply = self
                .listener
                .ask(&verb, Origin::Survey, ANSWER_WAIT)
                .await?;
            let lines = reply.texts();
            let _ = self.log.write(Body::Verb(VerbRecord {
                sid: sid.to_owned(),
                verb: verb.clone(),
                lines: lines.clone(),
                rt: reply.roundtime,
                cast_rt: reply.cast_time,
                prompt_closed: reply.prompt_closed,
            }));
            match verb.as_str() {
                probes::SENSE => {
                    if let Some(sensed) = probes::sensed(&lines) {
                        record.climate = sensed.climate;
                        record.terrain = sensed.terrain;
                        record.animals = sensed.animals;
                        record.overhead = sensed.overhead;
                        if let Some(exit) = &sensed.exit {
                            for thing in probes::listed(exit) {
                                ways.extend(way(&thing, objects));
                            }
                        }
                        record.sensed_exit = sensed.exit;
                    }
                }
                probes::LOCATION => record.location = probes::location(&lines),
                probes::TRACK_AREA => record.tracked = probes::tracked(&lines),
                probes::ANAL_ROOM => {
                    // The things seen, by their links when the reply has
                    // them, else by their words.
                    let linked: Vec<(String, String)> = reply
                        .lines
                        .iter()
                        .flat_map(|line| line.objects().cloned().collect::<Vec<_>>())
                        .filter_map(|link| match link.kind {
                            LinkKind::Exist { noun, .. } => Some((link.text, noun)),
                            _ => None,
                        })
                        .collect();
                    if linked.is_empty() {
                        for thing in probes::analyzed_exits(&lines) {
                            ways.extend(way(&thing, objects));
                        }
                    } else {
                        ways.extend(linked);
                    }
                }
                _ => {}
            }
        }
        Ok(ways)
    }

    /// One exit tried from here: the edge logged, and the room arrived in
    /// entered if new. Where the character now stands when it moved.
    async fn step(&mut self, cmd: &str) -> Result<Option<Sid>, Lost> {
        let from = self.here.clone();
        let (mut reply, mut texts, used) = self.moved(cmd).await?;
        texts.extend(reply.texts());
        // A verb that can put the character down, and did not move it: stood
        // up again regardless, since the status is told later than the
        // prompt. One line wasted when already standing.
        // The exit is tried under the command the room listed it by, and
        // the edge records the command that answered (go turned climb).
        if used != cmd {
            self.graph.tried(&from, cmd);
        }
        let cmd = used.as_str();
        if !reply.arrived && texts.is_empty() {
            // No answer at all yet: a slow server, not a move that did
            // nothing. Waited for, up to a point.
            let arrivals = self.listener.state().arrivals;
            let until = std::time::Instant::now() + MOVE_WAIT;
            while self.listener.state().arrivals == arrivals && std::time::Instant::now() < until {
                self.listener.hold(Duration::from_millis(200)).await?;
            }
            reply.arrived = self.listener.state().arrivals != arrivals;
        }
        if !reply.arrived {
            let result = if texts.iter().any(|line| classify(line).is_some()) {
                EdgeResult::Failed
            } else {
                EdgeResult::Stayed
            };
            self.graph.tried(&from, cmd);
            let _ = self.log.write(Body::Edge(EdgeRecord {
                from: from.clone(),
                cmd: cmd.to_owned(),
                to: (result == EdgeResult::Stayed).then(|| from.clone()),
                rt: reply.roundtime,
                dir: is_direction(cmd).then(|| cmd.to_owned()),
                result,
                lines: texts,
            }));
            return Ok(None);
        }
        self.wait_for_room().await?;
        let seen = seen(self.listener.state());
        let via = Via {
            from: from.clone(),
            cmd: cmd.to_owned(),
        };
        let to = match self.graph.identify(&seen, Some(&via)) {
            Some(sid) => {
                self.here.clone_from(&sid);
                self.refresh_exits();
                sid
            }
            None => self.enter(seen, Some(via)).await?,
        };
        self.graph.arrived(&from, cmd, &to);
        let _ = self.log.write(Body::Edge(EdgeRecord {
            from,
            cmd: cmd.to_owned(),
            to: Some(to.clone()),
            rt: reply.roundtime,
            dir: is_direction(cmd).then(|| cmd.to_owned()),
            result: EdgeResult::Arrived,
            lines: texts,
        }));
        self.here.clone_from(&to);
        self.acted_on = self.listener.state().arrivals;
        Ok(Some(to))
    }

    /// `cmd` sent until the game answers it with something other than a
    /// wait, a stand, a hide, a closed door opened once or a slip: the
    /// answer that counts.
    async fn moved(
        &mut self,
        cmd: &str,
    ) -> Result<(hydra_session::ask::Reply, Vec<String>, String), Lost> {
        let mut tries = 0;
        let mut opened = false;
        let mut fell = 0;
        let mut cmd = cmd.to_owned();
        let mut reworded = false;
        // What the tries before the answer said: a closed door's opening.
        let mut before: Vec<String> = Vec::new();
        loop {
            self.recover().await?;
            let sent = self.by_id(&cmd);
            let reply = self
                .listener
                .ask(&sent, Origin::Survey, ANSWER_WAIT)
                .await?;
            if reply.arrived {
                return Ok((reply, before, cmd));
            }
            let texts = reply.texts();
            let feedback = texts.iter().find_map(|line| classify(line));
            tries += 1;
            match feedback {
                Some(MoveFeedback::Wait(seconds)) if tries <= RETRIES => {
                    self.listener
                        .hold(Duration::from_secs(u64::from(seconds).max(1)))
                        .await?;
                }
                Some(MoveFeedback::StillRecovering | MoveFeedback::TypeAhead)
                    if tries <= RETRIES =>
                {
                    self.listener.hold(Duration::from_secs(2)).await?;
                }
                Some(MoveFeedback::Stunned) if tries <= RETRIES => {
                    self.listener.hold(Duration::from_secs(5)).await?;
                }
                Some(MoveFeedback::MustStand) if tries <= RETRIES => {
                    self.listener
                        .ask("stand", Origin::Survey, ANSWER_WAIT)
                        .await?;
                }
                Some(MoveFeedback::MustUnhide) if tries <= RETRIES => {
                    self.listener
                        .ask("unhide", Origin::Survey, ANSWER_WAIT)
                        .await?;
                }
                Some(MoveFeedback::Closed) if !opened => {
                    opened = true;
                    if let Some(noun) = self.by_id(&cmd).strip_prefix("go ") {
                        let open = format!("open {noun}");
                        before.extend(texts);
                        let answer = self
                            .listener
                            .ask(&open, Origin::Survey, ANSWER_WAIT)
                            .await?;
                        before.push(format!(">{open}"));
                        let said = answer.texts();
                        let locked = said
                            .iter()
                            .any(|line| line.contains("locked") || line.contains("won't budge"));
                        before.extend(said);
                        if locked {
                            // Rattled and locked: the go is not sent again.
                            return Ok((reply, before, cmd));
                        }
                    }
                }
                Some(MoveFeedback::FailedRoll { .. }) if fell < 2 => {
                    fell += 1;
                }
                // The game wants the other verb for this thing.
                Some(MoveFeedback::NeedsClimb) if !reworded && cmd.starts_with("go ") => {
                    reworded = true;
                    before.extend(texts);
                    cmd = format!("climb {}", &cmd["go ".len()..]);
                }
                Some(MoveFeedback::NeedsGo) if !reworded && cmd.starts_with("climb ") => {
                    reworded = true;
                    before.extend(texts);
                    cmd = format!("go {}", &cmd["climb ".len()..]);
                }
                Some(_) | None => return Ok((reply, before, cmd)),
            }
        }
    }

    /// The ways out the room shows now that its list lacks: a thing with
    /// a portal noun, in the objects or linked in the description, seen
    /// on a later visit or by a later Hydra than the one that recorded
    /// the room.
    fn refresh_exits(&mut self) {
        let ways: Vec<(String, String)> = things(self.listener.state())
            .into_iter()
            .filter(|(_, noun, _)| probes::is_portal_noun(noun))
            .map(|(text, noun, _)| (text, noun))
            .collect();
        let sid = self.here.clone();
        let commands = probes::go_commands(&ways);
        for (cmd, text) in &commands {
            self.names
                .entry((sid.clone(), cmd.clone()))
                .or_insert_with(|| text.clone());
        }
        self.graph
            .add_exits(&sid, commands.into_iter().map(|(cmd, _)| cmd));
    }

    /// `cmd` as sent: a `go` at a thing of the room by the thing's id
    /// (`go #1234`), the thing found again in the room by its words, since
    /// a noun can name two things and an id names one. As given when the
    /// room does not show the thing now.
    fn by_id(&self, cmd: &str) -> String {
        let Some((verb, rest)) = cmd.split_once(' ') else {
            return cmd.to_owned();
        };
        let Some(text) = self.names.get(&(self.here.clone(), format!("go {rest}"))) else {
            return cmd.to_owned();
        };
        things(self.listener.state())
            .into_iter()
            .find(|(words, _, _)| words == text)
            .map_or_else(|| cmd.to_owned(), |(_, _, id)| format!("{verb} #{id}"))
    }

    /// The model counted an arrival the walk did not act on: the game, or
    /// the player, moved the character. The state says where; the walk
    /// goes on from there, the move recorded as the game's.
    async fn moved_outside_a_step(&mut self) -> Result<bool, Lost> {
        if self.listener.state().arrivals == self.acted_on {
            return Ok(false);
        }
        self.acted_on = self.listener.state().arrivals;
        self.resynced().await
    }

    /// A room that shows no way out at all is given a while for the game
    /// to move the character on by itself. Whether it did.
    async fn waited_for_transit(&mut self) -> Result<bool, Lost> {
        let shows_nothing = self
            .graph
            .room(&self.here)
            .is_some_and(|room| room.exits.is_empty());
        if !shows_nothing {
            return Ok(false);
        }
        let arrivals = self.listener.state().arrivals;
        let until = std::time::Instant::now() + TRANSIT_WAIT;
        while self.listener.state().arrivals == arrivals && std::time::Instant::now() < until {
            self.listener.hold(Duration::from_millis(250)).await?;
        }
        Ok(self.listener.state().arrivals != arrivals)
    }

    /// The player typing a line to the game takes the character over: the
    /// walk sends nothing until the player has been quiet a while, then
    /// finds where it stands and goes on.
    async fn yield_to_player(&mut self) -> Result<(), Lost> {
        if self.listener.player_sent() == self.player_sent {
            return Ok(());
        }
        (self.tell)(Progress::Note(
            "you are moving me; I wait until you stop".to_owned(),
        ));
        loop {
            let before = self.listener.player_sent();
            self.listener.hold(PLAYER_QUIET).await?;
            if self.listener.player_sent() == before {
                break;
            }
        }
        self.player_sent = self.listener.player_sent();
        self.resynced().await?;
        Ok(())
    }

    /// The obvious ways out of a room that shows none: `out`, then the
    /// way back along the direction it was entered by. Whether one moved
    /// the character.
    async fn escaped(&mut self) -> Result<bool, Lost> {
        let back = self
            .graph
            .room(&self.here)
            .and_then(|room| room.via.as_ref())
            .and_then(|via| {
                crate::graph::DIRECTIONS
                    .iter()
                    .find(|(dir, _)| *dir == via.cmd)
                    .map(|(_, back)| (*back).to_owned())
            });
        let usual = ESCAPES.iter().map(|cmd| (*cmd).to_owned());
        for cmd in std::iter::once("out".to_owned()).chain(back).chain(usual) {
            // One tried before that went nowhere is not sent again; one
            // that arrived somewhere is a way out, wherever the graph says
            // it leads from there (a jump's fall goes on by itself).
            let tried = self
                .graph
                .room(&self.here)
                .is_some_and(|room| room.tried.contains(&cmd));
            if tried && !self.graph.leads(&self.here, &cmd) {
                continue;
            }
            if self.step(&cmd).await?.is_some() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Where the character really stands, when that is not where the walk
    /// believes: the room told by the state, known or entered new. Whether
    /// the walk's place changed.
    async fn resynced(&mut self) -> Result<bool, Lost> {
        self.listener.hold(ROOM_WAIT).await?;
        let seen = seen(self.listener.state());
        if seen.title.is_empty() && seen.uid.is_none() {
            return Ok(false);
        }
        let sid = match self.graph.identify(&seen, None) {
            Some(sid) => sid,
            None => self.enter(seen, None).await?,
        };
        if sid == self.here {
            return Ok(false);
        }
        (self.tell)(Progress::Note(format!(
            "standing in {sid}, not {} as believed; going on from here",
            self.here
        )));
        // The game moved the character: an edge with no command, so the
        // graph knows where a jump's fall or a current leads.
        let from = std::mem::replace(&mut self.here, sid.clone());
        self.graph.arrived(&from, "", &sid);
        let _ = self.log.write(Body::Edge(EdgeRecord {
            from,
            cmd: String::new(),
            to: Some(sid),
            rt: None,
            dir: None,
            result: EdgeResult::Arrived,
            lines: Vec::new(),
        }));
        Ok(true)
    }

    /// Until the room's text has come: its description and compass.
    async fn wait_for_room(&mut self) -> Result<(), Lost> {
        let until = std::time::Instant::now() + ROOM_WAIT;
        while std::time::Instant::now() < until {
            let room = &self.listener.state().room;
            if room.title.is_some() && room.description.is_some() && room.exits.is_some() {
                return Ok(());
            }
            self.listener.hold(Duration::from_millis(100)).await?;
        }
        Ok(())
    }

    /// Dead: `healme`, and on. Hurt: a rest where it stands.
    async fn recover(&mut self) -> Result<(), Lost> {
        // Stunned: nothing is sent until it passes.
        let until = std::time::Instant::now() + STUN_WAIT;
        while self.listener.state().status.known().stunned() == Some(true)
            && std::time::Instant::now() < until
        {
            self.listener.hold(Duration::from_millis(500)).await?;
        }
        // Down: stood up before anything else.
        let status = self.listener.state().status.known();
        if status.prone() == Some(true)
            || status.kneeling() == Some(true)
            || status.sitting() == Some(true)
        {
            self.listener
                .ask("stand", Origin::Survey, ANSWER_WAIT)
                .await?;
        }
        if self.listener.state().status.known().dead() == Some(true) {
            (self.tell)(Progress::Died);
            let _ = self.log.write(Body::Event(EventRecord {
                sid: self.here.clone(),
                what: Happening::Died,
            }));
            self.listener
                .ask("healme", Origin::Survey, ANSWER_WAIT)
                .await?;
            let until = std::time::Instant::now() + HEAL_WAIT;
            while self.listener.state().status.known().dead() == Some(true)
                && std::time::Instant::now() < until
            {
                self.listener.hold(Duration::from_secs(1)).await?;
            }
            if self.listener.state().status.known().dead() == Some(true) {
                // Still dead: every move would fail and every exit be
                // forgotten. The run stops where it is, to be resumed alive.
                (self.tell)(Progress::Note(
                    "still dead after a minute: stopped; survey resume goes on once alive"
                        .to_owned(),
                ));
                return Err(Lost::Stopped);
            }
            (self.tell)(Progress::Healed);
            let _ = self.log.write(Body::Event(EventRecord {
                sid: self.here.clone(),
                what: Happening::Healed,
            }));
        }
        if health(self.listener.state()).is_some_and(|percent| percent < REST_BELOW) {
            (self.tell)(Progress::Note("hurt, so resting a while".to_owned()));
            let until = std::time::Instant::now() + REST_MOST;
            while health(self.listener.state()).is_some_and(|percent| percent < RESTED_AT)
                && std::time::Instant::now() < until
            {
                self.listener.hold(Duration::from_secs(5)).await?;
                if self.listener.state().status.known().dead() == Some(true) {
                    break;
                }
            }
        }
        Ok(())
    }
}

/// Every thing the room shows with an id: its objects, and the things
/// linked in its description, where a path out of a dead end is named.
/// Each as its words, its noun and its id, the objects first.
fn things(state: &GameState) -> Vec<(String, String, String)> {
    let mut things: Vec<(String, String, String)> = state
        .room
        .objects
        .iter()
        .map(|object| (object.text.clone(), object.noun.clone(), object.id.clone()))
        .collect();
    for link in state
        .room
        .description
        .iter()
        .flat_map(hydra_protocol::runs::Runs::objects)
    {
        if let LinkKind::Exist { id, noun } = &link.kind
            && !things.iter().any(|(_, _, had)| had == id)
        {
            things.push((link.text.clone(), noun.clone(), id.clone()));
        }
    }
    things
}

/// The room the state tells, as the survey tells rooms apart.
fn seen(state: &GameState) -> Seen {
    let room = &state.room;
    Seen {
        uid: room.id.clone(),
        title: room.title.as_deref().map(title_only).unwrap_or_default(),
        desc: room
            .component("room desc")
            .map(hydra_protocol_plain)
            .or_else(|| room.description.as_ref().map(hydra_protocol_plain))
            .unwrap_or_default(),
        compass: room.exits.clone().unwrap_or_default(),
    }
}

/// `title` without the ` - 12345` a player showing room numbers has on
/// it: the number is the uid's to say.
fn title_only(title: &str) -> String {
    match title.rsplit_once(" - ") {
        Some((name, number))
            if !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()) =>
        {
            name.to_owned()
        }
        _ => title.to_owned(),
    }
}

/// Health as a percentage, when the game has said.
fn health(state: &GameState) -> Option<u32> {
    state.health().map(|vital| vital.percent)
}

/// Runs as plain text, trimmed.
fn hydra_protocol_plain(runs: &hydra_protocol::runs::Runs) -> String {
    runs.plain().trim().to_owned()
}

/// A thing named as a way out, with its noun: the room object whose words
/// it holds, else the words as given with their last word for the noun.
fn way(thing: &str, objects: &[(String, String)]) -> Option<(String, String)> {
    objects
        .iter()
        .find(|(text, _)| !text.is_empty() && thing.contains(text.as_str()))
        .cloned()
        .or_else(|| probes::noun_of(thing, &borrowed(objects)).map(|noun| (thing.to_owned(), noun)))
}

/// Objects as `noun_of` takes them.
fn borrowed(objects: &[(String, String)]) -> Vec<(&str, &str)> {
    objects
        .iter()
        .map(|(text, noun)| (text.as_str(), noun.as_str()))
        .collect()
}
