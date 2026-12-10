//! The "CNC router" sample (issue #490, `samples::cnc_router`): its fixture file is what the
//! sample builds, and each of the router's inputs changes what it says it does: the table's
//! size the planks, rails and beam, the Spindle the motor, the Axes and the Tool changer what
//! is on the table, and all of them its part number, description and bill of materials.

use std::collections::HashMap;
use std::sync::Arc;

use cadrs_core::assembly::bom::{self, BomColumn, BomOptions};
use cadrs_core::assembly::{Instance, InstanceId};
use cadrs_core::configuration::{ConfigValues, InputValue, SetActiveConfiguration};
use cadrs_core::properties::{self, PropertyKey, PropertyOwner};
use cadrs_core::samples::cnc_router as cr;
use cadrs_core::{ConfigInputId, Document, ElementId, History, PartId};

struct Router {
    d: Document,
    h: History,
}

impl Router {
    fn new() -> Self {
        Self {
            d: cr::document().unwrap(),
            h: History::default(),
        }
    }

    fn pick(&mut self, input: ConfigInputId, v: InputValue) {
        let mut values = self
            .d
            .element(cr::ROUTER)
            .unwrap()
            .configuration
            .active
            .clone();
        values.set(input, v);
        self.h
            .execute(
                &mut self.d,
                &SetActiveConfiguration {
                    element: cr::ROUTER,
                    values,
                },
            )
            .unwrap();
    }

    fn instance(&self, id: InstanceId) -> Instance {
        self.d
            .element(cr::ROUTER)
            .unwrap()
            .assembly
            .instance(id)
            .unwrap()
            .clone()
    }

    /// The volume of `part` as the instance `id` shows it.
    fn volume(&self, id: InstanceId, part: PartId) -> f64 {
        let el = self.instance(id).source.element();
        let b = cadrs_core::rebuild::build(&self.d.element(el).unwrap().active_features());
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        b.part(part).unwrap().mass.unwrap().volume
    }

    fn text(&self, key: PropertyKey) -> String {
        properties::text(
            &self.d,
            PropertyOwner::Assembly {
                element: cr::ROUTER,
            },
            key,
            None,
        )
    }

    /// The BOM's rows: name, part number, quantity.
    fn bom(&self) -> Vec<(String, String, u32)> {
        let mut builds: HashMap<ElementId, Arc<cadrs_core::rebuild::Build>> = HashMap::new();
        let d = &self.d;
        let mut settings = d.element(cr::ROUTER).unwrap().assembly.bom.clone();
        settings.columns = vec![
            BomColumn::Property(PropertyKey::Name),
            BomColumn::Property(PropertyKey::PartNumber),
        ];
        let bom = bom::compute_with(
            d,
            cr::ROUTER,
            &settings,
            &BomOptions::default(),
            &d.units.clone(),
            &mut |e| {
                if let std::collections::hash_map::Entry::Vacant(v) = builds.entry(e) {
                    v.insert(cadrs_core::rebuild::build(&d.element(e)?.active_features()));
                }
                builds.get(&e).cloned()
            },
        )
        .unwrap();
        bom.rows
            .iter()
            .filter(|r| !r.top_level && r.depth == 0)
            .map(|r| (r.cells[0].clone(), r.cells[1].clone(), r.quantity))
            .collect()
    }
}

#[track_caller]
fn rel(a: f64, b: f64) {
    assert!(((a - b) / b).abs() <= 1e-6, "got {a}, expected {b}");
}

#[test]
fn the_fixture_is_current() {
    // `fixtures/cnc_router.cadrs` is the sample as `samples::cnc_router::document()` builds it
    // (the scenario command `fixture cnc_router` opens it). Regenerate it with
    // `CADRS_WRITE_FIXTURES=1 cargo test -r -p cadrs_core --test core cnc_router::the_fixture`.
    let doc = cr::document().unwrap();
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/cnc_router.cadrs");
    let text =
        ron::ser::to_string_pretty(&cr::file(doc.clone()), ron::ser::PrettyConfig::default())
            .unwrap();
    if std::env::var("CADRS_WRITE_FIXTURES").is_ok() {
        std::fs::write(&path, &text).unwrap();
    }
    let stored = cadrs_core::Store::load_path(&path).expect("the fixture loads");
    crate::fixture::assert_current(
        &stored.document,
        &doc,
        "fixtures/cnc_router.cadrs is out of date",
    );
    let tabs: Vec<&str> = doc.elements.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(
        tabs,
        [
            "Extrusion",
            "Rail",
            "Gantry",
            "Carriage",
            "Spindle",
            "4th axis",
            "Trunnion",
            "Tool rack",
            "CNC router"
        ]
    );
}

#[test]
fn the_table_sizes_the_bed_the_rails_and_the_beam() {
    let mut r = Router::new();
    let plank0 = r.volume(cr::plank(0), cr::PLANK);
    for (k, (_, x, y, number)) in cr::TABLES.into_iter().enumerate() {
        r.pick(cr::TABLE, InputValue::Row(cr::table_row(k)));
        let planks = (0..cr::PLANKS)
            .filter(|k| !r.instance(cr::plank(*k)).suppressed)
            .count();
        assert_eq!(planks as f64 * cr::PLANK_WIDTH, x, "{number}");
        // Every length is the table's.
        rel(r.volume(cr::plank(0), cr::PLANK), plank0 * y / 900.0);
        rel(
            r.volume(cr::LEFT_RAIL, cr::RAIL_PART),
            cr::RAIL_THICKNESS * (cr::RAIL_TOP + 30.0) * y,
        );
        rel(
            r.volume(cr::GANTRY_BEAM, cr::BEAM),
            100.0 * 150.0 * (x + 2.0 * cr::RAIL_THICKNESS),
        );
        // The right rail stands past the last plank.
        let at = r.instance(cr::RIGHT_RAIL).pose.translation;
        rel(at[0], cr::RAIL_THICKNESS + x);
        assert_eq!(r.text(PropertyKey::PartNumber), number);
    }
}

#[test]
fn the_spindle_is_the_one_picked() {
    let mut r = Router::new();
    for (k, (name, d, l, number)) in cr::SPINDLES.into_iter().enumerate() {
        r.pick(cr::SPINDLE_INPUT, InputValue::Row(cr::spindle_row(k)));
        let pi = std::f64::consts::PI;
        rel(
            r.volume(cr::SPINDLE_INSTANCE, cr::SPINDLE_BODY),
            pi / 4.0 * (d * d * l + 30.0 * 30.0 * 30.0),
        );
        let shown = r.instance(cr::SPINDLE_INSTANCE);
        assert_eq!(
            properties::text(
                &r.d,
                PropertyOwner::Part {
                    element: shown.source.element(),
                    part: cr::SPINDLE_BODY
                },
                PropertyKey::PartNumber,
                None
            ),
            number,
            "{name}"
        );
    }
}

#[test]
fn the_options_are_on_the_table_only_when_picked() {
    let mut r = Router::new();
    let on = |r: &Router| {
        [cr::ROTARY, cr::TRUNNION_INSTANCE, cr::RACK_INSTANCE].map(|i| !r.instance(i).suppressed)
    };
    assert_eq!(on(&r), [false, false, false]);
    r.pick(cr::AXES, InputValue::Row(cr::axes_row(1)));
    assert_eq!(on(&r), [true, false, false]);
    r.pick(cr::AXES, InputValue::Row(cr::axes_row(2)));
    r.pick(cr::TOOL_CHANGER, InputValue::Checked(true));
    assert_eq!(on(&r), [false, true, true]);
    r.h.undo(&mut r.d).unwrap();
    assert_eq!(on(&r), [false, true, false]);
}

#[test]
fn the_properties_and_the_bom_are_the_configurations() {
    let mut r = Router::new();
    assert_eq!(
        r.text(PropertyKey::Description),
        "CNC router 600 × 900, 1.5 kW spindle, 3-axis"
    );
    let bom = r.bom();
    let row = |bom: &[(String, String, u32)], name: &str| bom.iter().find(|r| r.0 == name).cloned();
    assert_eq!(row(&bom, "Plank").unwrap().2, 4);
    assert_eq!(row(&bom, "Rail").unwrap().2, 2);
    assert_eq!(row(&bom, "Spindle").unwrap().1, "SP-15");
    assert!(row(&bom, "Tool rack").is_none());

    r.pick(cr::TABLE, InputValue::Row(cr::table_row(2)));
    r.pick(cr::SPINDLE_INPUT, InputValue::Row(cr::spindle_row(2)));
    r.pick(cr::AXES, InputValue::Row(cr::axes_row(2)));
    r.pick(cr::TOOL_CHANGER, InputValue::Checked(true));
    assert_eq!(
        r.text(PropertyKey::Description),
        "CNC router 1200 × 2400, 4.5 kW spindle, 5-axis"
    );
    assert_eq!(r.text(PropertyKey::PartNumber), "CR-1224");
    let bom = r.bom();
    assert_eq!(row(&bom, "Plank").unwrap().2, 8);
    assert_eq!(row(&bom, "Spindle").unwrap().1, "SP-45");
    assert_eq!(row(&bom, "Tool rack").unwrap().2, 1);
    assert_eq!(row(&bom, "Platter").unwrap().2, 1);
    assert!(row(&bom, "Chuck").is_none());

    // A saved document keeps every configuration.
    let back: Document = ron::from_str(&ron::to_string(&r.d).unwrap()).unwrap();
    assert_eq!(back, r.d);
    let _ = ConfigValues::default();
}
