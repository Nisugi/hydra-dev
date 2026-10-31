//! A Wizard front end folder brought into Hydra: its scripts as aliases,
//! and where its profile's macros and highlights are, for the keys and the
//! highlights to be imported by their own readers.
//!
//! # Scripts
//!
//! A Wizard script (`.Cmd` or `.Wiz`) of the kind a player writes by hand
//! is a list of lines to send, with waits between:
//!
//! ```text
//! #pool-return.Cmd
//! put ;go bank
//! pause 2
//! put ASK attend TO RETURN %1
//! waitrt
//! put stow all box
//! ```
//!
//! That is what an alias's target is ([`hydra_session::alias`]): the
//! commands with `\r` between, a wait as `s2`, roundtime as `rt`, `%1` and
//! `%2` as the words typed after the alias, `\1` and `\2`. So each script
//! becomes an alias named after its file, typed with the command symbol
//! first as the Wizard ran it: `.pool-return` with the box's name after
//! it, the file's name alone left to the game. A `.Wiz` whose name a `.Cmd` also has is named
//! `<name>-wiz`.
//!
//! Two more shapes are read. A script that runs another (`put .nexus`)
//! has that script's lines put in at that point, the `.Cmd` of the name
//! first and the `.Wiz` when there is no `.Cmd`. A script that is one loop,
//! a label on its first line and `goto` it on its last with a pause before
//! the jump, becomes the alias of its lines, to be run on the clock as
//! `.every <pause> .<name>`, which the import says.
//!
//! The Wizard's scripting language also has matching, other labels,
//! counters and variables, which an alias has not; a script using them
//! needs Lich, which runs Wizard scripts as they are, and is said, not
//! imported. A line the reader does not know (a typo, `fput`) is said and
//! skipped.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The words between two commands in an alias's target.
const BREAK: &str = "\\r";

/// How many scripts deep one may run another before the reader stops.
const DEEPEST: usize = 4;

/// A script read: its alias target, and what else it needs.
#[derive(Debug, Clone, PartialEq)]
pub struct Script {
    /// The file's name: the alias's trigger after the command symbol.
    pub trigger: String,
    /// Its target: the commands and waits.
    pub target: String,
    /// Lines skipped, each said.
    pub skipped: Vec<String>,
    /// The seconds the script waited before looping, when it looped: the
    /// alias is to be run as `.every <seconds> <trigger>`.
    pub every: Option<f32>,
}

/// The scripts of a folder by name, lower case, for one to run another.
pub type Others<'a> = &'a dyn Fn(&str) -> Option<String>;

/// The script `text`, named `name`, as an alias; `others` answers the text
/// of another script in the folder by its name, for one this one runs.
///
/// # Errors
///
/// The script needs Lich: it matches, jumps other than back to its top,
/// counts or waits for text; it runs a script the folder has not, or runs
/// scripts too deep; or it sends nothing.
pub fn script(name: &str, text: &str, others: Others<'_>) -> Result<Script, String> {
    let mut read = Read::default();
    let lines: Vec<&str> = text.lines().collect();
    let every = loop_of(&lines);
    let body = match every {
        Some((_, first, last)) => &lines[first..last],
        None => &lines[..],
    };
    read.lines(body, others, 0)?;
    if !read.pieces.iter().any(|piece| !is_wait(piece)) {
        return Err("it sends nothing".to_owned());
    }
    Ok(Script {
        trigger: name.to_owned(),
        target: read.pieces.join(BREAK),
        skipped: read.skipped,
        every: every.map(|(seconds, _, _)| seconds),
    })
}

/// A script read so far.
#[derive(Default)]
struct Read {
    pieces: Vec<String>,
    skipped: Vec<String>,
}

impl Read {
    /// `lines` read, `depth` scripts in from the one asked for.
    fn lines(&mut self, lines: &[&str], others: Others<'_>, depth: usize) -> Result<(), String> {
        for (at, raw) in lines.iter().enumerate() {
            let number = at + 1;
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
            let rest = rest.trim();
            match word.to_ascii_lowercase().as_str() {
                "put" | "move" => {
                    if rest.is_empty() {
                        self.skipped
                            .push(format!("line {number}: `put` with nothing to send"));
                    } else if let Some(other) = rest.strip_prefix('.') {
                        self.other(other.trim(), number, others, depth)?;
                    } else {
                        self.pieces.push(argument(rest, number)?);
                    }
                }
                "pause" => {
                    let seconds = if rest.is_empty() {
                        1.0
                    } else {
                        rest.parse::<f32>()
                            .map_err(|_| format!("line {number}: `pause {rest}` is not a time"))?
                    };
                    self.pieces.push(format!("s{seconds}"));
                }
                "waitrt" => self.pieces.push("rt".to_owned()),
                "echo" => {}
                "match" | "matchre" | "matchwait" | "goto" | "waitfor" | "waitforre" | "wait"
                | "nextroom" | "counter" | "save" | "setvariable" | "deletevariable" | "shift"
                | "exit" => {
                    return Err(format!(
                        "line {number} is `{word}`: the script needs Lich, which runs it as it is"
                    ));
                }
                _ if word.ends_with(':') => {
                    return Err(format!(
                        "line {number} is a label: the script needs Lich, which runs it as it is"
                    ));
                }
                _ => self
                    .skipped
                    .push(format!("line {number}: `{line}` is not understood")),
            }
        }
        Ok(())
    }

    /// Another script, `name`, run from line `number`: its lines in here.
    fn other(
        &mut self,
        name: &str,
        number: usize,
        others: Others<'_>,
        depth: usize,
    ) -> Result<(), String> {
        if depth >= DEEPEST {
            return Err(format!(
                "line {number} runs `.{name}`, {DEEPEST} scripts deep: too deep to follow"
            ));
        }
        let Some(text) = others(&name.to_ascii_lowercase()) else {
            return Err(format!(
                "line {number} runs `.{name}`, which the folder has not"
            ));
        };
        let lines: Vec<&str> = text.lines().collect();
        if loop_of(&lines).is_some() {
            return Err(format!(
                "line {number} runs `.{name}`, which loops: a loop runs on its own, as `.every`"
            ));
        }
        self.lines(&lines, others, depth + 1)
            .map_err(|why| format!("in `.{name}`, {why}"))
    }
}

/// Whether `lines` are one loop: a label first, `goto` it last, and a
/// `pause` just before the jump. The pause's seconds, and the lines
/// between, as a range.
fn loop_of(lines: &[&str]) -> Option<(f32, usize, usize)> {
    let meaningful: Vec<(usize, &str)> = lines
        .iter()
        .enumerate()
        .map(|(at, line)| (at, line.trim()))
        .filter(|(_, line)| !line.is_empty() && !line.starts_with('#'))
        .collect();
    let (&(first, label), &(last, jump)) = (meaningful.first()?, meaningful.last()?);
    let label = label.strip_suffix(':')?;
    let target = jump
        .split_once(char::is_whitespace)
        .filter(|(word, _)| word.eq_ignore_ascii_case("goto"))
        .map(|(_, target)| target.trim())?;
    if !target.eq_ignore_ascii_case(label) {
        return None;
    }
    let (before, pause) = meaningful[..meaningful.len() - 1].last().copied()?;
    let seconds = pause
        .split_once(char::is_whitespace)
        .filter(|(word, _)| word.eq_ignore_ascii_case("pause"))
        .and_then(|(_, seconds)| seconds.trim().parse::<f32>().ok())?;
    Some((seconds, first + 1, before)).filter(|_| before > first + 1 && last > before)
}

/// `rest` with the Wizard's `%1`, `%2`... as the alias's `\1`, `\2`...
///
/// # Errors
///
/// A counter or a saved value: the script needs Lich.
fn argument(rest: &str, number: usize) -> Result<String, String> {
    let mut out = String::with_capacity(rest.len());
    let mut letters = rest.chars().peekable();
    while let Some(letter) = letters.next() {
        if letter == '%' {
            match letters.peek().copied() {
                Some(digit) if digit.is_ascii_digit() && digit != '0' => {
                    letters.next();
                    out.push('\\');
                    out.push(digit);
                    // `%1%` is the Wizard's other spelling of `%1`.
                    if letters.peek() == Some(&'%') {
                        letters.next();
                    }
                }
                _ => {
                    return Err(format!(
                        "line {number} uses a variable, a counter or a saved value: the script needs Lich, which runs it as it is"
                    ));
                }
            }
            continue;
        }
        out.push(letter);
    }
    Ok(out)
}

/// Whether a piece is a wait rather than a command.
fn is_wait(piece: &str) -> bool {
    piece == "rt"
        || piece
            .strip_prefix('s')
            .is_some_and(|rest| rest.parse::<f32>().is_ok())
}

/// Every script in `folder`, by trigger, with what could not be read, a
/// sentence each. Folders one deep are looked in too, as an unpacked
/// archive has them.
#[must_use]
pub fn scripts(folder: &Path) -> (Vec<Script>, Vec<String>) {
    let mut read = Vec::new();
    let mut said = Vec::new();
    let mut cmd: BTreeMap<String, String> = BTreeMap::new();
    let mut wiz: BTreeMap<String, String> = BTreeMap::new();
    for path in files(folder) {
        let (Some(ext), Some(stem)) = (
            path.extension().and_then(|e| e.to_str()),
            path.file_stem().and_then(|s| s.to_str()),
        ) else {
            continue;
        };
        let is_cmd = ext.eq_ignore_ascii_case("cmd");
        let is_wiz = ext.eq_ignore_ascii_case("wiz");
        if !is_cmd && !is_wiz {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            said.push(format!("{} could not be read.", path.display()));
            continue;
        };
        let name = stem.to_ascii_lowercase();
        if is_cmd {
            cmd.insert(name, text);
        } else {
            wiz.insert(name, text);
        }
    }
    // One script runs another by name: the `.Cmd` of the name, else the `.Wiz`.
    let others = |name: &str| cmd.get(name).or_else(|| wiz.get(name)).cloned();
    for (name, text) in &cmd {
        match script(name, text, &others) {
            Ok(script) => read.push(script),
            Err(why) => said.push(format!("{name}.Cmd: {why}.")),
        }
    }
    for (name, text) in &wiz {
        let trigger = if cmd.contains_key(name) {
            format!("{name}-wiz")
        } else {
            name.clone()
        };
        match script(&trigger, text, &others) {
            Ok(script) => read.push(script),
            Err(why) => said.push(format!("{name}.Wiz: {why}.")),
        }
    }
    read.sort_by(|a, b| a.trigger.cmp(&b.trigger));
    (read, said)
}

/// A Wizard profile's files in `folder`, by profile name: the `.Mac`,
/// `.His`, `.Nam` and `.Colors`, whichever are there.
#[must_use]
pub fn profiles(folder: &Path) -> BTreeMap<String, Profile> {
    let mut found: BTreeMap<String, Profile> = BTreeMap::new();
    for path in files(folder) {
        let (Some(stem), Some(ext)) = (
            path.file_stem().and_then(|s| s.to_str()),
            path.extension().and_then(|e| e.to_str()),
        ) else {
            continue;
        };
        let slot = match ext.to_ascii_lowercase().as_str() {
            "mac" => 0,
            "his" => 1,
            "nam" => 2,
            "colors" => 3,
            _ => continue,
        };
        let profile = found.entry(stem.to_owned()).or_default();
        let place = [
            &mut profile.macros,
            &mut profile.strings,
            &mut profile.names,
            &mut profile.colors,
        ];
        *place[slot] = Some(path);
    }
    found
}

/// One Wizard profile's files, by path.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Profile {
    /// `<name>.Mac`: the macros.
    pub macros: Option<PathBuf>,
    /// `<name>.His`: the highlight strings.
    pub strings: Option<PathBuf>,
    /// `<name>.Nam`: the highlighted names.
    pub names: Option<PathBuf>,
    /// `<name>.Colors`: the palette.
    pub colors: Option<PathBuf>,
}

/// The files of `folder` and of the folders one deep in it.
fn files(folder: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(folder) else {
        return out;
    };
    let mut entries: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            if let Ok(inner) = std::fs::read_dir(&path) {
                let mut inner: Vec<PathBuf> = inner
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_file())
                    .collect();
                inner.sort();
                out.extend(inner);
            }
        } else {
            out.push(path);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn a_flat_script_is_an_alias() {
        let text = "#pool-return.Cmd\nput ;go bank\npause 2\nput withdr 20000 silver\npause\nput ASK attend TO RETURN %1\nwaitrt\nput stow all box\necho done\n";
        let read = script("pool-return", text, &none).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(read.trigger, "pool-return");
        assert_eq!(
            read.target,
            ";go bank\\rs2\\rwithdr 20000 silver\\rs1\\rASK attend TO RETURN \\1\\rrt\\rstow all box"
        );
        assert!(read.skipped.is_empty());
        assert_eq!(read.every, None);
        let steps = hydra_session::steps::steps(&read.target.replace("\\r", "\r"));
        assert!(steps.is_ok(), "{steps:?}");
    }

    #[test]
    fn two_words_typed_go_by_number() {
        let read = script(
            "s",
            "put get %1 from my %2\nput sell %1\nput stow all\n",
            &none,
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(read.target, "get \\1 from my \\2\\rsell \\1\\rstow all");
    }

    #[test]
    fn a_loop_is_an_alias_to_run_on_the_clock() {
        let text = "#acorn.Cmd\nstart:\nput l\nput fidget\nput get acorn\nput stow right\nput exp\npause 60\ngoto start\n";
        let read = script("acorn", text, &none).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(read.target, "l\\rfidget\\rget acorn\\rstow right\\rexp");
        assert_eq!(read.every, Some(60.0));
    }

    #[test]
    fn a_script_runs_another_s_lines_in_place() {
        let others = |name: &str| {
            (name == "nexus")
                .then(|| "put stance def\nput ;go u7199\npause 10\nput ;nudge\n".to_owned())
        };
        let read = script(
            "pile",
            "put ;go 3790\nput jump\nput .nexus\nput ;rest-leela\n",
            &others,
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            read.target,
            ";go 3790\\rjump\\rstance def\\r;go u7199\\rs10\\r;nudge\\r;rest-leela"
        );
        assert!(script("x", "put .missing\n", &others).is_err());
        let endless = |_: &str| Some("put .x\n".to_owned());
        assert!(script("x", "put .x\n", &endless).is_err());
    }

    #[test]
    fn a_typo_is_skipped_and_said() {
        let read = script("x", "put stow all\nfput redeem 9\nut pause 1\n", &none)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(read.target, "stow all");
        assert_eq!(read.skipped.len(), 2);
    }

    #[test]
    fn a_script_that_needs_lich_is_refused() {
        assert!(script("x", "put look\nmatch found You see\nmatchwait\n", &none).is_err());
        assert!(
            script("x", "top:\nput look\ngoto top\n", &none).is_err(),
            "no pause: not a loop"
        );
        assert!(script("x", "top:\nput look\ngoto elsewhere\n", &none).is_err());
        assert!(script("x", "put add %c\n", &none).is_err());
        assert!(script("x", "pause 2\n", &none).is_err());
        assert!(script("x", "pause soon\n", &none).is_err());
    }

    #[test]
    fn a_folder_s_scripts_and_profiles_are_found_one_deep() {
        let dir = std::env::temp_dir().join(format!("hydra-wizard-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let inner = dir.join("Wizard Scripts");
        std::fs::create_dir_all(&inner).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(
            inner.join("601.Cmd"),
            "put prep 601\npause 3\nput evoke 601\n",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(inner.join("601.Wiz"), "put prep 601\n").unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(inner.join("Pile.Cmd"), "put jump\nput .nexus\n")
            .unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(inner.join("nexus.Wiz"), "put stance def\n")
            .unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(inner.join("Loop.Cmd"), "top:\ngoto top\n")
            .unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(dir.join("Widmer.His"), "014 \"wand\"\n").unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(dir.join("Widmer.Mac"), "A A \"attack \"\n")
            .unwrap_or_else(|e| panic!("{e}"));
        let (read, said) = scripts(&dir);
        assert_eq!(
            read.iter().map(|s| s.trigger.as_str()).collect::<Vec<_>>(),
            vec!["601", "601-wiz", "nexus", "pile"]
        );
        let pile = read
            .iter()
            .find(|s| s.trigger == "pile")
            .unwrap_or_else(|| panic!("pile"));
        assert_eq!(
            pile.target, "jump\\rstance def",
            "the .Wiz serves when no .Cmd has the name"
        );
        assert_eq!(said.len(), 1, "{said:?}");
        let profiles = profiles(&dir);
        assert_eq!(profiles.len(), 1);
        let widmer = &profiles["Widmer"];
        assert!(widmer.strings.is_some() && widmer.macros.is_some());
        assert!(widmer.names.is_none() && widmer.colors.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
