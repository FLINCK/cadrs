//! What a studio places, as entries of its feature list: one [`PlacedFeature`] for each instance
//! and each mate, in the order they were added, so the rollback bar, the list's order and its
//! folders treat them as they treat a feature. The instance or mate itself stays in the
//! studio's [`Assembly`](super::Assembly); [`sync`] keeps the entries in step with it after
//! every command, and holds back what the rollback bar is above by suppressing it.

use serde::{Deserialize, Serialize};

use super::mate::MateId;
use super::{Assembly, InstanceId};
use crate::document::{Document, ElementKind, Feature, FeatureKind};
use crate::ids::FeatureId;

/// An instance or a mate of the studio, by its id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Placed {
    Instance(InstanceId),
    Mate(MateId),
}

/// The feature list's entry for an instance or a mate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlacedFeature {
    pub target: Placed,
    /// While the rollback bar is above the entry: whether its target was suppressed before,
    /// which rolling forward puts back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<bool>,
}

fn suppressed_mut(asm: &mut Assembly, target: Placed) -> Option<&mut bool> {
    match target {
        Placed::Instance(i) => asm
            .instances
            .iter_mut()
            .find(|x| x.id == i)
            .map(|x| &mut x.suppressed),
        Placed::Mate(m) => asm
            .mates
            .iter_mut()
            .find(|x| x.id == m)
            .map(|x| &mut x.suppressed),
    }
}

/// Brings every studio's entries in step with what it places: one for each placed instance and
/// mate (new ones at the rollback bar), none for what is gone, each named as its target, and
/// the targets under the bar suppressed.
pub fn sync(doc: &mut Document) {
    // The studios where the bar let something go: their mates are solved again.
    let mut released = Vec::new();
    for k in 0..doc.elements.len() {
        // An Assembly of an earlier document holds its entries as any studio does.
        if matches!(doc.elements[k].kind, ElementKind::Assembly)
            && doc.elements[k].assembly.places_anything()
        {
            doc.elements[k].hold_features();
        }
        let el = &doc.elements[k];
        let ElementKind::PartStudio { features, .. } = &el.kind else {
            continue;
        };
        if !el.assembly.places_anything()
            && !features
                .iter()
                .any(|f| matches!(f.kind, FeatureKind::Placed(_)))
        {
            continue;
        }
        // Each target with its name, in the assembly's order: the instances, then the mates.
        let targets: Vec<(Placed, String)> = el
            .assembly
            .placed()
            .map(|i| {
                let part = super::source_part_name(doc, &i.source, None);
                (Placed::Instance(i.id), i.name(&part))
            })
            .chain(
                el.assembly
                    .mates
                    .iter()
                    .map(|m| (Placed::Mate(m.id), m.name.clone())),
            )
            .collect();
        let el = &mut doc.elements[k];
        let ElementKind::PartStudio {
            features, rollback, ..
        } = &mut el.kind
        else {
            continue;
        };
        // Entries whose target is gone leave; the bar keeps the features above it.
        let mut i = 0;
        while i < features.len() {
            let gone = match &features[i].kind {
                FeatureKind::Placed(p) => !targets.iter().any(|(t, _)| *t == p.target),
                _ => false,
            };
            if gone {
                features.remove(i);
                if let Some(r) = rollback
                    && *r > i
                {
                    *r -= 1;
                }
            } else {
                i += 1;
            }
        }
        for (target, name) in &targets {
            match features
                .iter_mut()
                .find(|f| matches!(&f.kind, FeatureKind::Placed(p) if p.target == *target))
            {
                Some(f) => {
                    if f.name != *name {
                        f.name = name.clone();
                    }
                }
                None => {
                    let f = Feature::new(
                        FeatureId::new(),
                        name.clone(),
                        FeatureKind::Placed(PlacedFeature {
                            target: *target,
                            held: None,
                        }),
                    );
                    match rollback {
                        Some(r) => {
                            let at = (*r).min(features.len());
                            features.insert(at, f);
                            *r = at + 1;
                        }
                        None => features.push(f),
                    }
                }
            }
        }
        let bar = rollback.map_or(features.len(), |r| r.min(features.len()));
        for (i, f) in features.iter_mut().enumerate() {
            let FeatureKind::Placed(p) = &mut f.kind else {
                continue;
            };
            let Some(flag) = suppressed_mut(&mut el.assembly, p.target) else {
                continue;
            };
            match (i >= bar, p.held) {
                (true, None) => {
                    p.held = Some(*flag);
                    *flag = true;
                }
                (false, Some(was)) => {
                    *flag = was;
                    p.held = None;
                    if !was && !released.contains(&el.id) {
                        released.push(el.id);
                    }
                }
                _ => {}
            }
        }
    }
    // A mate rolled forward takes its parts back to where it holds them, wherever they were
    // dragged while it was rolled back.
    for element in released {
        super::resolve_after_update(doc, element);
    }
}
