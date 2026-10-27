//! *Pair*: the web page's address and the code a phone scans, in a small
//! window of its own that the Menu opens, on the hub and on every play
//! window. While the page is not served it says so, and serves it on a
//! click, as the *Web page* switch on Hydra's General page does.

use super::{App, TITLE};
use crate::sessions::Glance;

/// The Pair window's key among the windows' places.
const PAIR: &str = "pair";

/// The Pair window's native window.
fn viewport() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("pair")
}

/// The Pair window's state, which outlives a frame.
#[derive(Debug, Default)]
pub(super) struct Pairing {
    /// Whether its window is open.
    pub(super) open: bool,
    /// Its window is to be brought to the front, as it was opened.
    raise: bool,
    /// Why the page could not be served, when it could not.
    said: Option<String>,
}

impl Pairing {
    /// Open its window, at the front.
    pub(super) fn open(&mut self) {
        self.open = true;
        self.raise = true;
        self.said = None;
    }
}

/// What the Pair window asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PairAsked {
    /// The web page served.
    Serve,
    /// The window closed.
    Close,
}

/// The Pair window's inside: the address and its code where the page is
/// served at `web_at`, or that it is not and a button to serve it, with
/// `said` why it could not be; what the device does with them; and Close.
/// What was asked.
pub(crate) fn pair(
    ui: &mut egui::Ui,
    web_at: Option<&crate::WebAt>,
    said: Option<&str>,
) -> Option<PairAsked> {
    let mut asked = None;
    crate::form::head(ui, "Pair a phone or tablet", None);
    if let Some(at) = web_at {
        crate::hub::web_page(ui, at);
    } else {
        ui.label("The web page is not served, so nothing on the home network can open it.");
        if ui
            .button("Serve it")
            .on_hover_text("As the Web page switch on Hydra's General page in Settings does")
            .clicked()
        {
            asked = Some(PairAsked::Serve);
        }
    }
    if let Some(said) = said {
        ui.colored_label(ui.visuals().error_fg_color, said);
    }
    ui.add_space(8.0);
    crate::form::hint(
        ui,
        "The device plays your characters through this Hydra, which keeps running here.",
    );
    ui.add_space(4.0);
    if ui.button("Close").clicked() {
        asked = Some(PairAsked::Close);
    }
    asked
}

impl App {
    /// The Pair window, while it is open, over the web page as `glance`
    /// has it.
    pub(super) fn pair_window(&mut self, context: &egui::Context, glance: &Glance) {
        if !self.pairing.open {
            return;
        }
        if std::mem::take(&mut self.pairing.raise) {
            context.send_viewport_cmd_to(viewport(), egui::ViewportCommand::Focus);
        }
        let web_at = glance.web_at.as_ref();
        let said = self.pairing.said.clone();
        // What every pass asks, kept: a click is in the first pass alone.
        let mut asked = None;
        let closed = self.placements.show(
            context,
            PAIR,
            viewport(),
            ([560.0, 360.0], format!("Pair — {TITLE}")),
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    if let Some(now) = pair(ui, web_at, said.as_deref()) {
                        asked = Some(now);
                    }
                });
            },
        );
        match asked {
            Some(PairAsked::Serve) => {
                let changed = self.sessions.own().change("web_page", Some("on"));
                self.pairing.said = changed.err();
                let web = self.sessions.own().web();
                self.sessions.want_web(web);
            }
            Some(PairAsked::Close) => self.pairing.open = false,
            None => {}
        }
        if closed {
            self.pairing.open = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;

    use super::{PairAsked, pair};

    /// Served, the window shows the address and its code; not served, it
    /// says so and offers to serve it; Close closes it.
    #[test]
    fn pair_shows_the_address_or_serves_the_page() {
        let at = crate::WebAt::Listening("http://192.168.1.20:8040/#pair=abc".to_owned());
        let mut harness = Harness::builder().with_size((560.0, 360.0)).build_ui_state(
            move |ui, asked: &mut Option<PairAsked>| {
                if let Some(now) = pair(ui, Some(&at), None) {
                    *asked = Some(now);
                }
            },
            None,
        );
        harness.run();
        assert!(
            harness.query_by_label("Web page code").is_some(),
            "its code"
        );
        assert!(
            harness
                .query_by_label("http://192.168.1.20:8040/#pair=abc")
                .is_some()
        );
        assert!(harness.query_by_label("Serve it").is_none(), "served");
        harness.get_by_label("Close").click();
        harness.run();
        assert_eq!(harness.state(), &Some(PairAsked::Close));

        let mut harness = Harness::builder().with_size((560.0, 360.0)).build_ui_state(
            |ui, asked: &mut Option<PairAsked>| {
                if let Some(now) = pair(ui, None, Some("The file could not be written.")) {
                    *asked = Some(now);
                }
            },
            None,
        );
        harness.run();
        assert!(harness.query_by_label("Web page code").is_none(), "no code");
        assert!(
            harness
                .query_by_label("The file could not be written.")
                .is_some(),
            "why it was not served"
        );
        harness.get_by_label("Serve it").click();
        harness.run();
        assert_eq!(harness.state(), &Some(PairAsked::Serve));
    }
}
