//! The highlights one character has, ready to look at a line: each one's
//! pattern built once, in one order, and one way of painting.
//!
//! **One order.** Highlights are taken by category, then by name, so the
//! same file paints the same line the same way every time, never by the
//! order of a map. Where two paint the same
//! letters, the first in that order keeps them; and the words a highlight
//! found keep their paint over a highlight of the whole line, so a name is
//! still a name in a line coloured as a channel's.
//!
//! **What a hidden line still does.** A line one highlight hides is still
//! looked at by the rest: its sound, banner and notification still come
//! ("hide this, but tell me"). Hiding first would leave a hidden line
//! unable ever to call.
//!
//! **Plain words in one search.** A highlight of plain words -- Words, `|`
//! between several, or a pattern that is only words -- has no pattern of
//! its own: every such highlight's words are found in one search of the
//! line (Aho-Corasick), one for words whose capitals count and one for
//! those whose do not. A word is held in a few bytes there, where a
//! pattern of its own is tens of kilobytes. Each highlight then takes its
//! words' finds as its own pattern would have: leftmost first, the first
//! of its words at the same place, none overlapping. One that substitutes,
//! sends or times keeps a pattern, for its groups; so does one whose
//! capitals do not count and whose words are not all ASCII, since the one
//! search folds capitals only in ASCII.

use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use aho_corasick::{AhoCorasick, AhoCorasickBuilder, MatchKind};
use regex::{Regex, RegexBuilder};

use hydra_model::state::custom_timers::List;

use super::file::{HighlightFile, Rule};
use crate::run::StyledRun;
use crate::theme::{hex, parse_hex};

/// How long a highlight waits before it calls again, unless it says.
const COOLDOWN: Duration = Duration::from_secs(3);

/// How long a condition alone must not hold before it acts again, unless
/// it says.
const REARM: Duration = Duration::from_secs(3);

/// A pattern's most compiled size: a pasted wall of text is refused, not
/// built.
const SIZE_LIMIT: usize = 1 << 20;

/// How a highlight finds what it looks for.
#[derive(Debug)]
enum Find {
    /// Its own pattern.
    Pattern(Regex),
    /// Plain words, in the order written, found by its set's one search
    /// (`Pool`).
    Words {
        words: Vec<Word>,
        case_sensitive: bool,
    },
}

/// A plain word a highlight looks for, and whether it must stand alone at
/// its start and at its end.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Word {
    text: String,
    before: bool,
    after: bool,
}

impl Word {
    /// `text`, standing alone where its own edge is a letter, digit or `_`
    /// when `whole`.
    fn new(text: &str, whole: bool) -> Self {
        Self {
            text: text.to_owned(),
            before: whole && text.chars().next().is_some_and(word),
            after: whole && text.chars().next_back().is_some_and(word),
        }
    }

    /// It as a pattern: written as it is, `\b` where it stands alone.
    fn pattern(&self) -> String {
        let mut body = regex::escape(&self.text);
        if self.before {
            body.insert_str(0, r"\b");
        }
        if self.after {
            body.push_str(r"\b");
        }
        body
    }
}

/// Whether the words at `found` in `text` stand alone at their start when
/// `before`, and at their end when `after`: no letter, digit or `_` beside
/// them there, as `\b` reads an edge that is one.
fn stands(text: &str, found: &Range<usize>, before: bool, after: bool) -> bool {
    let alone = |beside: Option<char>| !beside.is_some_and(word);
    (!before || alone(text[..found.start].chars().next_back()))
        && (!after || alone(text[found.end..].chars().next()))
}

/// The plain words of every highlight of a set whose capitals count, or of
/// every one whose do not, in one search; and whose each word is.
#[derive(Debug)]
struct Pool {
    search: AhoCorasick,
    owners: Vec<Owner>,
}

/// Which highlight of the set a word of a pool is, which of its words, and
/// where it must stand alone.
#[derive(Clone, Copy, Debug)]
struct Owner {
    built: usize,
    word: usize,
    before: bool,
    after: bool,
}

/// A plain word found in a line, standing alone as it must: whose, which of
/// its words, and where.
#[derive(Clone, Debug)]
struct Hit {
    built: usize,
    word: usize,
    found: Range<usize>,
}

/// One highlight, built.
#[derive(Debug)]
struct Built {
    name: String,
    find: Find,
    color: Option<String>,
    background: Option<String>,
    line: bool,
    squelch: bool,
    sound: Option<String>,
    /// How loud the sound plays, a percent; `None`, as loud as the window.
    volume: Option<u8>,
    alert: Option<super::Say>,
    notify: Option<super::Say>,
    push: Option<super::Say>,
    speak: Option<super::Say>,
    rumble: Option<String>,
    /// The picture it places after the line it found.
    picture: Option<String>,
    cooldown: Duration,
    timer: Option<Timer>,
    /// What the words found are written as instead.
    substitute: Option<String>,
    flag: Option<super::Mark>,
    status: Option<super::Mark>,
    /// The commands it sends, as written, each a command; none while an
    /// imported one waits to be approved.
    send: Vec<String>,
    /// What must hold for it to act.
    when: Option<crate::condition::Condition>,
    /// It is a condition alone: no words, acting as `when` comes to hold.
    alone: bool,
    /// How long a condition alone must not hold before it acts again.
    rearm: Duration,
    /// The stream whose lines alone it looks at, in lower case.
    stream: Option<String>,
}

/// A built highlight's timer: its name, its default duration, the group
/// whose number says how long instead and what that number is multiplied
/// by, and its down message.
#[derive(Debug)]
struct Timer {
    name: String,
    seconds: u32,
    caught: Option<(usize, u32)>,
    down: Option<Regex>,
    list: List,
}

/// A timer of the player's own a highlight starts or ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timing {
    /// The timer's name.
    pub name: String,
    /// How many seconds it runs; `None` clears it.
    pub seconds: Option<u32>,
    /// The list it shows in.
    pub list: List,
}

/// What a highlight that found something calls for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fired {
    /// The highlight's name.
    pub name: String,
    /// The sound it plays.
    pub sound: Option<String>,
    /// How loud, a percent of the window's volume; `None`, as loud.
    pub volume: Option<u8>,
    /// The banner it raises.
    pub alert: Option<String>,
    /// The notification it shows.
    pub notify: Option<String>,
    /// The banner it puts on each phone paired for push.
    pub push: Option<String>,
    /// The words it speaks aloud.
    pub speak: Option<String>,
    /// The controller's rumble it plays, by its pattern's name.
    pub rumble: Option<String>,
    /// The picture it places in the story, after the line it found: where
    /// from, as a script's `src` is.
    pub picture: Option<String>,
    /// How long before it calls again.
    pub cooldown: Duration,
    /// The timer it starts or clears.
    pub timer: Option<Timing>,
    /// The flag it sets or clears.
    pub flag: Option<super::Mark>,
    /// The custom status it lights or puts out.
    pub status: Option<super::Mark>,
    /// The game commands it sends, its groups filled.
    pub send: Vec<String>,
}

/// What the highlights made of one line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    /// The line, painted.
    pub runs: Vec<StyledRun>,
    /// A highlight hides it.
    pub squelched: bool,
    /// Each highlight that found something and calls for attention.
    pub fired: Vec<Fired>,
}

/// Every highlight of a file that is switched on, built once, in the one
/// order: shared by every character's [`Matcher`], so a highlight several
/// characters have is held once, not once for each.
#[derive(Debug, Default)]
pub struct Compiled {
    /// Each highlight built, and the characters it names; none, everyone's.
    built: Vec<(Built, Vec<String>)>,
    /// The plain words of every highlight that has them, one search for
    /// those whose capitals count and one for those whose do not.
    pools: Vec<Pool>,
}

impl Compiled {
    /// The highlights of `file` that are switched on, built; and why each
    /// that could not be, by name.
    #[must_use]
    pub fn new(file: &HighlightFile) -> (Self, Vec<String>) {
        compile(file, |_| true, true)
    }

    /// Every plain word of these highlights in `text`, standing alone as it
    /// must, overlapping as they come: by highlight, then where, then which
    /// of its words.
    fn hits(&self, text: &str) -> Vec<Hit> {
        let mut hits = Vec::new();
        for pool in &self.pools {
            for found in pool.search.find_overlapping_iter(text) {
                let owner = pool.owners[found.pattern().as_usize()];
                if stands(text, &found.range(), owner.before, owner.after) {
                    hits.push(Hit {
                        built: owner.built,
                        word: owner.word,
                        found: found.range(),
                    });
                }
            }
        }
        hits.sort_unstable_by_key(|hit| (hit.built, hit.found.start, hit.word));
        hits
    }

    /// The highlights of these that are `character`'s (`GAME:Name`).
    #[must_use]
    pub fn matcher(self: &Arc<Self>, character: &str) -> Matcher {
        let mine = (0..self.built.len())
            .filter(|&i| whose(&self.built[i].1, character))
            .collect();
        Matcher {
            compiled: Arc::clone(self),
            mine,
        }
    }
}

/// The highlights of `file` that are switched on and `keep` keeps, built
/// in the one order, their plain words in one search when `pool`; and why
/// each that could not be, by name.
fn compile(
    file: &HighlightFile,
    keep: impl Fn(&Rule) -> bool,
    pool: bool,
) -> (Compiled, Vec<String>) {
    let mut rules: Vec<(&String, &Rule)> = file
        .rules
        .iter()
        .filter(|(_, rule)| !rule.off && file.category_on(&rule.category))
        .filter(|(_, rule)| keep(rule))
        .collect();
    rules.sort_by(|a, b| (&a.1.category, a.0).cmp(&(&b.1.category, b.0)));
    let mut problems = Vec::new();
    let mut built: Vec<(Built, Vec<String>)> = rules
        .into_iter()
        .filter_map(|(name, rule)| match build(name, rule, pool) {
            Ok(built) => Some((built, rule.characters.clone())),
            Err(why) => {
                problems.push(format!("{name}: {why}"));
                None
            }
        })
        .collect();
    let pools = pools(&mut built, &mut problems);
    (Compiled { built, pools }, problems)
}

/// The plain words of every highlight of `built` that has them, in one
/// search for those whose capitals count and one for those whose do not.
/// A search too large to make leaves its highlights each a pattern of its
/// own, and says so in `problems` if even that cannot be made.
fn pools(built: &mut [(Built, Vec<String>)], problems: &mut Vec<String>) -> Vec<Pool> {
    let mut pools = Vec::new();
    for case_sensitive in [true, false] {
        let mut words = Vec::new();
        let mut owners = Vec::new();
        for (index, (built, _)) in built.iter().enumerate() {
            let Find::Words {
                words: own,
                case_sensitive: counts,
            } = &built.find
            else {
                continue;
            };
            if *counts != case_sensitive {
                continue;
            }
            for (at, word) in own.iter().enumerate() {
                words.push(word.text.clone());
                owners.push(Owner {
                    built: index,
                    word: at,
                    before: word.before,
                    after: word.after,
                });
            }
        }
        if words.is_empty() {
            continue;
        }
        let search = AhoCorasickBuilder::new()
            .match_kind(MatchKind::Standard)
            .ascii_case_insensitive(!case_sensitive)
            .build(&words);
        match search {
            Ok(search) => pools.push(Pool { search, owners }),
            Err(_) => {
                for owner in owners.iter().filter(|owner| owner.word == 0) {
                    let (built, _) = &mut built[owner.built];
                    if let Find::Words {
                        words,
                        case_sensitive,
                    } = &built.find
                    {
                        match words_regex(words, *case_sensitive) {
                            Ok(pattern) => built.find = Find::Pattern(pattern),
                            Err(why) => problems.push(format!("{}: {why}", built.name)),
                        }
                    }
                }
            }
        }
    }
    pools
}

/// `words` as one pattern of their own, capitals counting or not.
fn words_regex(words: &[Word], case_sensitive: bool) -> Result<Regex, String> {
    let body = words
        .iter()
        .map(Word::pattern)
        .collect::<Vec<_>>()
        .join("|");
    RegexBuilder::new(&body)
        .case_insensitive(!case_sensitive)
        .size_limit(SIZE_LIMIT)
        .build()
        .map_err(|why| format!("its words do not read as a pattern: {why}"))
}

/// The highlights of one character: its own of those built.
#[derive(Debug, Default)]
pub struct Matcher {
    compiled: Arc<Compiled>,
    /// Which of them are this character's, in their order.
    mine: Vec<usize>,
}

impl Matcher {
    /// The highlights of `file` that are `character`'s (`GAME:Name`) and
    /// switched on, built for it alone; and why each that could not be, by
    /// name.
    #[must_use]
    pub fn new(file: &HighlightFile, character: &str) -> (Self, Vec<String>) {
        Self::built_for(file, character, true)
    }

    /// As [`Self::new`], every highlight a pattern of its own: what the
    /// one search of plain words is held to.
    #[cfg(test)]
    fn unpooled(file: &HighlightFile, character: &str) -> (Self, Vec<String>) {
        Self::built_for(file, character, false)
    }

    fn built_for(file: &HighlightFile, character: &str, pool: bool) -> (Self, Vec<String>) {
        let (compiled, problems) = compile(file, |rule| whose(&rule.characters, character), pool);
        let mine = (0..compiled.built.len()).collect();
        let compiled = Arc::new(compiled);
        (Self { compiled, mine }, problems)
    }

    /// Each of this character's highlights, in order.
    fn built(&self) -> impl Iterator<Item = &Built> {
        self.mine.iter().map(|&i| &self.compiled.built[i].0)
    }

    /// Why each highlight of `file` that is switched on cannot be built,
    /// whosever it is: what a reload of the file says.
    #[must_use]
    pub fn check(file: &HighlightFile) -> Vec<String> {
        file.rules
            .iter()
            .filter(|(_, rule)| !rule.off)
            .filter_map(|(name, rule)| {
                build(name, rule, true)
                    .err()
                    .map(|why| format!("{name}: {why}"))
            })
            .collect()
    }

    /// Why `rule`, named `name`, cannot be built, if it cannot.
    ///
    /// # Errors
    ///
    /// Why.
    pub fn check_rule(name: &str, rule: &Rule) -> Result<(), String> {
        build(name, rule, true).map(|_| ())
    }

    /// Whether it has no highlights.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.mine.is_empty()
    }

    /// What the highlights make of the line `runs`, none with a condition
    /// acting: what [`Self::respond_in`] makes of it with no world.
    #[must_use]
    pub fn respond(&self, runs: &[StyledRun]) -> Response {
        self.respond_in(runs, None)
    }

    /// The conditions alone, each by name with whether it holds in `world`,
    /// and how long it must not hold before it acts again.
    pub fn conditions<'a>(
        &'a self,
        world: &'a crate::condition::World<'a>,
    ) -> impl Iterator<Item = (&'a str, bool, Duration)> + 'a {
        self.built().filter(|built| built.alone).map(move |built| {
            let holds = built.when.as_ref().is_some_and(|when| when.holds(world));
            (built.name.as_str(), holds, built.rearm)
        })
    }

    /// What the condition alone `name` calls for as it comes to hold.
    #[must_use]
    pub fn fired_alone(&self, name: &str) -> Option<Fired> {
        let built = self
            .built()
            .find(|built| built.alone && built.name == name)?;
        Some(Fired {
            name: built.name.clone(),
            sound: built.sound.clone(),
            volume: built.volume,
            alert: built.alert.as_ref().and_then(|say| say.of(&built.name)),
            notify: built.notify.as_ref().and_then(|say| say.of(&built.name)),
            push: built.push.as_ref().and_then(|say| say.of(&built.name)),
            speak: built.speak.as_ref().and_then(|say| say.of(&built.name)),
            rumble: built.rumble.clone(),
            picture: built.picture.clone(),
            cooldown: built.cooldown,
            timer: built.timing(""),
            flag: built.flag.clone(),
            status: built.status.clone(),
            send: built.send.clone(),
        })
    }

    /// What the highlights make of the line `runs`, the character as
    /// `world` has it: a highlight whose `when` does not hold there, or
    /// with no world, leaves the line as it is.
    #[must_use]
    pub fn respond_in(
        &self,
        runs: &[StyledRun],
        world: Option<&crate::condition::World<'_>>,
    ) -> Response {
        self.respond_where(runs, world, None)
    }

    /// Whether any of its highlights looks at the lines of `stream` alone,
    /// as they reach it.
    #[must_use]
    pub fn has_stream(&self, stream: &str) -> bool {
        let stream = stream.to_lowercase();
        self.built()
            .any(|built| built.stream.as_deref() == Some(stream.as_str()))
    }

    /// What the highlights that look at `stream` alone make of the line
    /// `runs` as it reaches it, the character as `world` has it.
    #[must_use]
    pub fn respond_streamed(
        &self,
        stream: &str,
        runs: &[StyledRun],
        world: Option<&crate::condition::World<'_>>,
    ) -> Response {
        let stream = stream.to_lowercase();
        self.respond_where(runs, world, Some(&stream))
    }

    /// What the highlights of `stream` make of `runs`: those of no stream
    /// when it is `None`.
    fn respond_where(
        &self,
        runs: &[StyledRun],
        world: Option<&crate::condition::World<'_>>,
        stream: Option<&str>,
    ) -> Response {
        let text: String = runs.iter().map(|run| run.text.as_str()).collect();
        let mut color: Vec<Option<&str>> = vec![None; text.len()];
        let mut background: Vec<Option<&str>> = vec![None; text.len()];
        let mut squelched = false;
        let mut fired = Vec::new();
        let mut whole_lines = Vec::new();
        let mut edits: Vec<(Range<usize>, String)> = Vec::new();
        let hits = self.compiled.hits(&text);
        for &index in &self.mine {
            let built = &self.compiled.built[index].0;
            // One of a stream's looks at a line as it reaches the stream.
            if built.stream.as_deref() != stream {
                continue;
            }
            // A timer's down message ends it: its own call, apart from what
            // the up message calls for.
            if let Some(down) = built.down_fired(&text) {
                fired.push(down);
            }
            if built.alone {
                continue;
            }
            if let Some(when) = &built.when
                && !world.is_some_and(|world| when.holds(world))
            {
                continue;
            }
            let found = built.found(index, &text, &hits);
            if found.is_empty() {
                continue;
            }
            squelched |= built.squelch;
            built.substitutions(&text, &mut edits);
            if built.line {
                whole_lines.push(built);
            } else {
                for found in found {
                    paint(&mut color, found.clone(), built.color.as_deref());
                    paint(&mut background, found, built.background.as_deref());
                }
            }
            let calls = Fired {
                name: built.name.clone(),
                sound: built.sound.clone(),
                volume: built.volume,
                alert: built.alert.as_ref().and_then(|say| say.of(&text)),
                notify: built.notify.as_ref().and_then(|say| say.of(&text)),
                push: built.push.as_ref().and_then(|say| say.of(&text)),
                speak: built.speak.as_ref().and_then(|say| say.of(&text)),
                rumble: built.rumble.clone(),
                picture: built.picture.clone(),
                cooldown: built.cooldown,
                timer: built.timing(&text),
                flag: built.flag.clone(),
                status: built.status.clone(),
                send: built.sends(&text),
            };
            if calls.sound.is_some()
                || calls.alert.is_some()
                || calls.notify.is_some()
                || calls.push.is_some()
                || calls.speak.is_some()
                || calls.rumble.is_some()
                || calls.picture.is_some()
                || calls.timer.is_some()
                || calls.flag.is_some()
                || calls.status.is_some()
                || !calls.send.is_empty()
            {
                fired.push(calls);
            }
        }
        for built in whole_lines {
            paint(&mut color, 0..text.len(), built.color.as_deref());
            paint(&mut background, 0..text.len(), built.background.as_deref());
        }
        let runs = if color.iter().chain(&background).any(Option::is_some) {
            painted(runs, &color, &background)
        } else {
            runs.to_vec()
        };
        let runs = if edits.is_empty() {
            runs
        } else {
            edits.sort_by_key(|(range, _)| range.start);
            substituted(runs, &edits)
        };
        Response {
            runs,
            squelched,
            fired,
        }
    }
}

/// Whether a highlight naming `characters` is `character`'s (`GAME:Name`):
/// it names none, or names it, by name or whole.
fn whose(characters: &[String], character: &str) -> bool {
    let name = character
        .split_once(':')
        .map_or(character, |(_, name)| name);
    characters.is_empty()
        || characters.iter().any(|named| {
            let named = named.trim();
            named.eq_ignore_ascii_case(name) || named.eq_ignore_ascii_case(character)
        })
}

impl Built {
    /// What a timer's down message found in `text` calls for: its timer
    /// ended.
    fn down_fired(&self, text: &str) -> Option<Fired> {
        let timer = self.timer.as_ref()?;
        if !timer.down.as_ref()?.is_match(text) {
            return None;
        }
        Some(Fired {
            name: format!("{} (down)", self.name),
            sound: None,
            volume: None,
            alert: None,
            notify: None,
            push: None,
            speak: None,
            rumble: None,
            picture: None,
            cooldown: self.cooldown,
            flag: None,
            status: None,
            send: Vec::new(),
            timer: Some(Timing {
                name: timer.name.clone(),
                seconds: None,
                list: timer.list,
            }),
        })
    }

    /// Its own pattern, when it has one: one of plain words has none.
    fn pattern(&self) -> Option<&Regex> {
        match &self.find {
            Find::Pattern(pattern) => Some(pattern),
            Find::Words { .. } => None,
        }
    }

    /// Where it finds what it looks for in `text`, leftmost first, none
    /// overlapping: its pattern's finds; or, of plain words, its own of
    /// `hits` (it is the set's highlight `index`) taken as its pattern
    /// would have taken them -- the first of its words where two start
    /// together, and the next only after the last ends.
    fn found(&self, index: usize, text: &str, hits: &[Hit]) -> Vec<Range<usize>> {
        match &self.find {
            Find::Pattern(pattern) => pattern
                .find_iter(text)
                .filter(|found| !found.is_empty())
                .map(|found| found.range())
                .collect(),
            Find::Words { .. } => {
                let from = hits.partition_point(|hit| hit.built < index);
                let mut found: Vec<Range<usize>> = Vec::new();
                for hit in hits[from..].iter().take_while(|hit| hit.built == index) {
                    if found.last().is_none_or(|last| hit.found.start >= last.end) {
                        found.push(hit.found.clone());
                    }
                }
                found
            }
        }
    }

    /// Its commands, filled from its first find in `text`.
    fn sends(&self, text: &str) -> Vec<String> {
        if self.send.is_empty() {
            return Vec::new();
        }
        let caught = self.pattern().and_then(|pattern| pattern.captures(text));
        self.send
            .iter()
            .map(|command| {
                let Some(caught) = &caught else {
                    return command.clone();
                };
                let mut filled = String::new();
                caught.expand(command, &mut filled);
                // A group's words stay on the command's own line.
                filled.replace(['\r', '\n'], " ")
            })
            .collect()
    }

    /// Its substitute's words for each of its finds in `text`, added to
    /// `edits`; one over an earlier highlight's left.
    fn substitutions(&self, text: &str, edits: &mut Vec<(Range<usize>, String)>) {
        let (Some(substitute), Some(pattern)) = (&self.substitute, self.pattern()) else {
            return;
        };
        for caught in pattern.captures_iter(text) {
            let Some(whole) = caught.get(0).filter(|whole| !whole.is_empty()) else {
                continue;
            };
            if edits
                .iter()
                .any(|(range, _)| range.start < whole.end() && whole.start() < range.end)
            {
                continue;
            }
            let mut written = String::new();
            caught.expand(substitute, &mut written);
            edits.push((whole.range(), written));
        }
    }
}

/// A condition alone's checks: no line to paint, hide or rewrite, and
/// something to do.
fn alone_does(rule: &Rule) -> Result<(), String> {
    if rule.squelch
        || rule.line
        || rule.color.is_some()
        || rule.background.is_some()
        || rule.substitute.is_some()
    {
        return Err("is a condition alone, with no line to colour, hide or rewrite".to_owned());
    }
    let acts = rule.sound.is_some()
        || rule.speak.is_some()
        || rule.alert.is_some()
        || rule.notify.is_some()
        || rule.push.is_some()
        || rule.rumble.is_some()
        || rule.picture.is_some()
        || rule.timer.is_some()
        || rule.flag.is_some()
        || rule.status.is_some()
        || rule.send.is_some();
    if rule.send.as_deref().is_some_and(|send| send.contains('$')) {
        return Err("is a condition alone, with no words for its send's $ to name".to_owned());
    }
    if acts {
        Ok(())
    } else {
        Err("is a condition alone that does nothing: give it a banner, sound, notification, rumble, picture or timer".to_owned())
    }
}

/// `rule`'s send, each command apart: refused when one is Hydra's or Lich's,
/// is chosen by a group, or names a group the pattern has not. Held back,
/// none, while one an import brought is not the send approved.
fn sends(rule: &Rule, groups: usize) -> Result<Vec<String>, String> {
    let Some(written) = rule.send.as_deref() else {
        return Ok(Vec::new());
    };
    let commands: Vec<String> = written
        .split(['\r', '\n'])
        .map(str::trim)
        .filter(|command| !command.is_empty())
        .map(str::to_owned)
        .collect();
    if commands.is_empty() {
        return Err("its send has no command".to_owned());
    }
    for command in &commands {
        if command.starts_with(['.', ';', ',']) {
            return Err(format!(
                "its send `{command}` is not a game command: Hydra's and Lich's are never sent"
            ));
        }
        let verb = command.split_whitespace().next().unwrap_or_default();
        if verb.contains('$') {
            return Err(format!(
                "its send `{command}` lets the game's words choose the command: a group may fill its words, not its first"
            ));
        }
        if let Some(group) = named_groups(command).find(|group| *group > groups) {
            return Err(format!(
                "its send names group ${group}, and its pattern has {groups}"
            ));
        }
    }
    if rule.origin.is_some() && rule.approved.as_deref() != Some(written) {
        return Ok(Vec::new());
    }
    Ok(commands)
}

/// The group numbers `written` names: `$1`, `${2}`.
fn named_groups(written: &str) -> impl Iterator<Item = usize> + '_ {
    written.match_indices('$').filter_map(|(at, _)| {
        let after = written[at + 1..].trim_start_matches('{');
        let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
        digits.parse::<usize>().ok()
    })
}

/// A flag or status, `what`, as written; refused with no name.
fn mark(written: Option<&super::Mark>, what: &str) -> Result<Option<super::Mark>, String> {
    match written {
        Some(mark) if mark.name().is_empty() => Err(format!("its {what} has no name")),
        other => Ok(other.cloned()),
    }
}

/// A number of seconds written for `what`, at most a day; `default` for
/// none.
fn seconds(written: Option<f64>, what: &str, default: Duration) -> Result<Duration, String> {
    match written {
        Some(seconds) if seconds.is_finite() && seconds >= 0.0 => {
            Ok(Duration::from_secs_f64(seconds.min(86_400.0)))
        }
        Some(seconds) => Err(format!("its {what} {seconds} is not a number of seconds")),
        None => Ok(default),
    }
}

/// The words a Words highlight looks for: several with `|` between them,
/// each trimmed; one alone, as written. Each stands alone when `whole`.
fn words_of(text: &str, whole: bool) -> Vec<Word> {
    if text.contains('|') {
        text.split('|')
            .map(str::trim)
            .filter(|words| !words.is_empty())
            .map(|words| Word::new(words, whole))
            .collect()
    } else {
        vec![Word::new(text, whole)]
    }
}

/// The words `pattern` is, when it is nothing else: words with `|` between
/// them, each with `\b` or nothing at either edge, or the same in a group
/// with `\b` round it. A `\b` at an edge that is not a letter, digit or `_`
/// means more than standing alone, so such a pattern is left a pattern.
fn plain_words(pattern: &str) -> Option<Vec<Word>> {
    use regex_syntax::ast::{Assertion, AssertionKind, Ast, Group, GroupKind};

    let boundary = |assertion: &Assertion| assertion.kind == AssertionKind::WordBoundary;
    let plain = |group: &Group| matches!(&group.kind, GroupKind::NonCapturing(flags) if flags.items.is_empty());
    let ast = regex_syntax::ast::parse::Parser::new()
        .parse(pattern)
        .ok()?;
    let (around, inner) = match &ast {
        Ast::Concat(concat) => match concat.asts.as_slice() {
            [
                Ast::Assertion(start),
                Ast::Group(group),
                Ast::Assertion(end),
            ] if boundary(start) && boundary(end) && plain(group) => (true, &*group.ast),
            _ => (false, &ast),
        },
        Ast::Group(group) if plain(group) => (false, &*group.ast),
        _ => (false, &ast),
    };
    let alternatives = match inner {
        Ast::Alternation(alternation) => alternation.asts.as_slice(),
        one => std::slice::from_ref(one),
    };
    alternatives
        .iter()
        .map(|alternative| {
            let pieces = match alternative {
                Ast::Concat(concat) => concat.asts.as_slice(),
                one => std::slice::from_ref(one),
            };
            let (before, pieces) = match pieces {
                [Ast::Assertion(start), rest @ ..] if boundary(start) => (true, rest),
                all => (false, all),
            };
            let (after, pieces) = match pieces {
                [rest @ .., Ast::Assertion(end)] if boundary(end) => (true, rest),
                all => (false, all),
            };
            let text: String = pieces
                .iter()
                .map(|piece| match piece {
                    Ast::Literal(literal) => Some(literal.c),
                    _ => None,
                })
                .collect::<Option<_>>()?;
            let (before, after) = (before || around, after || around);
            let first = text.chars().next()?;
            let last = text.chars().next_back()?;
            if (before && !word(first)) || (after && !word(last)) {
                return None;
            }
            Some(Word {
                text,
                before,
                after,
            })
        })
        .collect()
}

/// What `rule` looks for as one regular expression, capitals counting as
/// it says: its words, each standing alone where it says, or its own
/// pattern. `None` when it looks for nothing.
pub(crate) fn pattern_of(rule: &Rule) -> Option<String> {
    let body = match (&rule.text, &rule.regex) {
        (Some(text), None) if !text.trim().is_empty() => {
            let words = words_of(text, rule.whole_word);
            if words.is_empty() {
                return None;
            }
            words
                .iter()
                .map(Word::pattern)
                .collect::<Vec<_>>()
                .join("|")
        }
        (None, Some(pattern)) if !pattern.is_empty() => pattern.clone(),
        _ => return None,
    };
    Some(if rule.case_sensitive {
        body
    } else {
        format!("(?i){body}")
    })
}

/// How `rule` finds what it looks for: its plain words, if it is only that
/// and does nothing that needs a pattern's groups, left to its set's one
/// search when `pool`; else a pattern of its own. Or why it cannot.
fn finding(rule: &Rule, pool: bool) -> Result<Find, String> {
    let words = match (&rule.text, &rule.regex) {
        (Some(text), None) if !text.trim().is_empty() => {
            let words = words_of(text, rule.whole_word);
            if words.is_empty() {
                return Err(format!("its words `{text}` are only `|`"));
            }
            Some(words)
        }
        (None, Some(pattern)) if !pattern.is_empty() => plain_words(pattern),
        _ => None,
    };
    let body = match (&rule.text, &rule.regex) {
        (Some(_), None) if words.is_some() => words
            .iter()
            .flatten()
            .map(Word::pattern)
            .collect::<Vec<_>>()
            .join("|"),
        (None, Some(pattern)) if !pattern.is_empty() => pattern.clone(),
        (Some(_), Some(_)) => return Err("says both text and regex: say one".to_owned()),
        // No words, in a stream: every line there.
        _ if stream_of(rule).is_some() => r"(?s).+".to_owned(),
        // No words: a condition alone, whose pattern finds nothing.
        _ if rule.when.is_some() => r"[^\s\S]".to_owned(),
        _ => return Err("says no text to look for, and no condition".to_owned()),
    };
    // The one search folds capitals in ASCII alone.
    let pooled = words.filter(|words| {
        pool && rule.substitute.is_none()
            && rule.send.is_none()
            && rule.timer.is_none()
            && (rule.case_sensitive || words.iter().all(|word| word.text.is_ascii()))
    });
    Ok(match pooled {
        Some(words) => Find::Words {
            words,
            case_sensitive: rule.case_sensitive,
        },
        None => Find::Pattern(
            RegexBuilder::new(&body)
                .case_insensitive(!rule.case_sensitive)
                .size_limit(SIZE_LIMIT)
                .build()
                .map_err(|why| format!("its pattern does not read: {why}"))?,
        ),
    })
}

/// Whether `rule` finds something in `line`, and what its pattern's groups
/// caught where it first does, `$1` first, `None` for a group that caught
/// nothing; `None` when it finds nothing. A trigger's words catch no
/// groups.
///
/// # Errors
///
/// Why it cannot look: its pattern does not read, or it has nothing to
/// look for.
pub fn caught(rule: &Rule, line: &str) -> Result<Option<Vec<Option<String>>>, String> {
    let pattern = match finding(rule, false)? {
        Find::Pattern(pattern) => pattern,
        // Not built so: words are left to the one search only when pooled.
        Find::Words { .. } => return Ok(None),
    };
    Ok(pattern.captures(line).map(|groups| {
        groups
            .iter()
            .skip(1)
            .map(|group| group.map(|found| found.as_str().to_owned()))
            .collect()
    }))
}

/// `rule`, named `name`, built, its plain words left to its set's one
/// search when `pool`; or why it cannot be.
fn build(name: &str, rule: &Rule, pool: bool) -> Result<Built, String> {
    let find = finding(rule, pool)?;
    let alone = rule
        .text
        .as_deref()
        .is_none_or(|text| text.trim().is_empty())
        && rule.regex.as_deref().is_none_or(str::is_empty)
        && stream_of(rule).is_none();
    if alone {
        alone_does(rule)?;
    }
    let rearm = seconds(rule.rearm, "rearm", REARM)?;
    let groups = match &find {
        Find::Pattern(pattern) => pattern.captures_len() - 1,
        Find::Words { .. } => 0,
    };
    let colour = |written: &Option<String>, what: &str| -> Result<Option<String>, String> {
        written
            .as_deref()
            .map(|written| {
                parse_hex(written)
                    .map(hex)
                    .ok_or_else(|| format!("its {what} `{written}` is not #rrggbb"))
            })
            .transpose()
    };
    let sound = match rule.sound.as_deref().map(str::trim) {
        Some(sound) if !sound.is_empty() => {
            if let Some(why) = super::sound::refused(sound) {
                return Err(format!("its sound `{sound}` {why}"));
            }
            Some(sound.to_owned())
        }
        _ => None,
    };
    if let Some(volume) = rule.volume
        && volume > 100
    {
        return Err(format!("its volume {volume} is over 100 percent"));
    }
    let cooldown = seconds(rule.cooldown, "cooldown", COOLDOWN)?;
    let timer = timer(rule, groups)?;
    let substitute = substitute(rule, groups)?;
    let send = sends(rule, groups)?;
    Ok(Built {
        name: name.to_owned(),
        find,
        color: colour(&rule.color, "colour")?,
        background: colour(&rule.background, "background")?,
        line: rule.line,
        squelch: rule.squelch,
        sound,
        volume: rule.volume,
        alert: rule.alert.clone(),
        notify: rule.notify.clone(),
        push: rule.push.clone(),
        speak: rule.speak.clone(),
        rumble: rule
            .rumble
            .as_deref()
            .map(str::trim)
            .filter(|rumble| !rumble.is_empty() && *rumble != "off")
            .map(str::to_owned),
        picture: rule
            .picture
            .as_deref()
            .map(str::trim)
            .filter(|picture| !picture.is_empty())
            .map(str::to_owned),
        cooldown,
        timer,
        substitute,
        send,
        flag: mark(rule.flag.as_ref(), "flag")?,
        status: mark(rule.status.as_ref(), "status")?,
        when: rule.when.clone(),
        alone,
        rearm,
        stream: stream_of(rule),
    })
}

/// The stream `rule` looks at alone, in lower case; none for one that says
/// none, or the main window's, whose lines every highlight looks at.
fn stream_of(rule: &Rule) -> Option<String> {
    let stream = rule.stream.as_deref()?.trim().to_lowercase();
    (!stream.is_empty() && stream != "main").then_some(stream)
}

/// `rule`'s timer, against its pattern's `groups`: a name and a default
/// duration it must have, and the rest it may.
fn timer(rule: &Rule, groups: usize) -> Result<Option<Timer>, String> {
    let name = rule
        .timer
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty());
    let Some(name) = name else {
        let timed = rule.seconds.is_some()
            || rule.caught.is_some()
            || rule.times.is_some()
            || rule.down.is_some()
            || rule.list.is_some();
        return if timed {
            Err("it has a timer's seconds or down message, and no timer to name".to_owned())
        } else {
            Ok(None)
        };
    };
    let seconds = rule
        .seconds
        .filter(|seconds| *seconds > 0)
        .ok_or_else(|| format!("its timer `{name}` has no seconds, its default duration"))?;
    let caught = rule
        .caught
        .as_deref()
        .map(|written| {
            written
                .trim()
                .strip_prefix('$')
                .and_then(|group| group.parse::<usize>().ok())
                .filter(|group| *group > 0 && *group <= groups)
                .map(|group| (group, rule.times.unwrap_or(1)))
                .ok_or_else(|| format!("its caught `{written}` is no group its pattern has, as $1"))
        })
        .transpose()?;
    let down = rule
        .down
        .as_deref()
        .map(str::trim)
        .filter(|down| !down.is_empty())
        .map(|down| {
            RegexBuilder::new(&regex::escape(down))
                .case_insensitive(!rule.case_sensitive)
                .size_limit(SIZE_LIMIT)
                .build()
                .map_err(|why| format!("its down message does not read: {why}"))
        })
        .transpose()?;
    let list = match rule.list.as_deref().map(str::trim) {
        None | Some("") => List::Custom,
        Some(words) => List::named(words).ok_or_else(|| {
            format!("its list `{words}` is none of active spell, buff, debuff, cooldown or custom")
        })?,
    };
    Ok(Some(Timer {
        name: name.to_owned(),
        seconds,
        caught,
        down,
        list,
    }))
}

impl Built {
    /// The timer its up message starts on `text`, which it found something
    /// in: for the number caught, when it caught one, else its default.
    fn timing(&self, text: &str) -> Option<Timing> {
        let timer = self.timer.as_ref()?;
        let caught = timer.caught.and_then(|(group, by)| {
            let caught = self.pattern()?.captures(text)?.get(group)?;
            let number: u32 = caught.as_str().trim().parse().ok()?;
            number.checked_mul(by).filter(|seconds| *seconds > 0)
        });
        Some(Timing {
            name: timer.name.clone(),
            seconds: Some(caught.unwrap_or(timer.seconds)),
            list: timer.list,
        })
    }
}

impl Matcher {
    /// The default duration of the timer `name`, in seconds, and the list
    /// it shows in, as its highlight gives them: what `.timer <name>` runs
    /// it for.
    #[must_use]
    pub fn timer_default(&self, name: &str) -> Option<(u32, List)> {
        self.built()
            .filter_map(|built| built.timer.as_ref())
            .find(|timer| timer.name.eq_ignore_ascii_case(name))
            .map(|timer| (timer.seconds, timer.list))
    }
}

/// `words` as a pattern finding them as written, standing alone: a
/// boundary only where their own edge is a letter, digit or `_`, so
/// `[LNet]` matches at the start of `[LNet]-`.
pub(super) fn whole(words: &str) -> String {
    Word::new(words, true).pattern()
}

/// Whether `c` is a word's: a letter, a digit or `_`.
fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `with` over `range` of `slots`, where nothing has painted yet.
fn paint<'a>(slots: &mut [Option<&'a str>], range: std::ops::Range<usize>, with: Option<&'a str>) {
    let Some(with) = with else {
        return;
    };
    for slot in slots.get_mut(range).into_iter().flatten() {
        slot.get_or_insert(with);
    }
}

/// `rule`'s substitute, against its pattern's `groups`: refused when it
/// names a group the pattern does not have.
fn substitute(rule: &Rule, groups: usize) -> Result<Option<String>, String> {
    let Some(written) = rule.substitute.clone() else {
        return Ok(None);
    };
    let named = named_groups(&written).find(|group| *group > groups);
    if let Some(group) = named {
        return Err(format!(
            "its substitute names group ${group}, and its pattern has {groups}"
        ));
    }
    Ok(Some(written))
}

/// `runs` with the text of each of `edits`' ranges written as its words, in
/// the style of the run the range begins in; the ranges in order, apart.
fn substituted(runs: Vec<StyledRun>, edits: &[(std::ops::Range<usize>, String)]) -> Vec<StyledRun> {
    let mut out = Vec::with_capacity(runs.len() + edits.len());
    let mut at = 0;
    for run in runs {
        let end = at + run.text.len();
        let mut start = at;
        while start < end {
            if let Some((range, words)) = edits
                .iter()
                .find(|(range, _)| range.start <= start && start < range.end)
            {
                if range.start == start {
                    out.push(StyledRun {
                        text: words.clone(),
                        ..run.clone()
                    });
                }
                start = range.end.min(end);
            } else {
                let stop = edits
                    .iter()
                    .map(|(range, _)| range.start)
                    .filter(|begins| *begins > start)
                    .min()
                    .unwrap_or(end)
                    .min(end);
                out.push(StyledRun {
                    text: run.text[start - at..stop - at].to_owned(),
                    ..run.clone()
                });
                start = stop;
            }
        }
        at = end;
    }
    out.retain(|run| !run.text.is_empty());
    out
}

/// `runs` cut where the paint changes, each piece in its paint.
fn painted(
    runs: &[StyledRun],
    color: &[Option<&str>],
    background: &[Option<&str>],
) -> Vec<StyledRun> {
    let mut out = Vec::with_capacity(runs.len());
    let mut at = 0;
    for run in runs {
        let end = at + run.text.len();
        let mut start = at;
        while start < end {
            let paint = (color[start], background[start]);
            let mut stop = start + 1;
            while stop < end && (color[stop], background[stop]) == paint {
                stop += 1;
            }
            // The paint changes only where a match or a run begins or ends,
            // which is always between characters.
            let mut piece = StyledRun {
                text: run.text[start - at..stop - at].to_owned(),
                ..run.clone()
            };
            if let Some(color) = paint.0 {
                piece.color = Some(color.to_owned());
            }
            if let Some(background) = paint.1 {
                piece.background = Some(background.to_owned());
            }
            out.push(piece);
            start = stop;
        }
        at = end;
    }
    out
}

#[cfg(test)]
mod tests;
