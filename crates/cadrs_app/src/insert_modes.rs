//! The Insert panel's modes, a strip at the top of each of its three dialogs: **Place** (the
//! instances of [`crate::assembly::insert`]), **Derive** (a Derived feature,
//! [`crate::derived_ui`]) and **From file** (an Import feature, [`crate::import_dialog`]).
//! Picking another mode ends the one that is open, keeping what it did if it can, and opens
//! the other in its place.

use bevy::prelude::*;
use cadrs_ui::i18n::tr;
use cadrs_ui::prelude::*;
use cadrs_ui::{TabStrip, TabStripSelect};

pub const PLACE: usize = 0;
pub const DERIVE: usize = 1;
pub const FILE: usize = 2;

pub struct InsertModesPlugin;

impl Plugin for InsertModesPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(on_mode);
    }
}

/// The strip, on `mode`.
pub fn strip(t: &Theme, mode: usize) -> impl Bundle {
    TabStrip::new("insert-mode")
        .compact()
        .equal()
        .tab(tr("insert-mode-place"))
        .tab(tr("insert-mode-derive"))
        .tab(tr("insert-mode-file"))
        .selected(mode)
        .build(t)
}

fn on_mode(ev: On<TabStripSelect>, q: Query<&Name>, mut commands: Commands) {
    if q.get(ev.entity).is_ok_and(|n| n.as_str() == "insert-mode") {
        let to = ev.index;
        commands.queue(move |world: &mut World| switch(world, to));
    }
}

/// The mode that is open.
fn open_mode(world: &World) -> Option<usize> {
    if world.contains_resource::<crate::assembly::insert::InsertSession>() {
        Some(PLACE)
    } else if world.contains_resource::<crate::derived_ui::DerivedSession>() {
        Some(DERIVE)
    } else if world.contains_resource::<crate::import_dialog::ImportSession>() {
        Some(FILE)
    } else {
        None
    }
}

fn switch(world: &mut World, to: usize) {
    let from = open_mode(world);
    if from == Some(to) {
        return;
    }
    match from {
        Some(PLACE) => crate::assembly::insert::accept(world),
        Some(DERIVE) => crate::derived_ui::finish(world),
        Some(FILE) => crate::import_dialog::finish(world),
        _ => {}
    }
    match to {
        PLACE => crate::assembly::insert::open_insert_dialog(world),
        DERIVE => crate::derived_ui::begin_derived(world),
        _ => crate::import_dialog::begin_import(world),
    }
}
