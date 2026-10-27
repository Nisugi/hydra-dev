//! Experience and encumbrance: the `expr` and `encum` dialogs, and the
//! `experience` command's report.
//!
//! ```text
//! expr:  <label id='yourLvl' value='Level 100'/>
//!        <progressBar id='mindState' value='100' text='saturated' field_exp='1445'
//!          max_field_exp='1403' ascension_exp='24158344' fashlonae='2' exp='43904921'
//!          until_next='79'/>
//!        <progressBar id='nextLvlPB' value='100' text='43904921 experience'/>
//!        <label id='PTPs' value='3709 PTPs'/> <label id='MTPs' value='217 MTPs'/>
//!        <label id='p2m' value='2122 P2M'/> <label id='m2p' value='0 M2P'/>
//! encum: <progressBar id='encumlevel' value='0' text='None'/>
//!        <label id='encumblurb' value='You are not encumbered enough to notice.'/>
//! ```
//!
//! The `experience` report, two facts a line:
//!
//! ```text
//!           Level: 100                         Fame: 140,102,815
//!      Experience: 12,736,530             Field Exp: 0/990
//!   Ascension Exp: 0                  Recent Deaths: 1
//!       Total Exp: 12,736,530         Death's Sting: None
//!   Long-Term Exp: 0                          Deeds: 6
//!  Exp to next TP: 970
//!       PTPs/MTPs: 428/0
//! ```
//!
//! Below the level cap the last lines are `Exp until lvl:` instead; at it,
//! `Exp to next TP:` and `PTPs/MTPs:`, and with ascension `Exp to next ATP:`
//! and `ATPs:` beside them. Every line is kept, including the ones
//! that look disposable.

use hydra_protocol::frame::ProgressBar;

use crate::state::lines::ChunkLine;

/// Experience, from the `expr` dialog and the `experience` report.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Experience {
    /// `yourLvl`, verbatim: `Level 100`.
    pub level: Option<String>,
    /// `mindState`'s `text=`: `clear as a bell`, `saturated`.
    pub mind_state: Option<String>,
    /// `mindState`'s `value=`.
    pub mind_percent: Option<u32>,
    /// `nextLvlPB`'s `text=`: `43904921 experience`.
    pub next_level: Option<String>,
    /// `nextLvlPB`'s `value=`.
    pub next_level_percent: Option<u32>,
    /// How many times `nextLvlPB`'s text has changed this session: the gift
    /// pulse. A count, not minutes left: nothing on
    /// the wire says when the gift began.
    pub gift_pulses: u32,
    /// `PTPs`: physical training points.
    pub physical_training: Option<u32>,
    /// `MTPs`: mental training points.
    pub mental_training: Option<u32>,
    /// `p2m`: physical points converted to mental.
    pub physical_converted: Option<u32>,
    /// `m2p`: mental points converted to physical.
    pub mental_converted: Option<u32>,
    /// `mindState`'s `field_exp=`, or the report's `Field Exp:` first half.
    pub field_experience: Option<u32>,
    /// `max_field_exp=`, or `Field Exp:`'s second half.
    pub field_experience_max: Option<u32>,
    /// `ascension_exp=`, or `Ascension Exp:`.
    pub ascension_experience: Option<u64>,
    /// `exp=`, or `Experience:`.
    pub experience: Option<u64>,
    /// `mindState`'s `until_next=`.
    pub until_next: Option<u32>,
    /// `mindState`'s `lumnis=`; `None` when the tag leaves it out.
    pub lumnis: Option<u32>,
    /// `mindState`'s `rpa=`, verbatim.
    pub rpa: Option<String>,
    /// `mindState`'s `fashlonae=`.
    pub fashlonae: Option<u32>,
    /// The report's `Level:`.
    pub report_level: Option<u32>,
    /// `Fame:`. Signed.
    pub fame: Option<i64>,
    /// `Recent Deaths:`.
    pub recent_deaths: Option<u32>,
    /// `Total Exp:`.
    pub total_experience: Option<u64>,
    /// `Death's Sting:`, verbatim: `None`, `Light`, ...
    pub deaths_sting: Option<String>,
    /// `Long-Term Exp:`.
    pub long_term_experience: Option<u32>,
    /// `Deeds:`.
    pub deeds: Option<u32>,
    /// `Exp until lvl:`, below the level cap.
    pub until_level: Option<u64>,
    /// `Exp to next TP:`, at the level cap.
    pub until_training_point: Option<u32>,
    /// The report's `PTPs/MTPs:`, at the level cap: physical then mental.
    pub report_training: Option<(u32, u32)>,
    /// The `skills` table's footer: physical training points converted to
    /// mental, `(2866 Phy converted to Mnt)`; `Some(0)` when the footer
    /// says none were.
    pub converted_training: Option<u32>,
    /// `Exp to next ATP:`: experience to the next ascension point.
    pub until_ascension_point: Option<u32>,
    /// `ATPs:`: ascension points held.
    pub ascension_points: Option<u32>,
    /// Experience absorbed at once since login, summed from every `[You
    /// have instantly absorbed N experience points!]`: a brooch rubbed, a
    /// bounty turned in on a full field pool, books handed in. A reader
    /// that watches it rise knows that much of the next gain was no pulse.
    pub instant_absorbed: u64,
    /// How many such lines came.
    pub instant_count: u32,
    /// Brooch rubs since login: `You trace the central orb of ... in your
    /// brooch`, which an instant absorb follows.
    pub brooch_rubs: u32,
}

/// Encumbrance, from the `encum` dialog.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Encumbrance {
    /// `encumlevel`'s `text=`: `None`, `Light`.
    pub level: Option<String>,
    /// `encumlevel`'s `value=`.
    pub percent: Option<u32>,
    /// `encumblurb`: the game's sentence about it.
    pub detail: Option<String>,
}

/// `[You have instantly absorbed 869 experience points!]`: the points.
#[must_use]
pub fn instant_absorbed(line: &str) -> Option<u64> {
    let rest = line.trim().strip_prefix("[You have instantly absorbed ")?;
    let (amount, _) = rest.split_once(" experience point")?;
    grouped(amount)
}

/// `12,736,530` and the like: a number the game printed with commas.
fn grouped<T: std::str::FromStr>(text: &str) -> Option<T> {
    text.trim().replace(',', "").parse().ok()
}

/// The number a label leads with: `3709 PTPs`.
fn leading<T: std::str::FromStr>(text: &str) -> Option<T> {
    grouped(text.split_whitespace().next()?)
}

impl Experience {
    /// One closed line: an instant absorb, or a brooch rubbed. `true` when
    /// it was one.
    pub fn read_line(&mut self, text: &str) -> bool {
        let text = text.trim();
        if let Some(amount) = instant_absorbed(text) {
            self.instant_absorbed = self.instant_absorbed.saturating_add(amount);
            self.instant_count = self.instant_count.saturating_add(1);
            return true;
        }
        if text.starts_with("You trace the central orb of ") && text.contains(" in your brooch") {
            self.brooch_rubs = self.brooch_rubs.saturating_add(1);
            return true;
        }
        false
    }

    /// `Death's Sting:` as the vocabulary names it; `None` for a word it
    /// does not know, which [`Self::deaths_sting`] still holds.
    #[must_use]
    pub fn deaths_sting_typed(&self) -> Option<super::vocabulary::DeathsSting> {
        super::vocabulary::DeathsSting::parse(self.deaths_sting.as_deref()?)
    }

    /// A bar of the `expr` dialog; `false` for one it does not hold. Public
    /// so a reader that must take the bars one at a time, in order, can keep
    /// an `Experience` of its own from the frames.
    pub fn apply_bar(&mut self, bar: &ProgressBar) -> bool {
        match bar.id.as_str() {
            "mindState" => {
                self.mind_state = Some(bar.text.clone());
                self.mind_percent = Some(bar.percent);
                self.mind_attrs(&bar.attrs);
            }
            "nextLvlPB" => {
                // Counted when the text changes, not on every re-send.
                if self.next_level.as_deref() != Some(bar.text.as_str()) {
                    self.gift_pulses = self.gift_pulses.saturating_add(1);
                }
                self.next_level = Some(bar.text.clone());
                self.next_level_percent = Some(bar.percent);
            }
            _ => return false,
        }
        true
    }

    /// `mindState`'s own attributes. An attribute a tag leaves out keeps the
    /// last value, except the three that are present-or-not.
    fn mind_attrs(&mut self, attrs: &[(String, String)]) {
        let attr = |name: &str| {
            attrs
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
        };
        if let Some(value) = attr("field_exp").and_then(grouped) {
            self.field_experience = Some(value);
        }
        if let Some(value) = attr("max_field_exp").and_then(grouped) {
            self.field_experience_max = Some(value);
        }
        if let Some(value) = attr("ascension_exp").and_then(grouped) {
            self.ascension_experience = Some(value);
        }
        if let Some(value) = attr("exp").and_then(grouped) {
            self.experience = Some(value);
        }
        if let Some(value) = attr("until_next").and_then(grouped) {
            self.until_next = Some(value);
        }
        self.lumnis = attr("lumnis").and_then(grouped);
        self.rpa = attr("rpa").map(str::to_owned);
        self.fashlonae = attr("fashlonae").and_then(grouped);
    }

    /// A label of the `expr` dialog.
    pub(super) fn apply_label(&mut self, id: &str, value: &str) {
        match id {
            "yourLvl" => self.level = Some(value.to_owned()),
            "PTPs" => self.physical_training = leading(value),
            "MTPs" => self.mental_training = leading(value),
            "p2m" => self.physical_converted = leading(value),
            "m2p" => self.mental_converted = leading(value),
            _ => {}
        }
    }

    /// An `experience` report in a closed chunk, if one is there: the
    /// `Fame:` line marks it. A field the report leaves out keeps its value.
    pub(super) fn read_report(&mut self, lines: &[ChunkLine]) {
        let texts: Vec<String> = lines.iter().map(ChunkLine::text).collect();
        if !texts.iter().any(|line| field(line, "Fame").is_some()) {
            return;
        }
        for line in &texts {
            self.report_line(line);
        }
    }

    fn report_line(&mut self, line: &str) {
        let set = |slot: &mut Option<u32>, label: &str| {
            if let Some(value) = field(line, label).and_then(grouped) {
                *slot = Some(value);
            }
        };
        set(&mut self.report_level, "Level");
        set(&mut self.recent_deaths, "Recent Deaths");
        set(&mut self.long_term_experience, "Long-Term Exp");
        set(&mut self.deeds, "Deeds");
        set(&mut self.until_training_point, "Exp to next TP");
        set(&mut self.until_ascension_point, "Exp to next ATP");
        set(&mut self.ascension_points, "ATPs");
        let set64 = |slot: &mut Option<u64>, label: &str| {
            if let Some(value) = field(line, label).and_then(grouped) {
                *slot = Some(value);
            }
        };
        set64(&mut self.experience, "Experience");
        set64(&mut self.ascension_experience, "Ascension Exp");
        set64(&mut self.total_experience, "Total Exp");
        set64(&mut self.until_level, "Exp until lvl");
        if let Some(fame) = field(line, "Fame").and_then(grouped) {
            self.fame = Some(fame);
        }
        if let Some(sting) = field(line, "Death's Sting") {
            self.deaths_sting = Some(sting.to_owned());
        }
        if let Some((current, max)) = field(line, "Field Exp").and_then(pair) {
            self.field_experience = Some(current);
            self.field_experience_max = Some(max);
        }
        if let Some(training) = field(line, "PTPs/MTPs").and_then(pair) {
            self.report_training = Some(training);
        }
    }
}

/// The value after `label: ` on a report line, up to the next column. No
/// label is part of another, so the first match is the label.
fn field<'a>(line: &'a str, label: &str) -> Option<&'a str> {
    let at = line.find(label)?;
    let rest = line[at + label.len()..].strip_prefix(": ")?;
    Some(rest.split("  ").next()?.trim())
}

/// `1,234/1,403`.
fn pair(text: &str) -> Option<(u32, u32)> {
    let (first, second) = text.split_once('/')?;
    Some((grouped(first)?, grouped(second)?))
}

impl Encumbrance {
    /// `encumlevel`; `false` for any other bar.
    pub(super) fn apply_bar(&mut self, bar: &ProgressBar) -> bool {
        if bar.id != "encumlevel" {
            return false;
        }
        self.level = Some(bar.text.clone());
        self.percent = Some(bar.percent);
        true
    }

    /// `encumblurb`.
    pub(super) fn apply_label(&mut self, id: &str, value: &str) {
        if id == "encumblurb" {
            self.detail = Some(value.to_owned());
        }
    }
}
