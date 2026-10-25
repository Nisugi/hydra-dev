//! An Ebon Gate merchant opening for business, called to the player's
//! attention as Hydra's General page says: a banner in the window of each
//! character the game tells, and a notification from the computer once,
//! however many characters it tells.
//!
//! The game tells every character logged in of the same merchant, each on
//! its own connection, so the notification is made by the first of them to
//! hear it and let go of for the rest ([`ONCE`]). An opening is the
//! merchant's name and the second the game gave it, so the same merchant
//! opening again later is told again.

use std::time::Duration;

use hydra_protocol::frame::{EbonGateMerchant, MerchantStatus};
use hydra_ui::story::Call;

use crate::Highlights;
use crate::seat::Seat;

/// How long one merchant's opening, told to one character, is the same
/// opening told to another.
pub const ONCE: Duration = Duration::from_mins(10);

/// What a merchant's opening says: their announcement, or where they work,
/// or that they are open.
#[must_use]
pub fn told(said: &EbonGateMerchant) -> String {
    let announced = said.text.plain();
    let words = announced.trim();
    let words = if !words.is_empty() {
        words.to_owned()
    } else if said.room.is_empty() {
        "Now open.".to_owned()
    } else {
        format!("Now working in {}.", said.room)
    };
    format!("Ebon Gate merchant {}: {words}", said.name)
}

/// `said`, heard by `seat`: when it opens a merchant, the banner in its
/// window and the notification, each as Hydra's General page says. While the
/// highlights are hushed (`Highlights::hush_for`), the notification is let
/// go of, as a highlight's is.
pub(crate) fn heard(seat: &Seat, said: &EbonGateMerchant, highlights: &Highlights) {
    if said.status != MerchantStatus::Start || said.name.is_empty() {
        return;
    }
    let words = told(said);
    if highlights.merchant_notices() && !highlights.hushed() {
        let key = format!(
            "egMerchant:{}:{}",
            said.name.to_lowercase(),
            said.time.unwrap_or_default()
        );
        highlights.call_once(
            &key,
            ONCE,
            &seat.name,
            Call {
                name: "Ebon Gate merchant".to_owned(),
                sound: None,
                volume: None,
                notify: Some(words.clone()),
                push: None,
                speak: None,
                rumble: None,
            },
        );
    }
    if highlights.merchant_banners() {
        seat.story().alert(words);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hydra_protocol::{Frame, Parser};

    fn said(line: &str) -> EbonGateMerchant {
        Parser::new()
            .parse_line(line)
            .into_iter()
            .find_map(|frame| match frame {
                Frame::EbonGateMerchant(said) => Some(said),
                _ => None,
            })
            .expect("a merchant")
    }

    /// An opening says the announcement; without one, where; without
    /// that, that the merchant is open.
    #[test]
    fn an_opening_says_what_the_game_said() {
        assert_eq!(
            told(&said(
                r#"<egMerchant name="Tinker" room="Hotel Lawn" status="start"> Wares <a exist="1" noun="gear">gear</a>! </egMerchant>"#
            )),
            "Ebon Gate merchant Tinker: Wares gear!"
        );
        assert_eq!(
            told(&said(
                r#"<egMerchant name="Tinker" room="Hotel Lawn" status="start"/>"#
            )),
            "Ebon Gate merchant Tinker: Now working in Hotel Lawn."
        );
        assert_eq!(
            told(&said(r#"<egMerchant name="Tinker" status="start"/>"#)),
            "Ebon Gate merchant Tinker: Now open."
        );
    }

    /// Highlights whose desk keeps what it is handed, and what it was.
    fn desk() -> (
        Highlights,
        std::sync::Arc<std::sync::Mutex<Vec<crate::Called>>>,
    ) {
        let highlights = Highlights::default();
        let handed = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let kept = std::sync::Arc::clone(&handed);
        highlights.start_desk(move || {
            std::sync::Arc::new(move |called| {
                kept.lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(called);
            })
        });
        (highlights, handed)
    }

    fn banners(seat: &Seat) -> Vec<String> {
        seat.story()
            .alerts_at(std::time::Instant::now())
            .into_iter()
            .map(|(_, text)| text.to_owned())
            .collect()
    }

    /// Two characters told of one opening: a banner in each one's window,
    /// one notification between them; and nothing for rules or a stop.
    #[test]
    fn an_opening_is_a_banner_each_and_one_notification() {
        let (highlights, handed) = desk();
        let (ashryn, _) = Seat::idle(1, "Ashryn");
        let (dicate, _) = Seat::idle(2, "Dicate");
        let opened =
            said(r#"<egMerchant name="Tinker" status="start" time="900">Wares!</egMerchant>"#);
        heard(&ashryn, &opened, &highlights);
        heard(&dicate, &opened, &highlights);
        assert_eq!(banners(&ashryn), ["Ebon Gate merchant Tinker: Wares!"]);
        assert_eq!(banners(&dicate), ["Ebon Gate merchant Tinker: Wares!"]);
        let notified: Vec<(String, Option<String>)> = handed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .map(|called| (called.character.clone(), called.call.notify.clone()))
            .collect();
        assert_eq!(
            notified,
            [(
                "Ashryn".to_owned(),
                Some("Ebon Gate merchant Tinker: Wares!".to_owned())
            )],
            "the first to hear it"
        );

        let (cook, _) = Seat::idle(3, "Cook");
        heard(
            &cook,
            &said(r#"<egMerchant name="Tinker" status="rules">R</egMerchant>"#),
            &highlights,
        );
        heard(
            &cook,
            &said(r#"<egMerchant name="Tinker" status="stop"/>"#),
            &highlights,
        );
        assert!(banners(&cook).is_empty(), "only an opening");
    }

    /// Each switch off, its half is not done.
    #[test]
    fn each_switch_turns_off_its_own() {
        let (highlights, handed) = desk();
        let (ashryn, _) = Seat::idle(1, "Ashryn");
        highlights.set_merchants(false, true);
        heard(
            &ashryn,
            &said(r#"<egMerchant name="A" status="start"/>"#),
            &highlights,
        );
        assert!(banners(&ashryn).is_empty(), "no banner");
        assert_eq!(
            handed.lock().map(|handed| handed.len()).unwrap_or_default(),
            1
        );

        highlights.set_merchants(true, false);
        heard(
            &ashryn,
            &said(r#"<egMerchant name="B" status="start"/>"#),
            &highlights,
        );
        assert_eq!(banners(&ashryn).len(), 1, "a banner");
        assert_eq!(
            handed.lock().map(|handed| handed.len()).unwrap_or_default(),
            1,
            "no notification"
        );
    }
}
