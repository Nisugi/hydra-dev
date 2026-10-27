//! Where each page of the play window's widgets stands in Settings' list:
//! a standalone window's widget under its kind's category; a custom
//! window's widgets under the window, the window under the category they
//! all share or, when they mix, a category of its own; the window's own
//! page first among them. Two alike side by side are told apart by where
//! they live.

use std::borrow::Cow;

use crate::layout::{Holds, Layout, Placed, Zone};
use crate::widget::Group;

/// A page's place in Settings' list of widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Shelved {
    /// The page's id.
    pub(crate) page: String,
    /// What the list calls it.
    pub(crate) title: String,
    /// The headings it stands under, outermost first: its category, then
    /// its custom window's name.
    pub(crate) path: Vec<String>,
}

/// What the list calls a custom window's own page.
pub(crate) const WINDOW_ENTRY: &str = "Window";

/// Where a custom window of mixed kinds stands: after every category.
const MIXED: usize = Group::ALL.len();

/// What a widget's page and its line in the list call `one`: a custom
/// indicator by its own name, any other by its kind's.
pub(super) fn called<'a>(layout: &'a Layout, one: &'a Placed) -> Cow<'a, str> {
    layout
        .customs
        .get(&one.id)
        .map_or_else(|| one.widget.name(), |custom| Cow::Borrowed(custom.name()))
}

/// Where `group` stands among the categories.
fn rank(group: Group) -> usize {
    Group::ALL
        .iter()
        .position(|each| *each == group)
        .unwrap_or(MIXED)
}

/// One line of the list before it is ordered.
struct Line {
    /// Its category's place, or [`MIXED`].
    rank: usize,
    /// The headings over it.
    path: Vec<String>,
    /// The custom window it is in, by the window's id; none, standalone.
    window: Option<u32>,
    /// It is that window's own page, first among the window's lines.
    own: bool,
    /// What the list calls it.
    title: String,
    /// Its page's id.
    page: String,
    /// Where its window lives.
    zone: Zone,
}

/// Every page of `layout`'s widgets and custom windows, in the list's
/// order: the categories in theirs, each's standalone widgets by name and
/// then its custom windows; then the windows of mixed kinds.
pub(crate) fn shelves(layout: &Layout) -> Vec<Shelved> {
    let mut lines = Vec::new();
    for holder in &layout.holders {
        match &holder.holds {
            Holds::One(one) => {
                let group = one.widget.group();
                lines.push(Line {
                    rank: rank(group),
                    path: vec![group.name().to_owned()],
                    window: None,
                    own: false,
                    title: called(layout, one).into_owned(),
                    page: super::page_id(one.id),
                    zone: holder.zone,
                });
            }
            Holds::Custom(custom) => {
                let mut groups = holder.holds.placed().map(|one| one.widget.group());
                let first = groups.next();
                let shared = first.filter(|first| groups.all(|group| group == *first));
                let (rank, mut path) = match shared {
                    Some(group) => (rank(group), vec![group.name().to_owned()]),
                    None => (MIXED, Vec::new()),
                };
                path.push(custom.title.clone());
                let line = |own: bool, title: String, page: String| Line {
                    rank,
                    path: path.clone(),
                    window: Some(holder.id),
                    own,
                    title,
                    page,
                    zone: holder.zone,
                };
                lines.push(line(
                    true,
                    WINDOW_ENTRY.to_owned(),
                    super::window_page_id(holder.id),
                ));
                for one in holder.holds.placed() {
                    lines.push(line(
                        false,
                        called(layout, one).into_owned(),
                        super::page_id(one.id),
                    ));
                }
            }
        }
    }
    apart(&mut lines);
    lines.sort_by(|a, b| {
        (a.rank, &a.path, !a.own, &a.title).cmp(&(b.rank, &b.path, !b.own, &b.title))
    });
    lines
        .into_iter()
        .map(|line| Shelved {
            page: line.page,
            title: line.title,
            path: line.path,
        })
        .collect()
}

/// What a line is named by: its category's place, the headings over it,
/// and its name.
type Named<'a> = (usize, &'a [String], &'a str);

/// Lines that would read alike told apart: two standalone widgets of one
/// name under one heading, and two custom windows of one name, each by
/// where it lives, and by a number after that when they live together.
fn apart(lines: &mut [Line]) {
    // Each one that is named: a standalone widget by its title under its
    // path, a custom window by its path's last heading under the rest. By
    // its line's place in `lines`, its own page's for a window.
    let named: Vec<(usize, Named<'_>)> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.window.is_none() || line.own)
        .map(|(at, line)| {
            let key = if line.window.is_none() {
                (line.rank, line.path.as_slice(), line.title.as_str())
            } else {
                let (last, above) = line.path.split_last().unwrap_or((&line.title, &[]));
                (line.rank, above, last.as_str())
            };
            (at, key)
        })
        .collect();
    let mut renamed: Vec<(usize, String)> = Vec::new();
    for (at, key) in &named {
        let alike: Vec<usize> = named
            .iter()
            .filter(|(_, other)| other == key)
            .map(|(other, _)| *other)
            .collect();
        if alike.len() < 2 {
            continue;
        }
        let zone = lines[*at].zone;
        let place = zone.name().to_lowercase();
        let together: Vec<usize> = alike
            .iter()
            .copied()
            .filter(|other| lines[*other].zone == zone)
            .collect();
        let name = key.2;
        let name = if together.len() > 1 {
            let number = together.iter().position(|other| other == at).unwrap_or(0) + 1;
            format!("{name} ({place} {number})")
        } else {
            format!("{name} ({place})")
        };
        renamed.push((*at, name));
    }
    for (at, name) in renamed {
        match lines[at].window {
            None => lines[at].title = name,
            // A window renamed carries its widgets' lines with it.
            Some(window) => {
                for line in lines.iter_mut().filter(|line| line.window == Some(window)) {
                    if let Some(last) = line.path.last_mut() {
                        last.clone_from(&name);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Custom, CustomGeometry as _};
    use crate::widget::Widget;
    use crate::widget::status::Category;

    /// A window: where it lives, and its widget or its title and widgets.
    type Holding<'a> = (Zone, Result<Widget, (&'a str, Vec<Widget>)>);

    /// A layout of `holders`, each a standalone widget or a custom window
    /// of widgets, in a zone.
    fn layout(holders: Vec<Holding<'_>>) -> Layout {
        let mut layout = Layout::fitted(egui::vec2(1200.0, 800.0));
        layout.holders.clear();
        let mut next = 9000;
        let mut placed = |widget: Widget| {
            next += 1;
            Placed { id: next, widget }
        };
        for (zone, holds) in holders {
            let holds = match holds {
                Ok(widget) => Holds::One(placed(widget)),
                Err((title, widgets)) => {
                    let tabs = widgets.into_iter().map(&mut placed).collect();
                    Holds::Custom(Custom::stack(title, tabs, 0, egui::Vec2::splat(200.0)))
                }
            };
            let holder = layout.new_custom();
            if let Some(found) = layout.holders.iter_mut().find(|found| found.id == holder) {
                found.holds = holds;
                found.zone = zone;
            }
        }
        layout
    }

    /// Each line as its headings and its title, `a › b › title`.
    fn read(layout: &Layout) -> Vec<String> {
        shelves(layout)
            .into_iter()
            .map(|line| {
                let mut words = line.path;
                words.push(line.title);
                words.join(" › ")
            })
            .collect()
    }

    /// A standalone widget stands under its category; a custom window of
    /// one kind under that kind's, its own page first; one that mixes
    /// kinds after every category; the categories in the lists' order.
    #[test]
    fn a_page_stands_under_its_category_or_its_window() {
        let layout = layout(vec![
            (Zone::Main, Ok(Widget::Roundtime)),
            (Zone::Main, Ok(Widget::Story)),
            (
                Zone::Main,
                Err(("Thoughts", vec![Widget::Hydra, Widget::Hunt])),
            ),
            (
                Zone::Main,
                Err(("Mixed", vec![Widget::Health, Widget::Roundtime])),
            ),
            (Zone::Main, Ok(Widget::Effects(Category::Buffs))),
        ]);
        assert_eq!(
            read(&layout),
            [
                "Streams › Story",
                "Streams › Thoughts › Window",
                "Streams › Thoughts › Hunt",
                "Streams › Thoughts › Hydra",
                "Countdowns › Round time",
                "Effects › Buffs",
                "Mixed › Window",
                "Mixed › Health",
                "Mixed › Round time",
            ]
        );
    }

    /// Two alike are told apart by where each lives, and by a number when
    /// they live together; a window renamed so carries its widgets.
    #[test]
    fn two_alike_are_told_apart_by_where_they_live() {
        let layout = layout(vec![
            (Zone::Main, Ok(Widget::Effects(Category::Buffs))),
            (Zone::Right, Ok(Widget::Effects(Category::Buffs))),
            (
                Zone::Main,
                Err(("Custom window", vec![Widget::Health, Widget::Stun])),
            ),
            (
                Zone::Main,
                Err(("Custom window", vec![Widget::Mana, Widget::Stun])),
            ),
        ]);
        assert_eq!(
            read(&layout),
            [
                "Effects › Buffs (main area)",
                "Effects › Buffs (right drawer)",
                "Custom window (main area 1) › Window",
                "Custom window (main area 1) › Health",
                "Custom window (main area 1) › Stun time",
                "Custom window (main area 2) › Window",
                "Custom window (main area 2) › Mana",
                "Custom window (main area 2) › Stun time",
            ]
        );
    }
}
