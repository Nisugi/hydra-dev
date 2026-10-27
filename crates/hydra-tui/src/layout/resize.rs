//! A layout fitted to a terminal of another size than it was arranged for,
//! as Vellum fits it: not scaled, but the difference shared out.
//!
//! The difference in rows is shared column by column among the windows
//! down each column, and the difference in columns row by row among the
//! windows across each row. Each window's share is in proportion to its
//! size, held within its least and most size, and the shares always add up
//! to the difference, so windows that touched still touch and none overlap.
//! An indicator keeps its size both ways; a bar, a countdown, a hand and
//! the command line keep their height.

use std::collections::{HashMap, HashSet};

use super::vellum_schema::WindowDef;
use super::vellum_schema::geometry::{Col, Height, Row, Width};

/// One resizable track along a single axis (a window as seen by one column of
/// the height pass, or one row of the width pass).
#[derive(Debug, Clone)]
struct Track {
    /// Window name (identity, for mapping results back).
    name: String,
    /// Baseline size along this axis (rows for height, cols for width).
    base_size: u16,
    /// Minimum size this track may shrink to.
    min: u16,
    /// Maximum size this track may grow to (None = unbounded).
    max: Option<u16>,
    /// Static tracks never scale — they keep `base_size` exactly.
    is_static: bool,
}

/// Distribute a size `delta` across `tracks` along one axis, returning the new
/// size for each track (indexed the same as the input).
///
/// Guarantees, in order of priority:
/// 1. Static tracks keep `base_size`.
/// 2. Every size stays within `[min, max]`.
/// 3. Conservation: the sizes sum to `Σ base_size + delta` whenever that total
///    is feasible under the clamps (i.e. within `[Σmin, Σmax]` over the
///    scalable tracks). When infeasible, the sum is clamped to the nearest
///    feasible bound — no units are silently lost.
fn distribute_1d(tracks: &[Track], delta: i32) -> Vec<u16> {
    // Start everyone at their baseline size.
    let mut sizes: Vec<i32> = tracks.iter().map(|t| i32::from(t.base_size)).collect();

    // Total baseline size of the scalable tracks — the denominator for the
    // proportional first pass. Static tracks are excluded entirely.
    let scalable_total: i32 = tracks
        .iter()
        .filter(|t| !t.is_static)
        .map(|t| i32::from(t.base_size))
        .sum();

    // Effective clamp bounds per track. Static tracks are pinned to their
    // baseline (min == max == base_size) so the reconciliation loop never
    // touches them.
    let lo: Vec<i32> = tracks
        .iter()
        .map(|t| {
            if t.is_static {
                i32::from(t.base_size)
            } else {
                i32::from(t.min)
            }
        })
        .collect();
    let hi: Vec<i32> = tracks
        .iter()
        .map(|t| {
            if t.is_static {
                i32::from(t.base_size)
            } else {
                t.max.map_or(i32::MAX, i32::from)
            }
        })
        .collect();

    // First pass: floor-proportional share for each scalable track (only when
    // there is something to scale). This is just a good starting point; the
    // reconciliation loop below is what actually guarantees conservation.
    if scalable_total > 0 && delta != 0 {
        for (i, t) in tracks.iter().enumerate() {
            if t.is_static {
                continue;
            }
            // Floored, in whole units: a share never overshoots.
            let share = (i32::from(t.base_size) * delta).div_euclid(scalable_total);
            sizes[i] = (sizes[i] + share).clamp(lo[i], hi[i]);
        }
    }

    // Reconciliation: push ±1 onto any track that still has headroom in the
    // needed direction until the total change equals `delta`, or no track can
    // absorb more (target infeasible under the clamps). One unit at a time,
    // round-robin, so the result is balanced and can never drop a unit.
    let target_total: i32 = scalable_total
        + tracks
            .iter()
            .filter(|t| t.is_static)
            .map(|t| i32::from(t.base_size))
            .sum::<i32>()
        + delta;
    loop {
        let current_total: i32 = sizes.iter().sum();
        let diff = target_total - current_total;
        if diff == 0 {
            break;
        }
        let step = if diff > 0 { 1 } else { -1 };
        let mut applied = false;
        for i in 0..tracks.len() {
            if tracks[i].is_static {
                continue;
            }
            let candidate = sizes[i] + step;
            if candidate >= lo[i] && candidate <= hi[i] {
                sizes[i] = candidate;
                applied = true;
                // Re-check the running total after each unit so we stop exactly
                // on target rather than overshooting.
                if sizes.iter().sum::<i32>() == target_total {
                    break;
                }
            }
        }
        if !applied {
            // No scalable track can absorb more in this direction: the target
            // is infeasible under the clamps. Stop at the nearest feasible sum
            // rather than looping forever.
            break;
        }
    }

    sizes
        .iter()
        .map(|&s| u16::try_from(s.max(0)).unwrap_or(u16::MAX))
        .collect()
}

/// What fitting needs of a custom window: what its cells reach, and
/// whether a cell grows with it across and down.
pub struct Custom {
    /// The least columns and rows that hold every cell, frame and all.
    pub least: (u16, u16),
    /// Whether a cell grows with it across, and down.
    pub grows: (bool, bool),
}

impl Custom {
    /// Fitting's view of `def`, when it is a custom window.
    #[must_use]
    pub fn of(def: &WindowDef) -> Option<Self> {
        let WindowDef::Custom { base, data } = def else {
            return None;
        };
        let (framed_across, framed_down) = frame(def);
        let inside = (
            base.cols.get().saturating_sub(framed_across),
            base.rows.get().saturating_sub(framed_down),
        );
        let mut least = (0_u16, 0_u16);
        let mut grows = (false, false);
        for cell in data
            .cells
            .iter()
            .filter(|cell| cell.base().visibility.is_shown())
        {
            let ((col, cols), (row, rows)) = (across(cell), down(cell));
            let (right, bottom) = (col.saturating_add(cols), row.saturating_add(rows));
            least = (least.0.max(right), least.1.max(bottom));
            let stretches = stretches(cell);
            grows.0 |= stretches && right >= inside.0;
            grows.1 |= stretches && bottom >= inside.1;
        }
        Some(Self {
            least: (
                least.0.saturating_add(framed_across),
                least.1.saturating_add(framed_down),
            ),
            grows,
        })
    }
}

/// The columns and rows `def`'s frame takes.
fn frame(def: &WindowDef) -> (u16, u16) {
    let base = def.base();
    if !base.show_border {
        return (0, 0);
    }
    let sides = &base.border_sides;
    (
        u16::from(sides.left) + u16::from(sides.right),
        u16::from(sides.top) + u16::from(sides.bottom),
    )
}

/// Whether a cell on a custom window's edge grows with it: not one drawn
/// at its own size, as a compass, the doll, an indicator or a bar.
#[must_use]
pub fn stretches(cell: &WindowDef) -> bool {
    !matches!(
        cell.widget_type(),
        "compass"
            | "injury_doll"
            | "dashboard"
            | "indicator"
            | "countdown"
            | "progress"
            | "hand"
            | "minivitals"
            | "spacer"
    )
}

/// The least size a widget type is given, columns and rows.
fn widget_min_size(widget_type: &str) -> (u16, u16) {
    match widget_type {
        "indicator" => (2, 1),
        "progress" | "countdown" | "hands" | "hand" => (10, 1),
        "compass" => (13, 5),
        "map" => (10, 5),
        "injury_doll" => (20, 10),
        "dashboard" => (15, 3),
        // A card is ~140pt wide and stacks several bars; below this the
        // cards clip rather than wrap.
        "multiaccount" => (24, 6),
        "command_input" | "quickbar" | "hotkeybar" => (20, 1),
        "dialogpanel" => (14, 4),
        // The perspective floor needs real area before cards read.
        "creaturefield" => (30, 8),
        // Spacers are pure layout padding (1x1 minimum).
        "spacer" => (1, 1),
        _ => (5, 3), // text, room, tabbed, etc.
    }
}

/// `windows`, arranged for a terminal `from`, fitted to one `to`: the
/// difference shared out, every window kept on the screen.
pub fn resize(windows: &mut [WindowDef], from: (u16, u16), to: (u16, u16)) {
    let width_delta = i32::from(to.0) - i32::from(from.0);
    let height_delta = i32::from(to.1) - i32::from(from.1);
    if width_delta == 0 && height_delta == 0 {
        return;
    }

    // Categorize widgets by scaling behavior
    let mut static_both = HashSet::new();
    let mut static_height = HashSet::new();
    let mut static_width = HashSet::new();
    for window_def in windows.iter().filter(|w| w.base().visibility.is_shown()) {
        let base = window_def.base();
        if let Some(custom) = Custom::of(window_def) {
            // A custom window grows only where a cell grows with it.
            if !custom.grows.1 {
                static_height.insert(base.name.clone());
            }
            if !custom.grows.0 {
                static_width.insert(base.name.clone());
            }
            continue;
        }
        match window_def.widget_type() {
            "indicator" => {
                static_both.insert(base.name.clone());
            }
            "progress" | "countdown" | "hands" | "hand" | "left" | "right" | "spell"
            | "lefthand" | "righthand" | "spellhand" | "command_input" => {
                static_height.insert(base.name.clone());
            }
            _ => {}
        }
    }

    let arranged = places(windows, down);
    apply_height_resize(windows, height_delta, (&static_both, &static_height));
    settle(windows, &arranged, (down, across), |base, row| {
        base.row = Row::new(row);
    });
    let arranged = places(windows, across);
    let static_width: HashSet<String> = static_width.union(&static_both).cloned().collect();
    apply_width_resize(windows, width_delta, &static_width);
    settle(windows, &arranged, (across, down), |base, col| {
        base.col = Col::new(col);
    });

    // Safety net: no window may extend past the terminal edge. Pull such a
    // window back on screen WITHOUT resizing it (max origin = terminal - size,
    // saturating), so a fixed-height input keeps its size. This never moves a
    // window that already fits.
    for window_def in windows
        .iter_mut()
        .filter(|w| w.base().visibility.is_shown())
    {
        let base = window_def.base_mut();
        let max_col = Col::new(to.0) - base.cols;
        let max_row = Row::new(to.1) - base.rows;
        base.col = base.col.min(max_col);
        base.row = base.row.min(max_row);
    }
}

/// A window's start and size along one axis.
type Place = fn(&WindowDef) -> (u16, u16);

/// Each shown window's start and size along an axis, by `place`, by name.
fn places(
    windows: &[WindowDef],
    place: fn(&WindowDef) -> (u16, u16),
) -> HashMap<String, (u16, u16)> {
    windows
        .iter()
        .filter(|w| w.base().visibility.is_shown())
        .map(|w| (w.base().name.clone(), place(w)))
        .collect()
}

/// Every window, its size along an axis shared out, placed along it: after
/// each window that ended at or before where it started as `arranged` and
/// shares some of its line across, the gap between kept; where it was,
/// when none did. Windows that overlapped as arranged still overlap; none
/// that did not are made to, whichever line placed them first.
fn settle(
    windows: &mut [WindowDef],
    arranged: &HashMap<String, (u16, u16)>,
    (along, cross): (Place, Place),
    put: fn(&mut super::vellum_schema::WindowBase, u16),
) {
    let mut order: Vec<usize> = (0..windows.len())
        .filter(|at| arranged.contains_key(windows[*at].name()))
        .collect();
    order.sort_by_key(|at| {
        arranged
            .get(windows[*at].name())
            .map_or(0, |(start, _)| *start)
    });
    // Each placed: where it ended as arranged, where it ends now, and the
    // line it takes across.
    let mut placed: Vec<(u16, u16, (u16, u16))> = Vec::new();
    for at in order {
        let Some(&(start, _)) = arranged.get(windows[at].name()) else {
            continue;
        };
        let (cross_start, cross_size) = cross(&windows[at]);
        let cross_end = cross_start.saturating_add(cross_size);
        let new_start = placed
            .iter()
            .filter(|(end, _, (from, to))| *end <= start && *from < cross_end && cross_start < *to)
            .map(|(end, now, _)| now.saturating_add(start - end))
            .max()
            .unwrap_or(start);
        put(windows[at].base_mut(), new_start);
        let (_, size) = along(&windows[at]);
        placed.push((
            start.saturating_add(arranged[windows[at].name()].1),
            new_start.saturating_add(size),
            (cross_start, cross_end),
        ));
    }
}

/// Every shown window at `at` along an axis, by `place` (its start and
/// size along it).
fn at_line(windows: &[WindowDef], at: u16, place: fn(&WindowDef) -> (u16, u16)) -> Vec<String> {
    windows
        .iter()
        .filter(|w| w.base().visibility.is_shown())
        .filter_map(|w| {
            let (start, size) = place(w);
            (start <= at && start.saturating_add(size) > at).then(|| w.base().name.clone())
        })
        .collect()
}

/// A window's place across: its column and width.
fn across(w: &WindowDef) -> (u16, u16) {
    (w.base().col.get(), w.base().cols.get())
}

/// A window's place down: its row and height.
fn down(w: &WindowDef) -> (u16, u16) {
    (w.base().row.get(), w.base().rows.get())
}

/// Apply proportional height resize, column by column.
fn apply_height_resize(
    windows: &mut [WindowDef],
    height_delta: i32,
    (static_both, static_height): (&HashSet<String>, &HashSet<String>),
) {
    if height_delta == 0 {
        return;
    }

    // Snapshot baseline rows for calculation (so repeated columns don't amplify deltas)
    let baseline_rows: HashMap<String, (u16, u16)> = windows
        .iter()
        .filter(|w| w.base().visibility.is_shown())
        .map(|w| (w.base().name.clone(), down(w)))
        .collect();

    // Find max column
    let max_col = windows
        .iter()
        .filter(|w| w.base().visibility.is_shown())
        .map(|w| {
            let (col, cols) = across(w);
            col.saturating_add(cols)
        })
        .max()
        .unwrap_or(0);

    // Track which windows have already had their delta applied
    let mut height_applied = HashSet::new();

    // Column-by-column: Calculate and immediately apply height deltas
    for current_col in 0..max_col {
        let mut windows_at_col = at_line(windows, current_col, across);
        if windows_at_col.is_empty() {
            continue;
        }

        // Sort by baseline row so proportional order matches the cascade
        // order below.
        windows_at_col.sort_by_key(|name| baseline_rows.get(name).map_or(0, |(r, _)| *r));

        let tracks: Vec<Track> = windows_at_col
            .iter()
            .map(|name| {
                let (_, base_rows) = baseline_rows.get(name).copied().unwrap_or((0, 0));
                let is_static =
                    static_both.contains(name.as_str()) || static_height.contains(name.as_str());
                let (min_c, max_c) =
                    windows
                        .iter()
                        .find(|w| w.name() == name)
                        .map_or((0, None), |w| {
                            let base = w.base();
                            let (_, min_rows) = Custom::of(w)
                                .map_or_else(|| widget_min_size(w.widget_type()), |c| c.least);
                            (base.min_rows.unwrap_or(min_rows), base.max_rows)
                        });
                Track {
                    name: name.clone(),
                    base_size: base_rows,
                    min: min_c,
                    max: max_c,
                    is_static,
                }
            })
            .collect();

        // If nothing in this column can scale, skip it.
        if tracks.iter().all(|t| t.is_static) {
            continue;
        }

        let new_sizes = distribute_1d(&tracks, height_delta);
        let col_height_deltas: HashMap<String, i32> = tracks
            .iter()
            .zip(new_sizes.iter())
            .map(|(t, &new_size)| (t.name.clone(), i32::from(new_size) - i32::from(t.base_size)))
            .collect();

        // Cascade and apply (discarding deltas for already-applied windows)
        let mut windows_at_col_with_meta: Vec<(String, u16, u16)> =
            at_line(windows, current_col, across)
                .into_iter()
                .filter_map(|name| {
                    let (orig_row, orig_rows) = baseline_rows.get(&name).copied()?;
                    Some((name, orig_row, orig_rows))
                })
                .collect();
        windows_at_col_with_meta.sort_by_key(|(_, row, _)| *row);
        // Where each window placed so far started and ended in the layout,
        // and starts and ends now. A window goes below those that ended at
        // or above where it started, the gap between kept; one that
        // overlapped another in the layout, as the dashboard lies over the
        // compass's column, stays over it rather than pushed below.
        let mut placed: Vec<(u16, u16)> = Vec::new();
        for (window_name, original_row, original_rows) in windows_at_col_with_meta {
            let original_end = original_row.saturating_add(original_rows);
            if height_applied.contains(&window_name) {
                if let Some(w) = windows.iter().find(|w| w.name() == window_name) {
                    let (row, rows) = down(w);
                    placed.push((original_end, row.saturating_add(rows)));
                }
                continue;
            }

            let assigned_delta = col_height_deltas.get(&window_name).copied().unwrap_or(0);
            let new_rows =
                u16::try_from((i32::from(original_rows) + assigned_delta).max(0)).unwrap_or(0);
            let new_row = after(&placed, original_row);

            if let Some(w) = windows.iter_mut().find(|w| w.name() == window_name) {
                let base = w.base_mut();
                base.row = Row::new(new_row);
                base.rows = Height::new(new_rows);
                height_applied.insert(window_name.clone());
            }
            placed.push((original_end, new_row.saturating_add(new_rows)));
        }
    }
}

/// Where a window that started at `start` along an axis starts now: after
/// the windows placed before it in its line that ended at or before
/// `start` as arranged (each its end as arranged and as placed), the gap
/// between kept; where it was, when none did. A window overlapping another
/// as arranged stays over it rather than pushed past it.
fn after(placed: &[(u16, u16)], start: u16) -> u16 {
    placed
        .iter()
        .filter(|(end, _)| *end <= start)
        .max_by_key(|(end, now)| (*end, *now))
        .map_or(start, |(end, now)| now.saturating_add(start - end))
}

/// Apply proportional width resize, row by row: the transpose of the
/// height pass.
fn apply_width_resize(windows: &mut [WindowDef], width_delta: i32, static_width: &HashSet<String>) {
    if width_delta == 0 {
        return;
    }

    // Snapshot baseline cols for calculation (freeze widths during distribution)
    let baseline_cols: HashMap<String, (u16, u16)> = windows
        .iter()
        .filter(|w| w.base().visibility.is_shown())
        .map(|w| (w.base().name.clone(), across(w)))
        .collect();

    // Find max row
    let max_row = windows
        .iter()
        .filter(|w| w.base().visibility.is_shown())
        .map(|w| {
            let (row, rows) = down(w);
            row.saturating_add(rows)
        })
        .max()
        .unwrap_or(0);

    // Track which windows have already had their delta applied
    let mut width_applied = HashSet::new();

    // Row-by-row: Calculate and immediately apply width deltas
    for current_row in 0..max_row {
        let mut windows_at_row = at_line(windows, current_row, down);
        if windows_at_row.is_empty() {
            continue;
        }

        windows_at_row.sort_by_key(|name| baseline_cols.get(name).map_or(0, |(c, _)| *c));

        let tracks: Vec<Track> = windows_at_row
            .iter()
            .map(|name| {
                let (_, base_cols) = baseline_cols.get(name).copied().unwrap_or((0, 0));
                let is_static = static_width.contains(name.as_str());
                let (min_c, max_c) =
                    windows
                        .iter()
                        .find(|w| w.name() == name)
                        .map_or((0, None), |w| {
                            let base = w.base();
                            let (min_cols, _) = Custom::of(w)
                                .map_or_else(|| widget_min_size(w.widget_type()), |c| c.least);
                            (base.min_cols.unwrap_or(min_cols), base.max_cols)
                        });
                Track {
                    name: name.clone(),
                    base_size: base_cols,
                    min: min_c,
                    max: max_c,
                    is_static,
                }
            })
            .collect();

        if tracks.iter().all(|t| t.is_static) {
            continue;
        }

        let new_sizes = distribute_1d(&tracks, width_delta);
        let row_width_deltas: HashMap<String, i32> = tracks
            .iter()
            .zip(new_sizes.iter())
            .map(|(t, &new_size)| (t.name.clone(), i32::from(new_size) - i32::from(t.base_size)))
            .collect();

        let mut windows_at_row_with_meta: Vec<(String, u16, u16)> =
            at_line(windows, current_row, down)
                .into_iter()
                .filter_map(|name| {
                    let (orig_col, orig_cols) = baseline_cols.get(&name).copied()?;
                    Some((name, orig_col, orig_cols))
                })
                .collect();
        windows_at_row_with_meta.sort_by_key(|(_, col, _)| *col);
        // As the height pass: each after those that ended at or before it
        // as arranged; a window spanning several rows is sized once.
        let mut placed: Vec<(u16, u16)> = Vec::new();
        for (window_name, original_col, original_cols) in windows_at_row_with_meta {
            let original_end = original_col.saturating_add(original_cols);
            if width_applied.contains(&window_name) {
                if let Some(w) = windows.iter().find(|w| w.name() == window_name) {
                    let (col, cols) = across(w);
                    placed.push((original_end, col.saturating_add(cols)));
                }
                continue;
            }

            let assigned_delta = row_width_deltas.get(&window_name).copied().unwrap_or(0);
            let new_cols =
                u16::try_from((i32::from(original_cols) + assigned_delta).max(0)).unwrap_or(0);

            let new_col = after(&placed, original_col);
            if let Some(w) = windows.iter_mut().find(|w| w.name() == window_name) {
                let base = w.base_mut();
                base.col = Col::new(new_col);
                base.cols = Width::new(new_cols);
                width_applied.insert(window_name.clone());
            }
            placed.push((original_end, new_col.saturating_add(new_cols)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(name: &str, base: u16, min: u16, max: Option<u16>, is_static: bool) -> Track {
        Track {
            name: name.to_string(),
            base_size: base,
            min,
            max,
            is_static,
        }
    }

    #[test]
    fn distribute_1d_grows_proportionally_and_conserves() {
        let tracks = vec![
            track("top", 10, 3, None, false),
            track("bottom", 14, 3, None, false),
        ];
        let out = distribute_1d(&tracks, 10);
        assert_eq!(out, vec![15, 19]);
        assert_eq!(out.iter().map(|&s| i32::from(s)).sum::<i32>(), 24 + 10);
    }

    #[test]
    fn distribute_1d_min_clamp_recouples_and_conserves() {
        let tracks = vec![
            track("top", 6, 5, None, false), // min 5
            track("bottom", 18, 3, None, false),
        ];
        let out = distribute_1d(&tracks, -12);
        assert_eq!(out, vec![5, 7]); // top stops at min 5, bottom absorbs the rest
        assert_eq!(out.iter().map(|&s| i32::from(s)).sum::<i32>(), 24 - 12);
    }

    #[test]
    fn distribute_1d_conserves_the_previously_buggy_case() {
        let tracks = vec![
            track("w0", 5, 3, None, false),
            track("w1", 8, 3, None, false),
            track("w2", 4, 3, None, false),
            track("w3", 5, 3, None, false),
        ];
        let out = distribute_1d(&tracks, -8);
        assert_eq!(out.iter().map(|&s| i32::from(s)).sum::<i32>(), 22 - 8);
        assert!(out.iter().all(|&s| s >= 3));
    }

    #[test]
    fn distribute_1d_max_clamp_on_grow_conserves() {
        let tracks = vec![
            track("cap", 10, 3, Some(12), false), // capped at 12
            track("rest", 14, 3, None, false),
        ];
        let out = distribute_1d(&tracks, 20);
        assert_eq!(out, vec![12, 32]);
        assert_eq!(out.iter().map(|&s| i32::from(s)).sum::<i32>(), 24 + 20);
    }

    #[test]
    fn distribute_1d_static_track_never_changes() {
        let tracks = vec![
            track("ind", 1, 1, None, true), // static
            track("body", 23, 3, None, false),
        ];
        let out = distribute_1d(&tracks, 10);
        assert_eq!(out[0], 1); // static unchanged
        assert_eq!(out[1], 33); // scalable absorbs the whole delta
    }

    #[test]
    fn distribute_1d_infeasible_target_stops_at_nearest_bound() {
        let tracks = vec![
            track("a", 10, 3, None, false),
            track("b", 10, 3, None, false),
        ];
        let out = distribute_1d(&tracks, -100);
        assert_eq!(out, vec![3, 3]);
    }

    #[test]
    fn distribute_1d_zero_delta_is_identity() {
        let tracks = vec![
            track("a", 10, 3, None, false),
            track("b", 14, 3, Some(20), false),
        ];
        assert_eq!(distribute_1d(&tracks, 0), vec![10, 14]);
    }
}
