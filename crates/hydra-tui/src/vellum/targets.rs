//! Target list widget for tracking creatures in the room.
//!
//! Parses creature data from room objs component (names, IDs, statuses) and uses
//! dDBTarget dropdown to identify which creature is currently targeted.
//! Uses `ListWidget` for proper text rendering with clickable links.

use crate::vellum::support::LinkData;
use ratatui::{buffer::Buffer, layout::Rect};

/// Whether a creature is left out of the targets list
/// (`Creature::is_valid_target`), and whether it is an appendage, which the
/// footer counts though it is left out.
fn should_filter_creature(
    creature: &crate::vellum::support::Creature,
    excluded_nouns: &[String],
) -> (bool, bool) {
    let body_part = creature.is_body_part();
    (!creature.is_valid_target(excluded_nouns), body_part)
}

/// The creatures in the room that can be attacked, the one targeted
/// marked, a bar each.
pub struct Targets {
    widget: super::list_widget::ListWidget,
    count: u32,
    base_title: String,
    /// Track current target for highlighting
    current_target: String,
    /// Generation counter for change detection
    generation: u64,
    /// Cached creature IDs for change detection (comma-joined)
    creature_ids_cache: String,
    /// Cached target IDs for change detection (comma-joined)
    target_ids_cache: String,
    /// Color for the target indicator on current target (applied to text color)
    indicator_color: Option<String>,
    /// Count of filtered body parts (arms, tentacles, etc.)
    body_part_count: u32,
    /// Whether to show body part count on bottom border
    show_body_part_count: bool,
    /// Border color for rendering body part count (from theme)
    border_color: Option<ratatui::style::Color>,
}

impl Targets {
    /// A list titled `title`, empty.
    #[must_use]
    pub fn new(title: &str) -> Self {
        Self {
            widget: super::list_widget::ListWidget::new(title),
            count: 0,
            base_title: title.to_string(),
            current_target: String::new(),
            generation: 0,
            creature_ids_cache: String::new(),
            target_ids_cache: String::new(),
            indicator_color: None,
            body_part_count: 0,
            show_body_part_count: false,
            border_color: None,
        }
    }

    /// Set whether to show body part count on bottom border
    pub fn set_show_body_part_count(&mut self, show: bool) {
        self.show_body_part_count = show;
    }

    /// Set the color for the target indicator (►) on current target
    pub fn set_indicator_color(&mut self, color: Option<String>) {
        self.indicator_color = color;
    }

    /// Set the border color (used for body part count display)
    pub fn set_border_color(&mut self, color: Option<String>) {
        self.border_color = color.and_then(|c| crate::vellum::support::parse_hex_color(&c).ok());
    }

    /// The list rebuilt from the room's creatures: those `<crtrStatus>` says
    /// are hostile, less the dead, the animated and the appendages, the one
    /// `current_target` names marked. `target_ids` tells only whether the
    /// game's target list changed. Whether what is drawn changed.
    pub fn update_from_state(
        &mut self,
        room_creatures: &[crate::vellum::support::Creature],
        current_target: &str,
        target_ids: &[String],
        config: &crate::vellum::support::TargetListConfig,
        widget_width: u16,
        per_window_status_position: Option<&str>,
    ) -> bool {
        // Build cache strings for comparison (cache_key covers statuses and
        // boss flags so <crtrStatus> updates trigger a rebuild)
        let new_creature_ids: String = room_creatures
            .iter()
            .map(super::support::Creature::cache_key)
            .collect::<Vec<_>>()
            .join(",");
        let new_target_ids: String = target_ids.join(",");
        let new_count = u32::try_from(room_creatures.len()).unwrap_or(u32::MAX);

        // Quick check: if all caches match, no change needed
        if self.creature_ids_cache == new_creature_ids
            && self.target_ids_cache == new_target_ids
            && self.current_target == current_target
            && self.count == new_count
        {
            return false;
        }

        // Update caches
        self.creature_ids_cache = new_creature_ids;
        self.target_ids_cache = new_target_ids;

        self.widget.clear();
        self.count = 0;
        self.body_part_count = 0;
        self.current_target = current_target.to_string();

        for creature in room_creatures {
            // Only the hostile, as `<crtrStatus>` says: one it has said
            // nothing of is left out until it does. The game's target list
            // goes stale, so it does not decide.
            if !creature.flags.as_ref().is_some_and(|f| f.hostile) {
                continue;
            }

            // Less the dead and gone, the animated, the appendages and the
            // nouns the settings leave out.
            let (should_filter, is_body_part) =
                should_filter_creature(creature, &config.excluded_nouns);
            if is_body_part {
                self.body_part_count += 1;
            }
            if should_filter {
                continue;
            }

            // The target, by its id (`#209852066`), not its name.
            let is_current = creature.id == current_target;

            // The width less a border and a margin each side.
            let available_width = widget_width.saturating_sub(4) as usize;

            // Its statuses, several at once from `<crtrStatus>` ("[stu,prn]"),
            // each by its abbreviation in the settings, else cut to three.
            let status_text = status_text(creature, config);
            let base_name = shown_name(creature, status_text.as_deref(), available_width, config);

            // Build final display name with status positioned according to config
            // Per-window setting overrides global config if set
            let effective_status_position =
                per_window_status_position.unwrap_or(config.status_position.as_str());
            let display_name = if let Some(ref status) = status_text {
                if effective_status_position == "start" {
                    format!("{status} {base_name}")
                } else {
                    // Default: "end"
                    format!("{base_name} {status}")
                }
            } else {
                base_name.clone()
            };

            // Build LinkData for clickable targeting
            // - exist_id: ID without # prefix (e.g., "209852066")
            // - noun: Use parsed noun or fallback to last word
            // - text: full creature name
            let exist_id = creature.id.trim_start_matches('#').to_string();
            let link_noun = creature
                .noun
                .clone()
                .or_else(|| {
                    creature
                        .name
                        .split_whitespace()
                        .last()
                        .map(std::string::ToString::to_string)
                })
                .unwrap_or_else(|| creature.name.clone());
            let link_data = Some(LinkData {
                exist_id,
                noun: link_noun,
                text: creature.name.clone(),
                coord: None,
            });

            // Apply text color: current target wins, then boss tiers from
            // <crtrStatus> (AscensionBoss/MiniBoss, then "challenging")
            let item_text_color = if is_current {
                self.indicator_color.clone()
            } else if creature
                .flags
                .as_ref()
                .is_some_and(super::support::CreatureFlags::is_boss)
            {
                config.boss_color.clone()
            } else if creature.flags.as_ref().is_some_and(|f| f.challenging) {
                config.challenging_color.clone()
            } else {
                None
            };

            // A line drawn in the creature's own colour, as it is, its link
            // found by a click.
            self.widget
                .add_simple_line(display_name, item_text_color, link_data);

            self.count += 1;
        }

        self.generation += 1;
        self.update_title();
        true
    }

    fn update_title(&mut self) {
        if self.base_title.is_empty() {
            self.widget.set_title(String::new());
        } else {
            let title = format!("{} [{:02}]", self.base_title, self.count);
            self.widget.set_title(title);
        }
    }

    /// Its title.
    pub fn set_title(&mut self, title: &str) {
        self.base_title = title.to_string();
        self.update_title();
    }

    /// It scrolled back by `amount` lines.
    pub fn scroll_up(&mut self, amount: usize) {
        self.widget.scroll_up(amount);
    }

    /// It scrolled forward by `amount` lines.
    pub fn scroll_down(&mut self, amount: usize) {
        self.widget.scroll_down(amount);
    }

    /// Whether its border is drawn, and its style and colour.
    pub fn set_border_config(&mut self, show: bool, style: Option<String>, color: Option<String>) {
        self.widget.set_border_config(show, style, color);
    }

    /// Which of its border's edges are drawn.
    pub fn set_border_sides(&mut self, sides: crate::layout::vellum_schema::BorderSides) {
        self.widget.set_border_sides(sides);
    }

    /// The colour behind it, `#rrggbb`.
    pub fn set_background_color(&mut self, color: Option<String>) {
        self.widget.set_background_color(color);
    }

    /// Its text's colour, `#rrggbb`.
    pub fn set_text_color(&mut self, color: Option<String>) {
        self.widget.set_text_color(color);
    }

    /// Whether what is behind it shows through.
    pub fn set_transparent_background(&mut self, transparent: bool) {
        self.widget.set_transparent_background(transparent);
    }

    /// Set highlight patterns for this widget
    pub fn set_highlights(&mut self, highlights: Vec<crate::vellum::support::HighlightPattern>) {
        self.widget.set_highlights(highlights);
    }

    /// Set whether text replacement is enabled for highlights
    pub fn set_replace_enabled(&mut self, enabled: bool) {
        self.widget.set_replace_enabled(enabled);
    }

    /// It drawn into `area`.
    pub fn render(&mut self, area: Rect, buf: &mut Buffer) {
        self.widget.render(area, buf);
        self.render_body_part_count(area, buf);
    }

    /// Render body part count on bottom border if enabled and count > 0
    fn render_body_part_count(&self, area: Rect, buf: &mut Buffer) {
        use ratatui::style::{Color, Style};
        if !self.show_body_part_count || self.body_part_count == 0 {
            return;
        }

        // Only render if we have enough height for a bottom border
        if area.height < 2 {
            return;
        }

        let text = format!(" Appendages: {} ", self.body_part_count);
        let bottom_y = area.y + area.height - 1;

        // Center the text on the bottom border
        let text_len = u16::try_from(text.len()).unwrap_or(u16::MAX);
        if text_len >= area.width {
            return;
        }
        let start_x = area.x + (area.width - text_len) / 2;

        // Write the text using border color (from theme)
        let color = self.border_color.unwrap_or(Color::White);
        let style = Style::default().fg(color);
        for (i, ch) in text.chars().enumerate() {
            let x = start_x + u16::try_from(i).unwrap_or(u16::MAX);
            if x < area.x + area.width {
                buf[(x, bottom_y)].set_char(ch).set_style(style);
            }
        }
    }

    /// Handle a click at the given coordinates.
    /// Returns the target command to send if a creature was clicked (e.g., "target #209852066").
    #[must_use]
    pub fn handle_click(&self, y: u16, area: Rect) -> Option<String> {
        // Delegate to ListWidget's click handling (x=0 since ListWidget doesn't use it)
        let link = self.widget.handle_click(0, y, area)?;

        // Return the target command with the creature's ID
        Some(format!("target #{}", link.exist_id))
    }

    /// Convert mouse position to text coordinates
    #[must_use]
    pub fn mouse_to_text_coords(
        &self,
        mouse_col: u16,
        mouse_row: u16,
        window_rect: Rect,
    ) -> Option<(usize, usize)> {
        self.widget
            .mouse_to_text_coords(mouse_col, mouse_row, window_rect)
    }

    /// Extract text from a selection range
    #[must_use]
    pub fn extract_selection_text(
        &self,
        start_line: usize,
        start_col: usize,
        end_line: usize,
        end_col: usize,
    ) -> String {
        self.widget
            .extract_selection_text(start_line, start_col, end_line, end_col)
    }
}

/// A creature's statuses as the list marks them, `[stu,prn]`: each by the
/// settings' abbreviation, else its first three letters. None with none.
fn status_text(
    creature: &crate::vellum::support::Creature,
    config: &crate::vellum::support::TargetListConfig,
) -> Option<String> {
    let statuses = creature.display_statuses();
    if statuses.is_empty() {
        return None;
    }
    let abbreviated: Vec<String> = statuses
        .iter()
        .map(|status| {
            config
                .status_abbrev
                .get(&status.to_lowercase())
                .cloned()
                .unwrap_or_else(|| status.chars().take(3).collect())
        })
        .collect();
    Some(format!("[{}]", abbreviated.join(",")))
}

/// The name a creature is listed by: its noun when the settings say so
/// and its full name and its statuses do not fit in `available` columns,
/// else its full name.
fn shown_name(
    creature: &crate::vellum::support::Creature,
    status: Option<&str>,
    available: usize,
    config: &crate::vellum::support::TargetListConfig,
) -> String {
    let Some(status) = status else {
        return creature.name.clone();
    };
    if config.truncation_mode != "noun" || creature.name.len() + status.len() < available {
        return creature.name.clone();
    }
    creature
        .noun
        .clone()
        .or_else(|| creature.name.split_whitespace().last().map(str::to_owned))
        .unwrap_or_else(|| creature.name.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vellum::support::Creature;
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    fn buffer_line(buf: &Buffer, y: u16, width: u16) -> String {
        let mut line = String::new();
        for x in 0..width {
            line.push_str(buf[(x, y)].symbol());
        }
        line
    }

    // ===========================================
    // Constructor tests
    // ===========================================

    #[test]
    fn test_new_defaults() {
        let dt = Targets::new("Targets");
        assert_eq!(dt.base_title, "Targets");
        assert_eq!(dt.count, 0);
        assert!(dt.current_target.is_empty());
        assert_eq!(dt.generation, 0);
    }

    // ===========================================
    // Title tests
    // ===========================================

    #[test]
    fn test_set_title() {
        let mut dt = Targets::new("Targets");
        dt.set_title("Creatures");
        assert_eq!(dt.base_title, "Creatures");
    }

    #[test]
    fn test_update_title_with_count() {
        let mut dt = Targets::new("Targets");
        dt.count = 5;
        dt.update_title();
        // Title should include count: "Targets [05]"
    }

    #[test]
    fn test_empty_title() {
        let mut dt = Targets::new("");
        dt.count = 3;
        dt.update_title();
        // Should not panic with empty title
    }

    // ===========================================
    // Generation tests
    // ===========================================

    #[test]
    fn test_get_generation() {
        let dt = Targets::new("Targets");
        assert_eq!(dt.generation, 0);
    }

    /// A hostile creature with a `<crtrStatus>` snapshot — the only kind the
    /// widget now shows. Test helper to keep the fixtures terse.
    fn hostile(id: &str, name: &str, noun: &str) -> Creature {
        Creature {
            id: id.to_string(),
            name: name.to_string(),
            noun: Some(noun.to_string()),
            status: None,
            flags: Some(crate::vellum::support::CreatureFlags {
                hostile: true,
                ..Default::default()
            }),
        }
    }

    #[test]
    fn test_generation_increments_on_update() {
        let mut dt = Targets::new("Targets");
        let creatures = vec![hostile("123", "a goblin", "goblin")];

        let config = crate::vellum::support::TargetListConfig::default();
        let target_ids: Vec<String> = vec![];
        dt.update_from_state(&creatures, "123", &target_ids, &config, 30, None);
        assert_eq!(dt.generation, 1);
    }

    // ===========================================
    // Update from state tests
    // ===========================================

    #[test]
    fn test_update_from_state_empty() {
        let mut dt = Targets::new("Targets");
        let creatures: Vec<Creature> = vec![];
        let config = crate::vellum::support::TargetListConfig::default();
        let target_ids: Vec<String> = vec![];

        // First update with empty state matches initial widget state, so no change
        let changed = dt.update_from_state(&creatures, "", &target_ids, &config, 30, None);
        assert!(!changed);
        assert_eq!(dt.count, 0);
    }

    #[test]
    fn test_update_from_state_with_creatures() {
        let mut dt = Targets::new("Targets");
        let creatures = vec![
            hostile("1", "a kobold", "kobold"),
            hostile("2", "a goblin", "goblin"),
        ];
        let config = crate::vellum::support::TargetListConfig::default();
        let target_ids: Vec<String> = vec![];

        let changed = dt.update_from_state(&creatures, "1", &target_ids, &config, 30, None);
        assert!(changed);
        assert_eq!(dt.count, 2);
        assert_eq!(dt.current_target, "1");
    }

    #[test]
    fn test_non_hostile_creature_excluded() {
        // No `<crtrStatus>` yet: whether it is hostile is not known, so it
        // is left out.
        let mut dt = Targets::new("Targets");
        let creatures = vec![
            hostile("1", "a sea nymph", "nymph"),
            Creature {
                id: "2".to_string(),
                name: "a field rabbit".to_string(),
                noun: Some("rabbit".to_string()),
                status: None,
                flags: Some(crate::vellum::support::CreatureFlags {
                    hostile: false,
                    ..Default::default()
                }),
            },
            Creature {
                id: "3".to_string(),
                name: "a townsperson".to_string(),
                noun: Some("townsperson".to_string()),
                status: None,
                flags: None, // no snapshot yet
            },
        ];
        let config = crate::vellum::support::TargetListConfig::default();
        let target_ids: Vec<String> = vec![];

        dt.update_from_state(&creatures, "", &target_ids, &config, 30, None);
        assert_eq!(dt.count, 1, "only the hostile sea nymph should show");
    }

    #[test]
    fn test_update_from_state_no_change() {
        let mut dt = Targets::new("Targets");
        let creatures = vec![hostile("1", "a kobold", "kobold")];
        let config = crate::vellum::support::TargetListConfig::default();
        let target_ids: Vec<String> = vec![];

        dt.update_from_state(&creatures, "1", &target_ids, &config, 30, None);
        let initial_gen = dt.generation;

        // Same state again
        let changed = dt.update_from_state(&creatures, "1", &target_ids, &config, 30, None);
        assert!(!changed);
        assert_eq!(dt.generation, initial_gen); // Generation unchanged
    }

    #[test]
    fn test_update_from_state_current_target_change() {
        let mut dt = Targets::new("Targets");
        let creatures = vec![
            hostile("1", "a kobold", "kobold"),
            hostile("2", "a goblin", "goblin"),
        ];
        let config = crate::vellum::support::TargetListConfig::default();
        let target_ids: Vec<String> = vec![];

        dt.update_from_state(&creatures, "1", &target_ids, &config, 30, None);

        // Change current target
        let changed = dt.update_from_state(&creatures, "2", &target_ids, &config, 30, None);

        assert!(changed);
        assert_eq!(dt.current_target, "2");
    }

    // ===========================================
    // Clear tests
    // ===========================================

    // ===========================================
    // Scroll tests
    // ===========================================

    #[test]
    fn test_scroll_up() {
        let mut dt = Targets::new("Targets");
        // Just verify it doesn't panic
        dt.scroll_up(5);
    }

    #[test]
    fn test_scroll_down() {
        let mut dt = Targets::new("Targets");
        // Just verify it doesn't panic
        dt.scroll_down(5);
    }

    // ===========================================
    // Render tests
    // ===========================================

    #[test]
    fn test_render_status_position_start() {
        let mut dt = Targets::new("Targets");
        let config = crate::vellum::support::TargetListConfig {
            status_position: "start".to_string(),
            ..crate::vellum::support::TargetListConfig::default()
        };

        let creatures = vec![Creature {
            flags: Some(crate::vellum::support::CreatureFlags {
                hostile: true,
                statuses: vec!["stunned".to_string()],
                ..Default::default()
            }),
            ..hostile("1", "a goblin", "goblin")
        }];
        let target_ids: Vec<String> = vec![];

        dt.update_from_state(&creatures, "1", &target_ids, &config, 30, None);
        dt.set_border_config(false, None, None);

        let area = Rect::new(0, 0, 30, 1);
        let mut buf = Buffer::empty(area);
        dt.render(area, &mut buf);

        let line = buffer_line(&buf, 0, area.width);
        assert!(line.trim_end().starts_with("[stu] a goblin"));
    }

    #[test]
    fn test_render_status_position_end() {
        let mut dt = Targets::new("Targets");
        let config = crate::vellum::support::TargetListConfig {
            status_position: "end".to_string(),
            ..crate::vellum::support::TargetListConfig::default()
        };

        let creatures = vec![Creature {
            flags: Some(crate::vellum::support::CreatureFlags {
                hostile: true,
                statuses: vec!["prone".to_string()],
                ..Default::default()
            }),
            ..hostile("1", "a goblin", "goblin")
        }];
        let target_ids: Vec<String> = vec![];

        dt.update_from_state(&creatures, "1", &target_ids, &config, 30, None);
        dt.set_border_config(false, None, None);

        let area = Rect::new(0, 0, 30, 1);
        let mut buf = Buffer::empty(area);
        dt.render(area, &mut buf);

        let line = buffer_line(&buf, 0, area.width);
        assert!(line.trim_end().starts_with("a goblin [prn]"));
    }

    #[test]
    fn test_render_multiple_statuses_from_crtr_flags() {
        let mut dt = Targets::new("Targets");
        let config = crate::vellum::support::TargetListConfig::default();

        let creatures = vec![Creature {
            id: "1".to_string(),
            name: "a goblin".to_string(),
            noun: Some("goblin".to_string()),
            status: None,
            flags: Some(crate::vellum::support::CreatureFlags {
                statuses: vec!["stunned".to_string(), "prone".to_string()],
                hostile: true,
                ..Default::default()
            }),
        }];
        let target_ids: Vec<String> = vec![];

        dt.update_from_state(&creatures, "1", &target_ids, &config, 40, None);
        dt.set_border_config(false, None, None);

        let area = Rect::new(0, 0, 40, 1);
        let mut buf = Buffer::empty(area);
        dt.render(area, &mut buf);

        let line = buffer_line(&buf, 0, area.width);
        assert!(
            line.trim_end().starts_with("a goblin [stu,prn]"),
            "got: {}",
            line.trim_end()
        );
    }

    #[test]
    fn test_dead_flag_filters_creature() {
        let mut dt = Targets::new("Targets");
        let config = crate::vellum::support::TargetListConfig::default();

        // Dead via structured flags only - no "(dead)" text status
        let creatures = vec![Creature {
            id: "1".to_string(),
            name: "a sea nymph".to_string(),
            noun: Some("nymph".to_string()),
            status: None,
            flags: Some(crate::vellum::support::CreatureFlags {
                dead: true,
                ..Default::default()
            }),
        }];
        let target_ids: Vec<String> = vec![];

        dt.update_from_state(&creatures, "", &target_ids, &config, 30, None);
        assert_eq!(dt.count, 0);
    }

    #[test]
    fn test_crtr_flag_change_triggers_rebuild() {
        let mut dt = Targets::new("Targets");
        let config = crate::vellum::support::TargetListConfig::default();
        let target_ids: Vec<String> = vec![];

        let mut creatures = vec![Creature {
            id: "1".to_string(),
            name: "a goblin".to_string(),
            noun: Some("goblin".to_string()),
            status: None,
            flags: Some(crate::vellum::support::CreatureFlags {
                hostile: true,
                ..Default::default()
            }),
        }];
        dt.update_from_state(&creatures, "1", &target_ids, &config, 30, None);

        // Same id, new status snapshot: cache_key must differ -> rebuild
        creatures[0].flags.as_mut().unwrap().statuses = vec!["stunned".to_string()];
        let changed = dt.update_from_state(&creatures, "1", &target_ids, &config, 30, None);
        assert!(changed);
    }

    #[test]
    fn test_render_uses_noun_when_width_is_limited() {
        let mut dt = Targets::new("Targets");
        let config = crate::vellum::support::TargetListConfig {
            truncation_mode: "noun".to_string(),
            ..crate::vellum::support::TargetListConfig::default()
        };

        let creatures = vec![Creature {
            flags: Some(crate::vellum::support::CreatureFlags {
                hostile: true,
                statuses: vec!["stunned".to_string()],
                ..Default::default()
            }),
            ..hostile("1", "a muddy hog", "hog")
        }];
        let target_ids: Vec<String> = vec![];

        dt.update_from_state(&creatures, "1", &target_ids, &config, 12, None);
        dt.set_border_config(false, None, None);

        let area = Rect::new(0, 0, 30, 1);
        let mut buf = Buffer::empty(area);
        dt.render(area, &mut buf);

        let line = buffer_line(&buf, 0, area.width);
        assert!(line.trim_end().starts_with("hog [stu]"));
    }
}
