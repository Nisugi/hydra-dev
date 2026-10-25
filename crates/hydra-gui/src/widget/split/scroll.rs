//! A key's scroll: asked of a widget by its id, and done as it is next
//! drawn, by the split or by any widget that scrolls.

use egui::{Id, vec2};

/// A scroll a key asked of the window in use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scroll {
    /// Back a page, to older lines.
    PageUp,
    /// Forward a page.
    PageDown,
    /// Back a line.
    LineUp,
    /// Forward a line.
    LineDown,
    /// To the oldest line kept.
    Top,
    /// To the newest line.
    Bottom,
    /// Back this many points, or forward for fewer than none: a
    /// controller's stick, scrolling.
    By(i32),
}

/// Where a widget's asked scroll is kept until it is drawn.
pub(super) const ASKED: &str = "keyed-scroll";

/// Ask the widget whose id is `id` to scroll, as it is next drawn.
pub(crate) fn ask(context: &egui::Context, id: Id, scroll: Scroll) {
    context.data_mut(|data| data.insert_temp(id.with(ASKED), scroll));
}

/// The scroll asked of the widget whose id is `id`, taken.
pub(crate) fn asked(ui: &egui::Ui, id: Id) -> Option<Scroll> {
    ui.data_mut(|data| {
        let asked = data.get_temp::<Scroll>(id.with(ASKED));
        data.remove::<Scroll>(id.with(ASKED));
        asked
    })
}

/// A line's height and a page's, in `ui`'s text, for a pane `height` tall:
/// a page keeps a line of the last in sight.
pub(super) fn steps(ui: &egui::Ui, height: f32) -> (f32, f32) {
    let line = ui.text_style_height(&egui::TextStyle::Body) + ui.spacing().item_spacing.y;
    (line, (height - line).max(line))
}

/// A body of lines, not split, scrolled as a key asked: inside its
/// scrolling area, before its lines are added (`Top` and the steps), or
/// after (`Bottom`).
pub(crate) fn keyed(ui: &mut egui::Ui, scroll: Option<Scroll>, add: impl FnOnce(&mut egui::Ui)) {
    let (line, page) = steps(ui, ui.clip_rect().height());
    let by = match scroll {
        Some(Scroll::PageUp) => page,
        Some(Scroll::PageDown) => -page,
        Some(Scroll::LineUp) => line,
        Some(Scroll::LineDown) => -line,
        #[expect(clippy::cast_precision_loss, reason = "a few points a frame")]
        Some(Scroll::By(points)) => points as f32,
        Some(Scroll::Top | Scroll::Bottom) | None => 0.0,
    };
    if scroll == Some(Scroll::Top) {
        ui.scroll_to_cursor(Some(egui::Align::TOP));
    } else if by != 0.0 {
        ui.scroll_with_delta_animation(vec2(0.0, by), egui::style::ScrollAnimation::none());
    }
    add(ui);
    if scroll == Some(Scroll::Bottom) {
        ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
    }
}

/// Where each line of a pane starts, from the top of its content: what
/// keeps the top pane on its lines as old ones are dropped.
///
/// **Only the lines near the view are drawn** ([`Self::line`]). A story
/// keeps a thousand lines, and laying every one out every frame is most of
/// a frame's work; a line drawn once is known by its height, and while it
/// is well out of sight only that room is kept for it. Every line is drawn
/// while text is selected, since a copy takes only what is drawn.
#[derive(Debug)]
pub(crate) struct Tops {
    /// The content's top on screen, when the pane began.
    origin: f32,
    /// Where each line kept starts, in order.
    pub(super) ys: Vec<f32>,
    /// Its pane is the one the player scrolls: the one, or the top.
    player: bool,
    /// What it remembers of its lines' heights, and where it keeps them.
    heights: Heights,
    heights_id: egui::Id,
    /// Lines out of sight may be left undrawn: no text is selected.
    may_skip: bool,
    /// What each line's id is made under: the same for the one pane and the
    /// top, so a selection begun in the one goes on in the top as the
    /// widget splits under a drag.
    lines: egui::Id,
}

/// Each line's height by its number, at one width and one size of text: a
/// change to either lays every line out anew.
#[derive(Clone, Debug, Default)]
struct Heights {
    width: f32,
    row: f32,
    /// What else lays a line out: the line spacing and the wrap, hashed.
    look: u64,
    /// The widget's own look (times, wrapping), hashed.
    widget: u64,
    of: std::collections::HashMap<u64, f32>,
    /// The lowest number drawn or kept this frame: lines below it are gone.
    lowest: Option<u64>,
}

/// What else lays a line out, hashed: the line spacing, the wrap, and the
/// story's font and the monospace one as well as the body's -- the game's
/// lines are drawn in the story's, its tables in the monospace one, each
/// sized on its own.
fn look_of(ui: &egui::Ui) -> u64 {
    let story = crate::theme::story_font(ui.style());
    let mono = egui::TextStyle::Monospace.resolve(ui.style());
    egui::util::hash((
        ui.spacing().item_spacing.y.to_bits(),
        format!("{:?}", ui.wrap_mode()),
        format!("{story:?}"),
        format!("{mono:?}"),
    ))
}

impl Tops {
    /// Marks from the top of `ui`'s content, in the pane the player
    /// scrolls (`player`) or the other.
    pub(super) fn at(ui: &egui::Ui, player: bool, lines: egui::Id) -> Self {
        let heights_id = ui.id().with("heights");
        let width = ui.available_width();
        let row = ui.text_style_height(&egui::TextStyle::Body);
        let mut heights: Heights = ui
            .data_mut(|data| data.get_temp(heights_id))
            .unwrap_or_default();
        let look = look_of(ui);
        if (heights.width - width).abs() > 0.5
            || (heights.row - row).abs() > 0.01
            || heights.look != look
        {
            heights = Heights {
                width,
                row,
                look,
                ..Heights::default()
            };
        }
        heights.lowest = None;
        let selecting = ui
            .ctx()
            .with_plugin(
                |selection: &mut egui::text_selection::LabelSelectionState| {
                    selection.has_selection()
                },
            )
            .unwrap_or(false);
        Self {
            origin: ui.cursor().top(),
            ys: Vec::new(),
            player,
            heights,
            heights_id,
            may_skip: !selecting,
            lines,
        }
    }

    /// The id line `number` is drawn under: the line's own, whichever pane
    /// the player scrolls draws it, so a selection is kept as the widget
    /// splits or comes back to one pane.
    pub(crate) fn line_id(&self, number: u64) -> egui::Id {
        self.lines.with(number)
    }

    /// The widget's own look, `look`: a change to it lays every line out
    /// anew, since a time before each line, or wrapping, changes its height.
    pub(crate) fn look(&mut self, look: &impl std::hash::Hash) {
        let widget = egui::util::hash(look);
        if self.heights.widget != widget {
            self.heights.of.clear();
            self.heights.widget = widget;
        }
    }

    /// Draw line `number` with `draw`; or, when it has been drawn before at
    /// this width, `skip` allows it, and it is more than a view's height out
    /// of sight, keep only its room.
    pub(crate) fn line(
        &mut self,
        ui: &mut egui::Ui,
        number: u64,
        skip: bool,
        draw: impl FnOnce(&mut egui::Ui),
    ) {
        self.heights.lowest = Some(self.heights.lowest.map_or(number, |low| low.min(number)));
        let top = ui.cursor().top();
        let view = ui.clip_rect();
        if self.may_skip
            && skip
            && let Some(&height) = self.heights.of.get(&number)
            && (top + height < view.top() - view.height() || top > view.bottom() + view.height())
        {
            ui.add_space(height);
            return;
        }
        draw(ui);
        self.heights.of.insert(number, ui.cursor().top() - top);
    }

    /// Keep what it learned of its lines' heights for the next frame, less
    /// the lines that are gone.
    pub(super) fn keep(mut self, ui: &egui::Ui) -> Vec<f32> {
        if let Some(lowest) = self.heights.lowest {
            self.heights.of.retain(|number, _| *number >= lowest);
        }
        let (id, heights) = (self.heights_id, self.heights);
        ui.data_mut(|data| data.insert_temp(id, heights));
        self.ys
    }

    /// Whether its pane is the one the player scrolls.
    pub(crate) fn player(&self) -> bool {
        self.player
    }

    /// The next line kept starts here, drawn or not.
    pub(crate) fn mark(&mut self, ui: &egui::Ui) {
        self.ys.push(ui.cursor().top() - self.origin);
    }
}

#[cfg(test)]
mod look_tests {
    /// The story's font sizes the game's lines: a change to it alone lays
    /// every line out anew.
    #[test]
    fn the_monospace_font_is_part_of_the_look() {
        let looks: Vec<u64> = [12.0, 24.0]
            .into_iter()
            .map(|size| {
                let look = std::cell::Cell::new(0);
                let mut harness = egui_kittest::Harness::new_ui(|ui| {
                    ui.style_mut()
                        .text_styles
                        .insert(egui::TextStyle::Monospace, egui::FontId::monospace(size));
                    look.set(super::look_of(ui));
                });
                harness.run();
                drop(harness);
                look.get()
            })
            .collect();
        assert_ne!(looks[0], looks[1]);
    }

    #[test]
    fn the_story_font_is_part_of_the_look() {
        let looks: Vec<u64> = [14.0, 28.0]
            .into_iter()
            .map(|size| {
                let look = std::cell::Cell::new(0);
                let mut harness = egui_kittest::Harness::new_ui(|ui| {
                    ui.style_mut().text_styles.insert(
                        crate::theme::story_style(),
                        egui::FontId::proportional(size),
                    );
                    look.set(super::look_of(ui));
                });
                harness.run();
                drop(harness);
                look.get()
            })
            .collect();
        assert_ne!(looks[0], looks[1]);
    }
}
