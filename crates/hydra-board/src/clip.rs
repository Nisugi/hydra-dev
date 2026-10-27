//! What the player copied in the story, given its links back: the copied
//! text is plain, so each of its lines is found again among the story's
//! lines, whose runs say what each word links to. A line the story does
//! not hold -- part of one, or one long gone -- is kept as plain words.

use std::sync::Arc;

use hydra_session::notes::{Clip, Clipped};
use hydra_session::player_log::links::{self, Does, LogLink};
use hydra_ui::{RunLink, Shown, Story, StyledRun};

use crate::seat::Seat;

/// A story line's words and links, as a note keeps them.
fn clipped(runs: &[StyledRun]) -> Clipped {
    let mut text = String::new();
    let mut found: Vec<LogLink> = Vec::new();
    for run in runs {
        let from = text.len();
        text.push_str(&run.text);
        let does = match &run.link {
            Some(RunLink::Object { exist, noun, coord }) => Some(Does::Object {
                exist: exist.clone(),
                noun: noun.clone(),
                coord: coord.clone(),
            }),
            Some(RunLink::Command { command }) => Some(Does::Command {
                command: command.clone(),
            }),
            Some(RunLink::Url { href }) if !links::once(href) => {
                Some(Does::Url { href: href.clone() })
            }
            _ => None,
        };
        if let Some(does) = does {
            links::add(&mut found, (from, text.len()), does);
        }
    }
    Clipped { text, links: found }
}

/// `copied`, each line given the links of the story line it is, when the
/// story holds one that reads the same; the last such line is taken, the
/// newest being the likeliest. `None` when nothing was copied.
#[must_use]
pub fn of_story(story: &Story, copied: &str) -> Option<Clip> {
    let lines: Vec<&str> = copied
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    if lines.is_empty() {
        return None;
    }
    let shown: Vec<Clipped> = story
        .lines
        .iter()
        .filter_map(|(_, shown)| match shown {
            Shown::Game(runs) | Shown::From(_, runs) => Some(clipped(runs)),
            _ => None,
        })
        .collect();
    let clipped = lines
        .into_iter()
        .map(|line| {
            shown
                .iter()
                .rev()
                .find(|was| was.text.trim() == line.trim())
                .cloned()
                .unwrap_or_else(|| Clipped {
                    text: line.to_owned(),
                    links: Vec::new(),
                })
        })
        .collect();
    Some(Clip { lines: clipped })
}

/// Whether `story` holds a line reading as `copied`'s first does: the seat
/// the copy was made in, among several.
fn holds(story: &Story, copied: &str) -> bool {
    let Some(first) = copied.lines().find(|line| !line.trim().is_empty()) else {
        return false;
    };
    story.lines.iter().any(|(_, shown)| match shown {
        Shown::Game(runs) | Shown::From(_, runs) => clipped(runs).text.trim() == first.trim(),
        _ => false,
    })
}

/// `copied`, made in a window of one of `seats`, kept on that seat's
/// session for `.note clip`: the seat whose story holds its first line,
/// else the only seat, else none. Whether a seat kept it.
pub fn keep_copied(seats: &[Arc<Seat>], copied: &str) -> bool {
    let seat = seats
        .iter()
        .find(|seat| holds(&seat.story(), copied))
        .or_else(|| (seats.len() == 1).then(|| &seats[0]));
    let Some(seat) = seat else {
        return false;
    };
    let clip = of_story(&seat.story(), copied);
    match (seat.handle(), clip) {
        (Some(handle), Some(clip)) => {
            handle.set_clip(clip);
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(runs: Vec<StyledRun>) -> (hydra_ui::story::Stamp, Shown) {
        (hydra_ui::story::Stamp::now(), Shown::Game(runs))
    }

    fn linked(text: &str, exist: &str, noun: &str) -> StyledRun {
        StyledRun {
            link: Some(RunLink::Object {
                exist: exist.to_owned(),
                noun: noun.to_owned(),
                coord: None,
            }),
            ..StyledRun::plain(text)
        }
    }

    /// A copied line found in the story gets that line's links; one not
    /// found is plain; the newest of two alike is taken; blank lines go.
    #[test]
    fn copied_lines_get_their_links_back_from_the_story() {
        let mut story = Story::default();
        story.lines.push_back(line(vec![
            StyledRun::plain("You also see "),
            linked("a large sign", "7", "sign"),
            StyledRun::plain("."),
        ]));
        story
            .lines
            .push_back(line(vec![StyledRun::plain("Obvious exits: out")]));
        story.lines.push_back(line(vec![
            StyledRun::plain("You also see "),
            linked("a large sign", "8", "sign"),
            StyledRun::plain("."),
        ]));
        let clip = of_story(
            &story,
            "You also see a large sign.\n\nObvious exits: out\nnot there",
        )
        .expect("a clip");
        assert_eq!(clip.lines.len(), 3);
        let sign = &clip.lines[0];
        assert_eq!(
            &sign.text[sign.links[0].from..sign.links[0].to],
            "a large sign"
        );
        assert!(matches!(&sign.links[0].does, Does::Object { exist, .. } if exist == "8"));
        assert!(clip.lines[1].links.is_empty());
        assert_eq!(clip.lines[2].text, "not there");
        assert_eq!(of_story(&story, "  \n"), None);
    }
}
