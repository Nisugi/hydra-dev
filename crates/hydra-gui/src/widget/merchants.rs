//! The Ebon Gate merchants at work, newest first: each one's name and how
//! long they stay, where they work, their announcement with its links, and
//! their rules folded under a toggle.

use egui::{Id, RichText};
use hydra_model::GameState;
use hydra_model::state::world::merchants::Merchant;
use hydra_protocol::MerchantStatus;

use super::Clicked;
use super::described::say;
use super::status::clock;

/// What it says while no merchant is at work.
pub(super) const NONE: &str = "No Ebon Gate merchants working right now.";

/// The merchants at work in `state`, newest first; a click on a link is the
/// link's when `own`, the window's own character's, and another's only
/// shows.
pub(super) fn merchants(
    ui: &mut egui::Ui,
    id: Id,
    state: Option<&GameState>,
    own: bool,
) -> Option<Clicked> {
    let Some(state) = state else {
        ui.weak("Ebon Gate merchants unknown");
        return None;
    };
    let now = state.game_time_now();
    let mut at_work: Vec<&Merchant> = state.world.merchants.at_work(now).collect();
    // Newest first: by the second the game gave, else when it was heard.
    at_work.sort_by_key(|merchant| std::cmp::Reverse(merchant.time.or(merchant.since)));
    listed(ui, id, &at_work, now, own)
}

/// `merchants`, in the order given, at server second `now`; or that none
/// is at work.
pub(super) fn listed(
    ui: &mut egui::Ui,
    id: Id,
    merchants: &[&Merchant],
    now: Option<u32>,
    own: bool,
) -> Option<Clicked> {
    if merchants.is_empty() {
        ui.weak(NONE);
        return None;
    }
    let mut clicked = None;
    for (at, merchant) in merchants.iter().enumerate() {
        if at > 0 {
            ui.separator();
        }
        let id = id.with(("merchant", merchant.name.to_lowercase()));
        let here = one(ui, id, merchant, now, own);
        clicked = clicked.or(here);
    }
    clicked
}

/// One merchant: their name, a word the game used that Hydra does not
/// know, and the time they have left; where they work; what they said;
/// and their rules, folded.
fn one(
    ui: &mut egui::Ui,
    id: Id,
    merchant: &Merchant,
    now: Option<u32>,
    own: bool,
) -> Option<Clicked> {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(&merchant.name).strong());
        if let MerchantStatus::Other(word) = &merchant.status
            && !word.is_empty()
        {
            ui.weak(word);
        }
        if let Some(left) = now
            .zip(merchant.expires_at)
            .map(|(now, at)| at.saturating_sub(now))
        {
            ui.weak(format!("{} left", clock(left)));
        }
    });
    if let Some(room) = &merchant.room {
        ui.label(room);
    }
    let mut clicked = None;
    if !merchant.announcement.is_empty() {
        clicked = say(ui, &hydra_ui::styled(&merchant.announcement.runs), own);
    }
    // What a word Hydra does not know came with, when it is not the
    // announcement again.
    if matches!(merchant.status, MerchantStatus::Other(_))
        && !merchant.said.is_empty()
        && merchant.said != merchant.announcement
    {
        let here = say(ui, &hydra_ui::styled(&merchant.said.runs), own);
        clicked = clicked.or(here);
    }
    if !merchant.rules.is_empty() {
        egui::CollapsingHeader::new("Rules")
            .id_salt(id.with("rules"))
            .show(ui, |ui| {
                let here = say(ui, &hydra_ui::styled(&merchant.rules.runs), own);
                clicked = clicked.take().or(here);
            });
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;
    use hydra_protocol::Parser;
    use hydra_ui::RunLink;

    /// What the game said of two merchants: a tinker with a link and rules,
    /// and a baker with only where she works.
    const TOLD: [&str; 3] = [
        r#"<egMerchant name="Gnomish Tinker" room="Moorlyn, Hotel Lawn" status="start" time="1791000100">Wares for sale: <a exist="123" noun="trinkets">trinkets</a></egMerchant>"#,
        r#"<egMerchant name="Gnomish Tinker" status="rules">One purchase each.</egMerchant>"#,
        r#"<egMerchant name="Baker" room="Fate's Holding" status="start" time="1791000000"/>"#,
    ];

    /// The merchants a state told [`TOLD`] keeps, newest first, as the
    /// widget orders them; the tinker staying 1:59:00 from second 1000 and
    /// the baker 25:00.
    fn merchants() -> Vec<Merchant> {
        let mut state = GameState::default();
        for line in TOLD {
            for frame in Parser::new().parse_line(line) {
                state.apply(&frame);
            }
        }
        let mut kept: Vec<Merchant> = state.world.merchants.at_work(None).cloned().collect();
        kept.sort_by_key(|merchant| std::cmp::Reverse(merchant.time.or(merchant.since)));
        for (merchant, left) in kept.iter_mut().zip([7_140, 1_500]) {
            merchant.expires_at = Some(1_000 + left);
        }
        kept
    }

    /// The merchants drawn at second 1000, as `own` or another's; what a
    /// click on the tinker's link did.
    fn drawn(own: bool) -> Harness<'static, Option<Clicked>> {
        let kept = merchants();
        let mut harness = Harness::builder().with_size((320.0, 220.0)).build_ui_state(
            move |ui, clicked: &mut Option<Clicked>| {
                let refs: Vec<&Merchant> = kept.iter().collect();
                if let Some(now) = listed(ui, Id::new("merchants"), &refs, Some(1_000), own) {
                    *clicked = Some(now);
                }
            },
            None,
        );
        harness.run();
        harness
    }

    /// Each merchant says who, how long, where and what; the rules open on
    /// a click; and with none at work, it says so.
    #[test]
    fn each_merchant_says_who_where_and_how_long() {
        let mut harness = drawn(true);
        for label in [
            "Gnomish Tinker",
            "1:59:00 left",
            "Moorlyn, Hotel Lawn",
            "Wares for sale: trinkets",
            "Rules",
            "Baker",
            "25:00 left",
            "Fate's Holding",
        ] {
            assert!(harness.query_by_label(label).is_some(), "{label}");
        }
        assert!(
            harness.query_by_label("One purchase each.").is_none(),
            "folded"
        );
        harness.get_by_label("Rules").click();
        harness.run();
        assert!(
            harness.query_by_label("One purchase each.").is_some(),
            "opened"
        );

        let none = Harness::builder().with_size((320.0, 60.0)).build_ui(|ui| {
            let _ = listed(ui, Id::new("none"), &[], Some(1_000), true);
        });
        assert!(none.query_by_label(NONE).is_some());
    }

    /// The tinker's link is a link: a click is the window's own character's,
    /// and another's only shows.
    #[test]
    fn an_announcements_link_is_a_link() {
        let clicked = |own: bool| {
            let mut harness = drawn(own);
            let at = harness
                .get_by_label("Wares for sale: trinkets")
                .rect()
                .right_center()
                - egui::vec2(8.0, 0.0);
            let button = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            harness.hover_at(at);
            harness.step();
            harness.event(button(true));
            harness.step();
            harness.event(button(false));
            harness.run();
            harness.state().clone()
        };
        let Some(Clicked::Link(link, _)) = clicked(true) else {
            panic!("a link clicked");
        };
        assert_eq!(
            link,
            RunLink::Object {
                exist: "123".to_owned(),
                noun: "trinkets".to_owned(),
                coord: None,
            }
        );
        assert_eq!(clicked(false), None, "another's only shows");
    }

    /// The widget as a player sees it, compared with the committed image.
    #[test]
    fn the_merchants_as_drawn() {
        let kept = merchants();
        let mut harness = Harness::builder()
            .with_size((320.0, 200.0))
            .renderer(crate::test_gpu::renderer())
            .build_ui(move |ui| {
                let refs: Vec<&Merchant> = kept.iter().collect();
                let _ = listed(ui, Id::new("merchants"), &refs, Some(1_000), true);
            });
        harness.run();
        crate::fixture::picture(&mut harness, "ebon_gate_merchants");
    }
}
