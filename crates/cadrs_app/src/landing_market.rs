//! The documents page's **Marketplace** panel, beside the documents: what others offer.
//!
//! - **Designs**: the public documents ([`super::public_panel`]), to open, star and fork.
//! - **Shops**: the organizations listed in the marketplace, a pane the social area fills
//!   (`cadrs_app_social`, through [`crate::social_area::SocialCalls::shops_pane`]).
//!
//! On a narrow window (a phone's browser) the page shows the documents or this panel, not
//! both: **Documents** | **Public documents** above them chooses ([`Side`]).
//!
//! Names: `market-card`, `market-kind`, `market-designs`, `market-shops`, `landing-side`.

use bevy::prelude::*;
use bevy::text::FontWeight;
use bevy::ui::{ComputedUiRenderTargetInfo, UiSystems};
use cadrs_ui::i18n::tr;
use cadrs_ui::prelude::*;
use cadrs_ui::{Segmented, SegmentedSelect};

use super::public_panel::{self, PublicPanel};
use crate::AppState;
use crate::social_area::ShopsPane;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Market>()
        .add_observer(on_kind)
        .add_systems(Update, show_pane.run_if(in_state(AppState::Landing)))
        .add_systems(
            PostUpdate,
            show_side
                .after(UiSystems::Propagate)
                .before(UiSystems::Layout),
        );
}

/// The window width (logical px) below which the documents and the panel take turns.
const NARROW: f32 = 800.0;
/// The panel's width beside the documents.
const WIDTH: f32 = 380.0;

/// A part of the page that depends on the window's width.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Side {
    /// The switch between the two: on a narrow window only.
    Switch,
    Documents,
    Panel,
}

fn show_side(
    market: Res<Market>,
    mut q: Query<(&Side, &ComputedUiRenderTargetInfo, &mut Node)>,
) {
    for (side, target, mut node) in &mut q {
        // Not yet on a target: leave it as spawned.
        if target.physical_size().x == 0 {
            continue;
        }
        let narrow = target.logical_size().x < NARROW;
        let shown = match side {
            Side::Switch => narrow,
            Side::Documents => !narrow || !market.panel,
            Side::Panel => !narrow || market.panel,
        };
        let display = pane_display(shown);
        if node.display != display {
            node.display = display;
        }
        if *side == Side::Panel {
            let (width, grow) = if narrow {
                (Val::Auto, 1.0)
            } else {
                (Val::Px(WIDTH), 0.0)
            };
            if node.width != width {
                node.width = width;
                node.flex_grow = grow;
            }
        }
    }
}

/// The switch above the documents and the panel, on a narrow window.
pub(super) fn side_switch(p: &mut ChildSpawnerCommands, t: &Theme, market: &Market, social: bool) {
    p.spawn((
        Side::Switch,
        Node {
            flex_shrink: 0.0,
            display: Display::None,
            ..default()
        },
    ))
    .with_children(|row| {
        let panel = tr(if social {
            "market-title"
        } else {
            "shell-public-title"
        });
        row.spawn(
            Segmented::new("landing-side")
                .option(
                    tr("shell-landing-documents"),
                    Some("file"),
                    tr("shell-landing-documents"),
                )
                .option(
                    panel.clone(),
                    Some(if social { "marketplace" } else { "public" }),
                    panel,
                )
                .selected(usize::from(market.panel))
                .size(30.0, 14.0)
                .build(t),
        );
    });
}

/// What the panel shows (kept while a document is open).
#[derive(Resource, Debug, Default, Clone, PartialEq)]
pub struct Market {
    /// Shops, instead of designs.
    pub shops: bool,
    pub search: String,
    /// On a narrow window: the panel, instead of the documents.
    pub panel: bool,
}

/// One of the panel's two bodies: the shops', or the designs'.
#[derive(Component)]
struct Pane {
    shops: bool,
}

fn pane_display(shown: bool) -> Display {
    if shown { Display::Flex } else { Display::None }
}

/// The panel, right of the documents. Without `social` (shops, quotes and orders are an
/// experimental feature, and an area above this crate: `cadrs_app_social`) it is the Public
/// documents panel alone; with it, `shops` fills the Shops pane.
pub(super) fn market_card(
    p: &mut ChildSpawnerCommands,
    t: &Theme,
    panel: &PublicPanel,
    market: &Market,
    shops: Option<ShopsPane>,
) {
    // (A build without the social area has no shops.)
    let social = shops.is_some();
    let shown = social && market.shops;
    p.spawn((
        Name::new("market-card"),
        Node {
            width: Val::Px(WIDTH),
            flex_shrink: 0.0,
            min_width: Val::Px(0.0),
            min_height: Val::Px(0.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(6.0),
            padding: UiRect::new(Val::Px(12.0), Val::Px(8.0), Val::Px(6.0), Val::Px(8.0)),
            ..cadrs_ui::glass::panel_node(t)
        },
        cadrs_ui::glass::panel(t),
        cadrs_ui::spring::Appear::fly_up().delay(0.1),
        Side::Panel,
    ))
    .with_children(|card| {
        if !social {
            public_panel::public_card(card, t, panel);
            return;
        }
        card.spawn((
            Name::new("market-heading"),
            Node {
                flex_shrink: 0.0,
                height: Val::Px(30.0),
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                padding: UiRect::left(Val::Px(4.0)),
                ..default()
            },
        ))
        .with_children(|h| {
            h.spawn(icon("marketplace", 16.0, t.muted_foreground));
            // As the documents' caption.
            h.spawn((
                Name::new("market-title"),
                t.text(
                    tr("market-title").to_uppercase(),
                    t.font_sm,
                    FontWeight::BOLD,
                    t.muted_foreground,
                ),
            ));
            h.spawn(Node {
                flex_grow: 1.0,
                ..default()
            });
            h.spawn(
                Segmented::new("market-kind")
                    .option(tr("market-designs"), None, tr("market-designs-tooltip"))
                    .option(tr("market-shops"), None, tr("market-shops-tooltip"))
                    .selected(usize::from(market.shops))
                    .size(24.0, 12.0)
                    .build(t),
            );
        });
        card.spawn((
            Name::new("market-designs"),
            Pane { shops: false },
            Node {
                flex_grow: 1.0,
                min_height: Val::Px(0.0),
                flex_direction: FlexDirection::Column,
                display: pane_display(!shown),
                ..default()
            },
        ))
        .with_children(|pane| public_panel::public_card(pane, t, panel));
        card.spawn((
            Name::new("market-shops"),
            Pane { shops: true },
            Node {
                flex_grow: 1.0,
                min_height: Val::Px(0.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                display: pane_display(shown),
                ..default()
            },
        ))
        .with_children(|pane| {
            if let Some(fill) = shops {
                fill(pane, t, market);
            }
        });
    });
}

fn on_kind(ev: On<SegmentedSelect>, q: Query<&Name>, mut market: ResMut<Market>) {
    match q.get(ev.entity).map(Name::as_str) {
        Ok("market-kind") => market.shops = ev.index == 1,
        Ok("landing-side") => market.panel = ev.index == 1,
        _ => {}
    }
}

fn show_pane(market: Res<Market>, mut panes: Query<(&Pane, &mut Node)>) {
    for (pane, mut node) in &mut panes {
        let display = pane_display(pane.shops == market.shops);
        if node.display != display {
            node.display = display;
        }
    }
}
