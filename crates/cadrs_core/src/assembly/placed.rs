//! What a studio places, as entries of its feature list: one [`PlacedFeature`] for each instance
//! and each mate, in the order they were added, so the rollback bar, the list's order and its
//! folders treat them as they treat a feature. The instance or mate itself stays in the
//! studio's [`Assembly`](super::Assembly); [`sync`] keeps the entries in step with it after
//! every command, and holds back what the rollback bar is above by suppressing it.

use serde::{Deserialize, Serialize};

use super::mate::{MateFeature, MateId, MateKind};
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
    /// The entry's name when it was last in step with its target: a different name now is a
    /// rename of the entry, which its target takes.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Whether the entry was suppressed when it was last in step with its target: which of
    /// the two changed since tells which one the other follows.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub suppressed: bool,
}

/// What each studio's feature list holds an entry for: taken before a command, it tells
/// [`sync_after`] which entries the command deleted.
pub fn listed(doc: &Document) -> Vec<(crate::ids::ElementId, Vec<Placed>)> {
    doc.elements
        .iter()
        .filter_map(|el| {
            let ElementKind::PartStudio { features, .. } = &el.kind else {
                return None;
            };
            let targets: Vec<Placed> = features
                .iter()
                .filter_map(|f| match &f.kind {
                    FeatureKind::Placed(p) => Some(p.target),
                    _ => None,
                })
                .collect();
            (!targets.is_empty()).then_some((el.id, targets))
        })
        .collect()
}

/// What an entry's id differs from its target's by, and a Fix's from its instance's.
const ENTRY: u128 = 0x706c_6163_6564_0000_0000_0000_0000_0001;
const FIX: u128 = 0x6669_7800_0000_0000_0000_0000_0000_0002;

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

/// Brings the Fix constraints in step with the instances' `fixed`, where a command or an
/// earlier document set it on the instance: one fixed with no Fix gets one, one let go loses
/// its Fix.
fn fix_constraints(asm: &mut Assembly) {
    let fixed = |asm: &Assembly, i: InstanceId| asm.placed().find(|x| x.id == i).map(|x| x.fixed);
    let stale: Vec<(MateId, InstanceId, Option<bool>)> = asm
        .mates
        .iter()
        .filter_map(|m| match &m.kind {
            MateKind::Fix { instance, on } => {
                let now = fixed(asm, *instance);
                (now != Some(*on)).then_some((m.id, *instance, now))
            }
            _ => None,
        })
        .collect();
    let gone: Vec<MateId> = stale
        .iter()
        .filter(|(_, _, now)| *now != Some(true))
        .map(|(m, ..)| *m)
        .collect();
    if !gone.is_empty() {
        asm.retain_mates(|m| !gone.contains(&m.id));
    }
    // (Fixed again while its Fix was suppressed: the Fix is back in force.)
    let back: Vec<MateId> = stale
        .iter()
        .filter(|(_, _, now)| *now == Some(true))
        .map(|(m, ..)| *m)
        .collect();
    if !back.is_empty() {
        for m in asm.mates.iter_mut() {
            if back.contains(&m.id) {
                m.suppressed = false;
                if let MateKind::Fix { on, .. } = &mut m.kind {
                    *on = true;
                }
            }
        }
    }
    let new: Vec<InstanceId> = asm
        .placed()
        .filter(|i| i.fixed)
        .map(|i| i.id)
        .filter(|i| {
            !asm.mates
                .iter()
                .any(|m| matches!(&m.kind, MateKind::Fix { instance, .. } if instance == i))
        })
        .collect();
    for instance in new {
        let name = super::mate::next_name(&asm.mates, "Fix");
        asm.mates.push(MateFeature::new(
            MateId(uuid::Uuid::from_u128(instance.0.as_u128() ^ FIX)),
            name,
            MateKind::Fix { instance, on: true },
        ));
    }
}

/// Brings every studio's entries in step with what it places: one for each placed instance and
/// mate (new ones at the rollback bar), none for what is gone, each named as its target, and
/// the targets under the bar suppressed.
pub fn sync(doc: &mut Document) {
    sync_after(doc, &[]);
}

/// [`sync`] after a command, `before` being [`listed`] as it was: an entry the command deleted
/// takes its instance or mate with it, as deleting a feature does.
pub fn sync_after(doc: &mut Document, before: &[(crate::ids::ElementId, Vec<Placed>)]) {
    use crate::command::Command;
    for (element, was) in before {
        let Some(el) = doc.element(*element) else {
            continue;
        };
        let ElementKind::PartStudio { features, .. } = &el.kind else {
            continue;
        };
        let deleted = |t: &Placed| {
            was.contains(t)
                && !features
                    .iter()
                    .any(|f| matches!(&f.kind, FeatureKind::Placed(p) if p.target == *t))
        };
        let instances: Vec<InstanceId> = el
            .assembly
            .placed()
            .map(|i| i.id)
            .filter(|i| deleted(&Placed::Instance(*i)))
            .collect();
        let mates: Vec<MateId> = el
            .assembly
            .mates
            .iter()
            .map(|m| m.id)
            .filter(|m| deleted(&Placed::Mate(*m)))
            .collect();
        if !instances.is_empty() {
            let _ = super::commands::DeleteInstances {
                element: *element,
                instances,
            }
            .apply(doc);
        }
        // (Those the instances didn't take with them.)
        let mates: Vec<MateId> = doc
            .element(*element)
            .map(|el| {
                mates
                    .into_iter()
                    .filter(|m| el.assembly.mates.iter().any(|x| x.id == *m))
                    .collect()
            })
            .unwrap_or_default();
        if !mates.is_empty() {
            let _ = super::commands::DeleteMateFeatures {
                element: *element,
                mates,
            }
            .apply(doc);
        }
    }
    // The studios where the bar let something go: their mates are solved again.
    let mut released = Vec::new();
    for k in 0..doc.elements.len() {
        // An Assembly of an earlier document holds its entries as any studio does.
        if matches!(doc.elements[k].kind, ElementKind::Assembly)
            && doc.elements[k].assembly.places_anything()
        {
            doc.elements[k].hold_features();
        }
        fix_constraints(&mut doc.elements[k].assembly);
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
            features,
            rollback,
            suppressed,
            ..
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
                    let FeatureKind::Placed(p) = &mut f.kind else {
                        continue;
                    };
                    // The entry renamed: a mate takes the name (an instance is named for its
                    // part).
                    let renamed = !p.name.is_empty() && f.name != p.name && f.name != *name;
                    let mate = match target {
                        Placed::Mate(m) if renamed => {
                            el.assembly.mates.iter_mut().find(|x| x.id == *m)
                        }
                        _ => None,
                    };
                    match mate {
                        Some(m) => m.name = f.name.clone(),
                        None => {
                            if f.name != *name {
                                f.name = name.clone();
                            }
                        }
                    }
                    if p.name != f.name {
                        p.name = f.name.clone();
                    }
                }
                None => {
                    // (Its id from its target's: the same document every time it is made.)
                    let of = match target {
                        Placed::Instance(i) => i.0,
                        Placed::Mate(m) => m.0,
                    };
                    let f = Feature::new(
                        FeatureId(uuid::Uuid::from_u128(of.as_u128() ^ ENTRY)),
                        name.clone(),
                        FeatureKind::Placed(PlacedFeature {
                            target: *target,
                            held: None,
                            name: name.clone(),
                            suppressed: false,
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
            // Suppressing the entry suppresses its target, and the other way round: whichever
            // changed since they were last in step leads.
            let on_entry = suppressed.contains(&f.id);
            let on_target = p.held.unwrap_or(*flag);
            let want = if on_entry != p.suppressed {
                on_entry
            } else {
                on_target
            };
            if on_entry != want {
                if want {
                    suppressed.push(f.id);
                } else {
                    suppressed.retain(|x| *x != f.id);
                }
            }
            if on_target != want {
                match &mut p.held {
                    Some(held) => *held = want,
                    None => {
                        *flag = want;
                        if !want && !released.contains(&el.id) {
                            released.push(el.id);
                        }
                    }
                }
            }
            p.suppressed = want;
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
        // An instance is fixed while its Fix is in force.
        let fixes: Vec<(usize, InstanceId, bool)> = el
            .assembly
            .mates
            .iter()
            .enumerate()
            .filter_map(|(n, m)| match &m.kind {
                MateKind::Fix { instance, on } if *on == m.suppressed => {
                    Some((n, *instance, !m.suppressed))
                }
                _ => None,
            })
            .collect();
        for (n, _, active) in fixes {
            if let MateKind::Fix { on, .. } = &mut el.assembly.mates[n].kind {
                *on = active;
            }
        }
        let active: Vec<(InstanceId, bool)> = el
            .assembly
            .mates
            .iter()
            .filter_map(|m| match &m.kind {
                MateKind::Fix { instance, on } => Some((*instance, *on)),
                _ => None,
            })
            .collect();
        for i in el.assembly.instances.iter_mut() {
            if let Some((_, on)) = active.iter().find(|(x, _)| *x == i.id)
                && i.fixed != *on
            {
                i.fixed = *on;
            }
        }
    }
    // A mate rolled forward takes its parts back to where it holds them, wherever they were
    // dragged while it was rolled back.
    for element in released {
        super::resolve_after_update(doc, element);
    }
}
