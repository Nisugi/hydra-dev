//! The editor's *Packs*: the studio catalogue's packs of the kinds Hydra
//! reads -- dolls, compass sets, the gauge art and frame kits -- fetched
//! and installed on a click.
//!
//! **Grouped to stay short.** A section for each kind, closed until opened,
//! says how many it has; a kind with more than [`GROUP`] is in groups of
//! that many, *Sets 1–10*, *Sets 11–20*, in the catalogue's order, so a set
//! published later joins the end and no group's sets shift. A group's
//! previews are fetched as it is first opened, not the whole catalogue's.
//! What is installed shows the same way before the catalogue is looked at,
//! each pack by its kept preview or its first picture.

use std::collections::BTreeMap;

use crate::frames::packs::{self, Catalogue, Fetch, Listing, Offered};

/// How many packs a group of a kind holds.
const GROUP: usize = 10;

/// The packs the studio's catalogue offers of the kinds Hydra reads: each
/// with its kind, version and size, installed or not, and a button to get,
/// update or remove it.
pub(crate) fn show(ui: &mut egui::Ui) {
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
            packs::list(repaint.clone());
        }
    });
    // The pool's ledger, read once a frame: what is installed, and of it
    // what is shown under its kind when the catalogue does not offer it.
    let kept = packs::kept(&pool);
    let have = packs::installed(&kept);
    let mut offered: Vec<&str> = Vec::new();
    match &listing {
        Listing::Idle => {
            if have.is_empty() {
                ui.weak(
                    "Packs of art -- dolls, compasses, gauges and frames -- fetched from the studio's catalogue on a click.",
                );
            }
        }
        Listing::Fetching => {}
        Listing::Failed(why) => {
            ui.colored_label(ui.visuals().warn_fg_color, why);
        }
        Listing::Ready(catalogue) => {
            offered = kinds(ui, catalogue, (&fetches, &have), &pool, &repaint);
        }
    }
    // What is installed and not offered any more, or all of it before the
    // catalogue is looked at.
    installed_only(ui, &kept, &offered, &pool);
}

/// The catalogue's packs of Hydra's kinds, a section for each kind and,
/// in a kind of more than [`GROUP`], a group for each [`GROUP`] of them: a
/// group's previews asked for as it is opened. The ids offered, opened or
/// not.
pub(super) fn kinds<'a>(
    ui: &mut egui::Ui,
    catalogue: &'a Catalogue,
    (fetches, have): (&BTreeMap<String, Fetch>, &BTreeMap<String, String>),
    pool: &std::path::Path,
    repaint: &(impl Fn() + Clone + Send + 'static),
) -> Vec<&'a str> {
    if catalogue.hydras().next().is_none() {
        ui.weak("No packs offered yet.");
    }
    let rows = |ui: &mut egui::Ui, group: &[&Offered]| {
        packs::previews(group, pool, repaint.clone());
        for pack in group {
            let state = (
                fetches.get(&pack.id),
                have.get(&pack.id).map(String::as_str),
            );
            ui.horizontal(|ui| row(ui, pack, state, pool, repaint));
        }
    };
    let mut offered = Vec::new();
    for kind in packs::KINDS {
        let of_kind: Vec<&Offered> = catalogue
            .hydras()
            .filter(|pack| pack.kind == kind)
            .collect();
        if of_kind.is_empty() {
            continue;
        }
        offered.extend(of_kind.iter().map(|pack| pack.id.as_str()));
        let title = format!("{} ({})", packs::kind_title(kind), of_kind.len());
        egui::CollapsingHeader::new(title)
            .id_salt(("packs-kind", kind))
            .show(ui, |ui| {
                if of_kind.len() <= GROUP {
                    rows(ui, &of_kind);
                    return;
                }
                for (at, group) in of_kind.chunks(GROUP).enumerate() {
                    egui::CollapsingHeader::new(group_title(at, group.len()))
                        .id_salt(("packs-group", kind, at))
                        .show(ui, |ui| rows(ui, group));
                }
            });
    }
    offered
}

/// The title of the `at`th group of a kind, of `len` packs: *Sets 11–20*.
pub(super) fn group_title(at: usize, len: usize) -> String {
    let first = at * GROUP + 1;
    format!("Sets {first}–{}", first + len.max(1) - 1)
}

/// One offered pack's row: its title, version and size, where its
/// fetch stands or whether it is installed, and the button that fits.
fn row(
    ui: &mut egui::Ui,
    pack: &packs::Offered,
    (fetch, installed): (Option<&Fetch>, Option<&str>),
    pool: &std::path::Path,
    repaint: &(impl Fn() + Clone + Send + 'static),
) {
    preview(ui, pack, pool);
    ui.label(pack.shown()).on_hover_text(&pack.id);
    ui.weak(format!("{} · {}", pack.version, packs::sized(pack.size)));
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

/// How tall a preview is drawn in the list.
const PREVIEW_TALL: f32 = 60.0;

/// `pack`'s preview, once fetched ([`picture`]).
fn preview(ui: &mut egui::Ui, pack: &packs::Offered, pool: &std::path::Path) {
    picture(
        ui,
        (&pack.id, pack.shown()),
        &packs::preview_path(pool, &pack.id),
    );
}

/// Pack `id`'s picture at `path`, called `title`, where there is one:
/// drawn [`PREVIEW_TALL`] in the row, no wider than half the row, so a
/// gauge pack's contact sheet (every piece in seven colours, over a
/// thousand pixels wide) stays a glance; clicked, it opens full size in a
/// window of its own, and closes on another click or its close button.
fn picture(ui: &mut egui::Ui, (id, title): (&str, &str), path: &std::path::Path) {
    if !path.is_file() {
        return;
    }
    let Some(texture) = crate::pictures::picture(ui.ctx(), &path.to_string_lossy()) else {
        return;
    };
    let [width, height] = texture.size();
    #[allow(clippy::cast_precision_loss)]
    let natural = egui::vec2(width as f32, height as f32);
    let scale =
        (PREVIEW_TALL / natural.y.max(1.0)).min(ui.available_width() * 0.5 / natural.x.max(1.0));
    let small = natural * scale;
    let open_key = egui::Id::new(("pack-preview-open", id));
    let mut open = ui.data(|data| data.get_temp(open_key)).unwrap_or(false);
    if ui
        .add(egui::Button::image((texture.id(), small)).frame(false))
        .on_hover_text("Full size")
        .clicked()
    {
        open = !open;
    }
    if open {
        let shown = natural.min(ui.ctx().content_rect().size() * 0.9);
        egui::Window::new(title)
            .id(open_key.with("window"))
            .open(&mut open)
            .default_size(shown)
            .show(ui.ctx(), |ui| {
                egui::ScrollArea::both().show(ui, |ui| {
                    ui.image((texture.id(), natural));
                });
            });
    }
    ui.data_mut(|data| data.insert_temp(open_key, open));
}

/// The packs installed that the catalogue does not offer, or every one
/// before it is looked at: a section for each kind, by the kind its ledger
/// says, closed, with its count; a kind of more than [`GROUP`] in groups of
/// that many. Each pack with its kept preview, or its first picture where
/// none is kept, its name under its kind, its version and Remove.
pub(super) fn installed_only(
    ui: &mut egui::Ui,
    kept: &BTreeMap<String, packs::Kept>,
    offered: &[&str],
    pool: &std::path::Path,
) {
    let shown: Vec<(&String, &packs::Kept)> = kept
        .iter()
        .filter(|(id, _)| !offered.contains(&id.as_str()))
        .collect();
    if shown.is_empty() {
        return;
    }
    crate::form::section(
        ui,
        if offered.is_empty() {
            "Installed"
        } else {
            "Installed, no longer offered"
        },
    );
    let rows = |ui: &mut egui::Ui, group: &[&(&String, &packs::Kept)]| {
        for (id, pack) in group {
            ui.horizontal(|ui| kept_row(ui, (id, pack), pool));
        }
    };
    for kind in packs::KINDS {
        let of_kind: Vec<&(&String, &packs::Kept)> =
            shown.iter().filter(|(_, pack)| pack.kind == kind).collect();
        if of_kind.is_empty() {
            continue;
        }
        let title = format!("{} ({})", packs::kind_title(kind), of_kind.len());
        egui::CollapsingHeader::new(title)
            .id_salt(("packs-installed", kind))
            .show(ui, |ui| {
                if of_kind.len() <= GROUP {
                    rows(ui, &of_kind);
                    return;
                }
                for (at, group) in of_kind.chunks(GROUP).enumerate() {
                    egui::CollapsingHeader::new(group_title(at, group.len()))
                        .id_salt(("packs-installed-group", kind, at))
                        .show(ui, |ui| rows(ui, group));
                }
            });
    }
}

/// One installed pack's row: its picture, its name under its kind, its
/// version, and Remove.
fn kept_row(ui: &mut egui::Ui, (id, pack): (&str, &packs::Kept), pool: &std::path::Path) {
    let name = packs::kept_name(id, &pack.kind);
    let preview = packs::preview_path(pool, id);
    match &pack.picture {
        Some(own) if !preview.is_file() => picture(ui, (id, &name), own),
        _ => picture(ui, (id, &name), &preview),
    }
    ui.label(&name).on_hover_text(id);
    crate::form::hint(ui, format!("{} · installed", pack.version));
    if ui
        .small_button("Remove")
        .on_hover_text("Take the pack out of the data folder")
        .clicked()
    {
        let said = packs::remove(pool, id).unwrap_or_else(|why| why);
        crate::form::hint(ui, said);
    }
}

#[cfg(test)]
mod tests;
