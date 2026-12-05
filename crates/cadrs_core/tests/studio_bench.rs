//! The Bench stand-in (`samples::with_hole::bench_in`): one studio with its own part, placed
//! plates, a mate and a configuration; and what the node view's wires write on them.

use std::collections::HashMap;
use std::sync::Arc;

use cadrs_core::assembly::commands::{SetInstanceExpressions, SetMateSuppressBy};
use cadrs_core::assembly::structure::{self, own_part_instance};
use cadrs_core::assembly::{self, Instance};
use cadrs_core::configuration::{
    ConfigInput, ConfigValues, EditConfiguration, InputKind, InputValue, MoveGraphNodes,
    SetActiveConfiguration, SetStudioNodeExpanded,
};
use cadrs_core::document::Document;
use cadrs_core::rebuild;
use cadrs_core::samples::gear_cover::DocHistory;
use cadrs_core::samples::with_hole::{self as wh, HOLE_VOLUME};
use cadrs_core::variables::SuppressByVariable;
use cadrs_core::{ElementId, History};

struct Bench {
    d: Document,
    h: History,
    plate: ElementId,
    bench: ElementId,
}

impl Bench {
    fn new() -> Self {
        let mut d = Document::new("Bench");
        let plate = d.elements[0].id;
        let mut h = History::default();
        let bench = wh::bench_in(&mut DocHistory(&mut d, &mut h), plate).unwrap();
        Self { d, h, plate, bench }
    }

    fn run(&mut self, cmd: &dyn cadrs_core::Command) {
        self.h.execute(&mut self.d, cmd).unwrap();
    }

    fn instance(&self, id: assembly::InstanceId) -> Instance {
        self.d
            .element(self.bench)
            .unwrap()
            .assembly
            .instance(id)
            .unwrap()
            .clone()
    }

    fn pick(&mut self, input: &str, v: InputValue) {
        let id = self
            .d
            .element(self.bench)
            .unwrap()
            .configuration
            .input_named(input)
            .unwrap()
            .id;
        let mut values = ConfigValues::default();
        values.set(id, v);
        self.run(&SetActiveConfiguration {
            element: self.bench,
            values,
        });
    }

    fn row(&self, input: &str, row: &str) -> InputValue {
        let c = &self.d.element(self.bench).unwrap().configuration;
        let InputKind::List { rows, .. } = &c.input_named(input).unwrap().kind else {
            panic!("{input} is not a list")
        };
        InputValue::Row(rows.iter().find(|r| r.name == row).unwrap().id)
    }

    /// The volume of the plate an instance places.
    fn plate_volume(&self, id: assembly::InstanceId) -> f64 {
        let el = self.instance(id).source.element();
        let b = rebuild::build(&self.d.element(el).unwrap().active_features());
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        b.part(wh::PLATE_PART).unwrap().mass.unwrap().volume
    }

    fn add_checkbox(&mut self, name: &str, checked: bool) {
        let mut c = self.d.element(self.bench).unwrap().configuration.clone();
        c.inputs.push(ConfigInput::checkbox(name, checked));
        self.run(&EditConfiguration {
            element: self.bench,
            configuration: c,
            label: "Edit configuration".into(),
        });
    }
}

#[track_caller]
fn rel(a: f64, b: f64) {
    assert!(((a - b) / b).abs() <= 1e-6, "got {a}, expected {b}");
}

#[test]
fn the_bench_holds_a_part_plates_and_a_mate() {
    let b = Bench::new();
    let el = b.d.element(b.bench).unwrap();
    assert!(el.has_own_parts());
    let asm = el.assembly_model().unwrap();
    assert_eq!(asm.placed().count(), 2);
    assert_eq!(asm.mates.len(), 1);
    assert!(asm.instance(own_part_instance(wh::BENCH_PART)).unwrap().own);

    // The mate holds where the plate was put.
    let builds: HashMap<ElementId, Arc<rebuild::Build>> =
        b.d.elements
            .iter()
            .chain(b.d.configured.iter().map(|c| &c.element))
            .filter(|e| !e.features().is_empty())
            .map(|e| (e.id, rebuild::build(&e.active_features())))
            .collect();
    let own = &builds[&b.bench];
    rel(
        own.part(wh::BENCH_PART).unwrap().mass.unwrap().volume,
        wh::BENCH_VOLUME,
    );
    let solids = assembly::occurrence_solids(&b.d, asm, |e| builds.get(&e).cloned());
    let model = structure::solver_model(&b.d, asm);
    let sol = assembly::solve(&model, &solids, &Default::default());
    assert!(sol.converged, "residual {:e}", sol.residual);
    assert!(sol.changed(&model).is_empty(), "{:?}", sol.changed(&model));

    // Its parts: the base, then the plate (Light suppresses the spare).
    let (parts, _) = assembly::studio_parts(&b.d, el, |e| builds.get(&e).cloned());
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0].id, wh::BENCH_PART);
}

#[test]
fn the_bench_variant_reaches_its_plates() {
    let mut b = Bench::new();
    assert!(b.instance(wh::BENCH_SPARE).suppressed);
    rel(b.plate_volume(wh::BENCH_PLATE), 2400.0 * 10.0 - HOLE_VOLUME);
    let heavy = b.row("Variant", "Heavy");
    b.pick("Variant", heavy);
    assert!(!b.instance(wh::BENCH_SPARE).suppressed);
    rel(b.plate_volume(wh::BENCH_PLATE), 2400.0 * 20.0 - HOLE_VOLUME);
    // The spare keeps its own configuration.
    rel(b.plate_volume(wh::BENCH_SPARE), 2400.0 * 10.0 - HOLE_VOLUME);
    b.h.undo(&mut b.d).unwrap();
    assert!(b.instance(wh::BENCH_SPARE).suppressed);
}

#[test]
fn a_wire_passes_an_input_down_to_an_instance() {
    let mut b = Bench::new();
    b.add_checkbox("Holes", true);
    let hole = b.d.element(b.plate).unwrap().configuration.clone();
    let hole = hole.input_named("Hole").unwrap().id;
    b.run(&SetInstanceExpressions {
        element: b.bench,
        instance: wh::BENCH_PLATE,
        suppress_by: None,
        configuration: vec![(hole, "#Holes".into())],
    });
    rel(b.plate_volume(wh::BENCH_PLATE), 2400.0 * 10.0 - HOLE_VOLUME);
    b.pick("Holes", InputValue::Checked(false));
    rel(b.plate_volume(wh::BENCH_PLATE), 2400.0 * 10.0);
    // Unwired, the plate keeps what it shows.
    b.run(&SetInstanceExpressions {
        element: b.bench,
        instance: wh::BENCH_PLATE,
        suppress_by: None,
        configuration: Vec::new(),
    });
    b.pick("Holes", InputValue::Checked(true));
    rel(b.plate_volume(wh::BENCH_PLATE), 2400.0 * 10.0);

    // An input the plate's studio doesn't have is refused.
    let err = b.h.execute(
        &mut b.d,
        &SetInstanceExpressions {
            element: b.bench,
            instance: wh::BENCH_PLATE,
            suppress_by: None,
            configuration: vec![(cadrs_core::ConfigInputId::new(), "#Holes".into())],
        },
    );
    assert!(err.is_err());
}

#[test]
fn a_wire_switches_an_instance_and_a_mate() {
    let mut b = Bench::new();
    b.add_checkbox("Fitted", true);
    b.run(&SetInstanceExpressions {
        element: b.bench,
        instance: wh::BENCH_PLATE,
        suppress_by: Some(SuppressByVariable::variable("Fitted")),
        configuration: Vec::new(),
    });
    b.run(&SetMateSuppressBy {
        element: b.bench,
        mate: wh::BENCH_MATE,
        by: Some(SuppressByVariable::variable("Fitted")),
    });
    let mate = |b: &Bench| {
        b.d.element(b.bench)
            .unwrap()
            .assembly
            .mate(wh::BENCH_MATE)
            .unwrap()
            .suppressed
    };
    assert!(!b.instance(wh::BENCH_PLATE).suppressed && !mate(&b));
    b.pick("Fitted", InputValue::Checked(false));
    assert!(b.instance(wh::BENCH_PLATE).suppressed && mate(&b));
    b.h.undo(&mut b.d).unwrap();
    assert!(!b.instance(wh::BENCH_PLATE).suppressed && !mate(&b));
}

#[test]
fn the_node_view_keeps_where_instances_and_mates_are() {
    let mut b = Bench::new();
    b.run(&MoveGraphNodes {
        element: b.bench,
        positions: Vec::new(),
        inputs: Vec::new(),
        instances: vec![(wh::BENCH_PLATE, [400.0, 20.0])],
        mates: vec![(wh::BENCH_MATE, [700.0, 40.0])],
        parts_node: None,
    });
    b.run(&SetStudioNodeExpanded {
        element: b.bench,
        instance: wh::BENCH_PLATE,
        expanded: true,
    });
    let l = b.d.element(b.bench).unwrap().node_layout().unwrap().clone();
    assert_eq!(l.instances.get(&wh::BENCH_PLATE), Some(&[400.0, 20.0]));
    assert_eq!(l.mates.get(&wh::BENCH_MATE), Some(&[700.0, 40.0]));
    assert!(l.expanded.contains(&wh::BENCH_PLATE));
    b.h.undo(&mut b.d).unwrap();
    let l = b.d.element(b.bench).unwrap().node_layout().unwrap().clone();
    assert!(l.expanded.is_empty());

    // The layout is saved with the document.
    let text = ron::to_string(&b.d).unwrap();
    let back: Document = ron::from_str(&text).unwrap();
    let l = back.element(b.bench).unwrap().node_layout().unwrap();
    assert_eq!(l.instances.get(&wh::BENCH_PLATE), Some(&[400.0, 20.0]));
}

/// The studio's own part is an item of its BOM and an occurrence of a drawing of it, with the
/// plate it places (Light suppresses the spare).
#[test]
fn own_parts_count_in_the_bom_and_drawings() {
    use cadrs_core::assembly::bom;
    use cadrs_core::properties::PropertyOwner;
    let b = Bench::new();
    let build = |e: ElementId| {
        let el = b.d.element(e)?;
        Some(rebuild::build(&el.part_features()))
    };
    let bom = bom::compute(
        &b.d,
        b.bench,
        &bom::BomOptions::default(),
        &Default::default(),
        build,
    )
    .unwrap();
    let rows: Vec<_> = bom.rows.iter().filter(|r| !r.top_level).collect();
    let base = PropertyOwner::Part {
        element: b.bench,
        part: wh::BENCH_PART,
    };
    assert_eq!(
        rows.iter()
            .filter(|r| r.key.owner == base)
            .map(|r| r.quantity)
            .sum::<u32>(),
        1
    );
    assert_eq!(rows.iter().map(|r| r.quantity).sum::<u32>(), 2);

    let state = cadrs_core::drawing_assembly::AssemblyState::of(&b.d, b.bench).unwrap();
    assert_eq!(state.occurrences.len(), 2);
    assert!(
        state
            .occurrences
            .iter()
            .any(|o| o.element == b.bench && o.part == wh::BENCH_PART)
    );
}
