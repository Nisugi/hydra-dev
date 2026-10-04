//! A Survivalist's Kit, as `analyze` and `look in` describe it, read from
//! the chunk: whether a container is a kit, what it holds, and its
//! extractor.
//!
//! A kit is not an ordinary container. It holds herbs as doses it counts,
//! listed in one line per form -- *The kit contains DOSEs acantha leaf (12),
//! basal moss (3).* and *contains TINCTUREs ...* -- each herb a link with its
//! own id, which is what `get` takes. `analyze` says whether a container is a
//! kit at all, its capacity tier out of five, whether it has the Liquid
//! Extractor, and what the extractor is working on.

use std::collections::BTreeMap;

use super::containers::ItemRef;
use super::lines::{Chunk, ChunkLine};

/// One herb a kit holds, with its count.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KitHerb {
    /// The herb, with the id `get` takes.
    pub item: ItemRef,
    /// Doses of it.
    pub count: u32,
    /// Listed as a TINCTURE: drunk, not eaten.
    pub liquid: bool,
}

/// What `analyze` said of a container.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KitAnalysis {
    /// It is a Survivalist's Kit.
    pub is_kit: bool,
    /// `Capacity: N/5`.
    pub tier: Option<u32>,
    /// It has the Liquid Extractor unlock.
    pub extractor: bool,
    /// What the extractor is working on, when it is.
    pub distilling: Option<String>,
}

/// Kits by container id: what each last analyzed as and last listed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kits {
    analyses: BTreeMap<String, KitAnalysis>,
    listings: BTreeMap<String, Vec<KitHerb>>,
}

impl Kits {
    /// What `analyze` last said of this container.
    #[must_use]
    pub fn analysis(&self, id: &str) -> Option<&KitAnalysis> {
        self.analyses.get(id)
    }

    /// The kit's herbs as last listed; `None` when never listed.
    #[must_use]
    pub fn listing(&self, id: &str) -> Option<&[KitHerb]> {
        self.listings.get(id).map(Vec::as_slice)
    }

    /// A new connection: every item id changes at a login, so what was
    /// known by the old ids is forgotten.
    pub(crate) fn clear(&mut self) {
        self.analyses.clear();
        self.listings.clear();
    }

    /// Read one chunk.
    pub(crate) fn read_chunk(&mut self, chunk: &Chunk) {
        let mut analyzing: Option<String> = None;
        // A listing is restated whole: both forms arrive in the same answer,
        // so a kit's list is replaced, not merged, the first time it is seen
        // in a chunk.
        let mut listed: Vec<String> = Vec::new();
        for line in chunk.lines() {
            let text = line.text();
            let text = text.trim();
            if text.starts_with("You analyze") {
                analyzing = first_id(line);
                if let Some(id) = &analyzing {
                    self.analyses.insert(id.clone(), KitAnalysis::default());
                }
                continue;
            }
            let forms = forms(text);
            if !forms.is_empty() {
                let Some(kit) = first_id(line) else { continue };
                if !listed.contains(&kit) {
                    listed.push(kit.clone());
                    self.listings.insert(kit.clone(), Vec::new());
                }
                let herbs = herbs_on(line, text, &kit, &forms);
                self.listings.entry(kit).or_default().extend(herbs);
                continue;
            }
            let Some(analysis) = analyzing.as_ref().and_then(|id| self.analyses.get_mut(id)) else {
                continue;
            };
            if text.contains("is a Survivalist's Kit, which is a specialized container") {
                analysis.is_kit = true;
            }
            if let Some(rest) = text.split("Capacity: ").nth(1)
                && let Some((tier, _)) = rest.split_once("/5")
            {
                analysis.tier = tier.trim().parse().ok();
            }
            if text.contains("has the Liquid Extractor unlock") {
                analysis.extractor = true;
            }
            if let Some(rest) = text.split("The extractor is currently targeting ").nth(1) {
                analysis.distilling = rest
                    .split(", with around")
                    .next()
                    .map(|what| what.trim().to_owned());
            }
        }
    }
}

/// Each form a listing line states, in order: whether it is liquid, and
/// where its herbs begin, after `contains DOSEs` or `contains TINCTUREs`.
/// One line may state both.
fn forms(text: &str) -> Vec<(bool, usize)> {
    let mut forms: Vec<(bool, usize)> = [("contains DOSEs", false), ("contains TINCTUREs", true)]
        .into_iter()
        .flat_map(|(word, liquid)| {
            text.match_indices(word)
                .map(move |(at, _)| (liquid, at + word.len()))
        })
        .collect();
    forms.sort_by_key(|&(_, at)| at);
    forms
}

/// The herbs a listing line names. Each form opens with the kit named
/// again (`The kit contains ...`), so the herbs after each naming of the
/// kit are that form's, each paired with the next `(N)` in its text.
fn herbs_on(line: &ChunkLine, text: &str, kit: &str, forms: &[(bool, usize)]) -> Vec<KitHerb> {
    let mut groups: Vec<Vec<ItemRef>> = Vec::new();
    for item in line.objects().filter_map(item_ref) {
        if item.id == kit {
            groups.push(Vec::new());
        } else if let Some(group) = groups.last_mut() {
            group.push(item);
        }
    }
    // The last namings of the kit are the forms', in order.
    let skip = groups.len().saturating_sub(forms.len());
    let mut herbs = Vec::new();
    for (index, (group, &(liquid, at))) in groups.into_iter().skip(skip).zip(forms).enumerate() {
        let end = forms.get(index + 1).map_or(text.len(), |&(_, next)| next);
        let mut counts = text[at..end].split('(').skip(1).filter_map(|chunk| {
            chunk
                .split_once(')')
                .and_then(|(n, _)| n.trim().parse::<u32>().ok())
        });
        herbs.extend(group.into_iter().filter_map(|item| {
            counts.next().map(|count| KitHerb {
                item,
                count,
                liquid,
            })
        }));
    }
    herbs
}

fn first_id(line: &ChunkLine) -> Option<String> {
    line.objects().find_map(item_ref).map(|item| item.id)
}

fn item_ref(link: &hydra_protocol::frame::Link) -> Option<ItemRef> {
    match &link.kind {
        hydra_protocol::frame::LinkKind::Exist { id, noun } => Some(ItemRef {
            id: id.clone(),
            noun: noun.clone(),
            text: link.text.clone(),
        }),
        _ => None,
    }
}
