//! What each of the main menu's entries opens: the web page's switch and its
//! address and code, Shut down's question, and the editors, each an overlay
//! of its own.

use hydra_ui::HubRequest;
use hydra_ui::theme::Token;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::Context;
use crate::hits::Hits;
use crate::overlay::{Next, Opens, Overlay, say};
use crate::theme::Colors;
use crate::wire::Key;

/// What choosing `opens` from the main menu does, opened over seat
/// `seat`'s screen or the hub's.
#[must_use]
pub fn open(opens: Opens, seat: Option<u32>, context: &Context) -> Next {
    match opens {
        Opens::WebPage => Next::Instead(Box::new(WebPage)),
        Opens::ShutDown => Next::Instead(Box::new(ShutDown)),
        Opens::Settings => crate::editors::settings(seat, context),
        Opens::Highlights => crate::editors::highlights(seat, context),
        Opens::Hotbars => crate::editors::hotbars(seat, context),
        Opens::Theme => crate::editors::theme(seat, context),
        Opens::Keys => crate::editors::keys(seat, context),
        Opens::Performance => {
            let on = !context.sessions.perf();
            context.sessions.set_perf(on);
            Next::CloseTelling(if on {
                "Performance is on: each card on the hub shows how quick its character is, \
                 logged every 10 seconds in the data folder's perf folder."
                    .to_owned()
            } else {
                "Performance is off.".to_owned()
            })
        }
    }
}

/// The web page: whether it is served, where, and the code a phone's camera
/// opens; Space switches it on or off.
#[derive(Debug)]
struct WebPage;

impl Overlay for WebPage {
    fn title(&self) -> String {
        "Web page".to_owned()
    }

    fn key(&mut self, key: &Key, context: &Context) -> Next {
        match key.name.as_str() {
            "Escape" => Next::Close,
            "Space" | "Enter" => {
                let on = context.sessions.own().web().is_some();
                let changed = context
                    .sessions
                    .own()
                    .change("web_page", Some(if on { "off" } else { "on" }));
                let web = context.sessions.own().web();
                context.sessions.want_web(web);
                Next::Tell(changed.unwrap_or_else(|why| why))
            }
            _ => Next::Stay,
        }
    }

    fn size(&self) -> (u16, u16) {
        (70, 90)
    }

    fn due(&self) -> Option<std::time::Duration> {
        Some(std::time::Duration::from_secs(1))
    }

    fn draw(
        &mut self,
        buf: &mut Buffer,
        area: Rect,
        (context, colors, _): (&Context, &Colors, &mut Hits),
    ) -> Option<(u16, u16)> {
        let glance = context.sessions.glance(std::time::Instant::now());
        let on = context.sessions.own().web().is_some();
        let state = if on {
            "The web page is on: any device on the home network with its pairing can play."
        } else {
            "The web page is off."
        };
        say(buf, area, 0, state, colors, Token::Text);
        say(
            buf,
            area,
            1,
            "Space switches it on or off.",
            colors,
            Token::Muted,
        );
        match &glance.web_at {
            Some(hydra_board::WebAt::Listening(address)) => {
                say(buf, area, 3, address, colors, Token::Link);
                qr(
                    buf,
                    Rect::new(
                        area.x,
                        area.y + 5,
                        area.width,
                        area.height.saturating_sub(5),
                    ),
                    address,
                    colors,
                );
            }
            Some(hydra_board::WebAt::Failed(why)) => {
                say(buf, area, 3, why, colors, Token::Wrong);
            }
            None => {}
        }
        None
    }
}

/// `address` as a code a phone's camera opens, in half blocks, dark on
/// light whatever the theme, so a camera reads it.
fn qr(buf: &mut Buffer, area: Rect, address: &str, colors: &Colors) {
    let Ok(code) = qrcode::QrCode::new(address.as_bytes()) else {
        return;
    };
    let drawn = code
        .render::<qrcode::render::unicode::Dense1x2>()
        .dark_color(qrcode::render::unicode::Dense1x2::Dark)
        .light_color(qrcode::render::unicode::Dense1x2::Light)
        .quiet_zone(true)
        .build();
    let style = ratatui::style::Style::new()
        .fg(ratatui::style::Color::Rgb(0, 0, 0))
        .bg(ratatui::style::Color::Rgb(255, 255, 255));
    let lines: Vec<&str> = drawn.lines().collect();
    let width = lines.first().map_or(0, |line| line.chars().count());
    if width > usize::from(area.width) || lines.len() > usize::from(area.height) {
        say(
            buf,
            area,
            0,
            "Make the terminal larger to see the code.",
            colors,
            Token::Muted,
        );
        return;
    }
    for (row, line) in lines.iter().enumerate() {
        let y = area.y + u16::try_from(row).unwrap_or(0);
        buf.set_string(area.x, y, line, style);
    }
}

/// Shut down's question: yes stops every character and Hydra.
#[derive(Debug)]
struct ShutDown;

impl Overlay for ShutDown {
    fn title(&self) -> String {
        "Shut down".to_owned()
    }

    fn key(&mut self, key: &Key, context: &Context) -> Next {
        match key.text {
            Some('y' | 'Y') => {
                context.sessions.ask(HubRequest::Shutdown, &context.runtime);
                Next::CloseTelling("Shutting Hydra down: every character quits.".to_owned())
            }
            Some('n' | 'N') => Next::Close,
            _ if key.name == "Escape" => Next::Close,
            _ => Next::Stay,
        }
    }

    fn size(&self) -> (u16, u16) {
        (50, 20)
    }

    fn draw(
        &mut self,
        buf: &mut Buffer,
        area: Rect,
        (context, colors, _): (&Context, &Colors, &mut Hits),
    ) -> Option<(u16, u16)> {
        let playing = context
            .sessions
            .seats()
            .iter()
            .filter(|seat| seat.lifecycle() != hydra_session::State::Closed)
            .count();
        let question = if playing > 0 {
            "Shut Hydra down? Every character will quit."
        } else {
            "Shut Hydra down?"
        };
        say(buf, area, 0, question, colors, Token::Warning);
        say(
            buf,
            area,
            2,
            "y: shut down    n: not now",
            colors,
            Token::Muted,
        );
        None
    }
}
