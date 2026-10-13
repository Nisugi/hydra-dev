//! The editor's *Packs*: the studio catalogue's packs of the kinds Hydra
//! reads, frames, dolls and compass sets, fetched and installed on a click.

use crate::frames::packs::{self, Fetch, Listing};

/// The packs the studio's catalogue offers of the kinds Hydra reads,
/// frames, dolls and compass sets: each with its kind, version and size, installed or
/// not, and a button to get, update or remove it.
pub(super) fn show(ui: &mut egui::Ui) {
    let Some(pool) = crate::frames::pool(ui.ctx()) else {
        return;
    };
    let repaint = {
        let ctx = ui.ctx().clone();
        move || ctx.request_repaint()
    };
    let (listing, fetches) = packs::snapshot();
    ui.horizontal(|ui| {
        let label = match listing {
            Listing::Idle => "Look for packs",
            Listing::Fetching => "Looking…",
            Listing::Ready(_) | Listing::Failed(_) => "Look again",
        };
        if ui
            .add_enabled(listing != Listing::Fetching, egui::Button::new(label))
            .on_hover_text(packs::catalogue_url())
            .clicked()
        {
            packs::list(&pool, repaint.clone());
        }
    });
    let have = packs::installed(&pool);
    let mut offered: Vec<&str> = Vec::new();
    match &listing {
        Listing::Idle => {
            if have.is_empty() {
                ui.weak(
                    "Packs of parts and recipes, fetched from the studio's catalogue on a click.",
                );
            }
        }
        Listing::Fetching => {}
        Listing::Failed(why) => {
            ui.colored_label(ui.visuals().warn_fg_color, why);
        }
        Listing::Ready(catalogue) => {
            if catalogue.hydras().next().is_none() {
                ui.weak("No packs offered yet.");
            }
            for pack in catalogue.hydras() {
                offered.push(&pack.id);
                let state = (
                    fetches.get(&pack.id),
                    have.get(&pack.id).map(String::as_str),
                );
                ui.horizontal(|ui| row(ui, pack, state, &pool, &repaint));
            }
        }
    }
    // What is installed and not offered any more.
    installed_only(ui, &have, &offered, &pool);
}

/// One offered pack's row: its title, kind, version and size, where its
/// fetch stands or whether it is installed, and the button that fits.
fn row(
    ui: &mut egui::Ui,
    pack: &packs::Offered,
    (fetch, installed): (Option<&Fetch>, Option<&str>),
    pool: &std::path::Path,
    repaint: &(impl Fn() + Clone + Send + 'static),
) {
    // Its preview, once fetched, about three lines tall.
    let preview = packs::preview_path(pool, &pack.id);
    if preview.is_file()
        && let Some(texture) = crate::pictures::picture(ui.ctx(), &preview.to_string_lossy())
    {
        let [width, height] = texture.size();
        #[allow(clippy::cast_precision_loss)]
        let wide = 60.0 * width as f32 / (height.max(1)) as f32;
        ui.image((texture.id(), egui::vec2(wide, 60.0)));
    }
    ui.label(pack.shown()).on_hover_text(&pack.id);
    ui.weak(format!(
        "{} · {} · {}",
        pack.kind,
        pack.version,
        packs::sized(pack.size)
    ));
    match (fetch, installed) {
        (Some(Fetch::Fetching), _) => {
            ui.weak("fetching…");
        }
        (Some(Fetch::Failed(why)), _) => {
            if ui.small_button("Try again").clicked() {
                packs::get(pack, pool, repaint.clone());
            }
            ui.colored_label(ui.visuals().warn_fg_color, why);
        }
        (Some(Fetch::Landed(summary)), _) => {
            ui.weak("installed").on_hover_text(summary);
        }
        (None, Some(version)) if version == pack.version => {
            ui.weak("installed");
        }
        (None, Some(version)) => {
            if ui
                .small_button("Update")
                .on_hover_text(format!("{version} installed"))
                .clicked()
            {
                packs::get(pack, pool, repaint.clone());
            }
        }
        (None, None) => {
            if ui.small_button("Get").clicked() {
                packs::get(pack, pool, repaint.clone());
            }
        }
    }
    if installed.is_some() && ui.small_button("Remove").clicked() {
        let said = packs::remove(pool, &pack.id).unwrap_or_else(|why| why);
        ui.weak(said);
    }
}

/// The packs installed that the catalogue no longer offers, or offered
/// before it was looked at, each with Remove.
fn installed_only(
    ui: &mut egui::Ui,
    have: &std::collections::BTreeMap<String, String>,
    offered: &[&str],
    pool: &std::path::Path,
) {
    for (id, version) in have {
        if offered.contains(&id.as_str()) {
            continue;
        }
        ui.horizontal(|ui| {
            ui.label(id);
            ui.weak(format!("{version} · installed"));
            if ui.small_button("Remove").clicked() {
                let said = packs::remove(pool, id).unwrap_or_else(|why| why);
                ui.weak(said);
            }
        });
    }
}
