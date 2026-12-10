//! Issue #619: what an MCP client reads right after a change is the model as it settles, with
//! the sketches on faces following in the background as the app leaves them
//! ([`cadrs_core::parts::defer_regeneration`], on for this whole binary).

use bevy::prelude::*;
use cadrs_app::ActiveDocument;
use cadrs_core::Document;
use cadrs_mcp::Call;
use serde_json::{Value, json};

fn p<T: serde::de::DeserializeOwned>(v: Value) -> T {
    serde_json::from_value(v).unwrap()
}

fn call(world: &mut World, name: &str, v: Value) -> Value {
    let c = match name {
        "AddFeature" => Call::AddFeature(p(v)),
        "AddSketch" => Call::AddSketch(p(v)),
        "Extrude" => Call::Extrude(p(v)),
        "EditFeature" => Call::EditFeature(p(v)),
        "ListFaces" => Call::ListFaces(p(v)),
        "SetVariable" => Call::SetVariable(p(v)),
        "GetDocument" => Call::GetDocument,
        _ => unreachable!("{name}"),
    };
    cadrs_app::mcp::call(world, &c).unwrap()
}

/// A plate of 144 holes whose thickness is `#h`, and a boss sketched on its top face: the
/// sketch's regeneration rebuilds the plate, which takes longer than a command waits.
fn plate_with_a_boss(world: &mut World) {
    call(
        world,
        "AddFeature",
        json!({ "type": "Variable", "params": { "name": "h", "expr": "30 mm" } }),
    );
    let mut entities = vec![json!({ "type": "rectangle", "x0": 0, "y0": 0, "x1": 130, "y1": 130 })];
    for i in 0..12 {
        for j in 0..12 {
            entities
                .push(json!({ "type": "circle", "cx": 10 + 10 * i, "cy": 10 + 10 * j, "r": 3 }));
        }
    }
    let sketch = call(
        world,
        "AddSketch",
        json!({ "plane": "Top", "entities": entities }),
    );
    call(
        world,
        "Extrude",
        json!({ "sketch": sketch["sketch"], "depth": 30, "regions": [[2, 2]] }),
    );
    call(
        world,
        "EditFeature",
        json!({ "name": "Extrude 1", "params": { "depth_expr": "#h" } }),
    );
    let faces = call(world, "ListFaces", json!({}));
    let top = faces["faces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["normal"] == json!([0.0, 0.0, 1.0]) && f["center"][2] == json!(30.0))
        .unwrap_or_else(|| panic!("no top face in {faces}"));
    let boss = call(
        world,
        "AddSketch",
        json!({ "face": top["ref"], "entities": [
            { "type": "rectangle", "x0": 1, "y0": 1, "x1": 4, "y1": 4 },
        ] }),
    );
    call(
        world,
        "Extrude",
        json!({ "sketch": boss["sketch"], "depth": 5, "operation": "add" }),
    );
}

/// The parts and the features' errors of get_document's answer.
fn read(world: &mut World) -> Value {
    let d = call(world, "GetDocument", Value::Null);
    json!([d["part_studio"]["parts"], d["part_studio"]["features"]])
}

#[test]
fn a_client_reads_the_model_settled_after_a_variable_changes() {
    cadrs_core::parts::defer_regeneration(true);
    let mut world = World::new();
    world.insert_resource(ActiveDocument::new(Document::new("Doc")));
    world.insert_resource(cadrs_app::WorkspaceUnits::default());
    plate_with_a_boss(&mut world);
    world.resource_mut::<ActiveDocument>().settle_regeneration();
    let before = read(&mut world);

    for h in ["40 mm", "25 mm", "35 mm"] {
        let set = call(&mut world, "SetVariable", json!({ "name": "h", "expr": h }));
        assert_eq!(set["variables"][0]["expr"], h);
        let at_once = read(&mut world);
        world.resource_mut::<ActiveDocument>().settle_regeneration();
        let settled = read(&mut world);
        assert_eq!(at_once, settled, "#h = {h}: read before the boss followed");
        assert_ne!(settled, before);
    }

    // A change made in the app (no client's call waited for it), read by a client at once.
    cadrs_app::mcp_vars::set_variable(&mut world, &p(json!({ "name": "h", "expr": "50 mm" })))
        .unwrap();
    assert!(world.resource::<ActiveDocument>().is_regenerating());
    let at_once = read(&mut world);
    assert!(!world.resource::<ActiveDocument>().is_regenerating());
    assert_eq!(at_once[0][0]["bbox_mm"][1][2], json!(55.0), "{at_once}");
}
