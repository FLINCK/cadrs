//! What a part measures, in cadrs's units, and what Fusion recorded of it (the gallery's
//! `properties`, in cm).

use cadrs_core::Part;
use cadrs_core::parts::PartKind;
use serde_json::{Value, json};

/// Totals over a part studio's solid bodies (mm).
#[derive(Debug, Clone, PartialEq)]
pub struct Measured {
    pub bodies: usize,
    pub volume: f64,
    pub area: f64,
    pub com: [f64; 3],
    /// min x, y, z, max x, y, z.
    pub bbox: [f64; 6],
    pub faces: usize,
    pub edges: usize,
    /// The worst relative difference between a face's triangles' area and its exact area;
    /// `None` for values Fusion recorded.
    pub mesh: Option<f64>,
}

pub fn measure(parts: &[Part]) -> Measured {
    let (mut volume, mut area, mut faces, mut edges, mut mesh) = (0.0, 0.0, 0, 0, 0.0f64);
    let mut moment = [0.0; 3];
    let mut bbox = [
        f64::INFINITY,
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    let solids: Vec<&Part> = parts.iter().filter(|p| p.kind == PartKind::Solid).collect();
    for p in &solids {
        let s = &p.solid;
        faces += s.faces.len();
        edges += s.edges.len();
        if let Some(m) = &p.mass {
            volume += m.volume;
            area += m.surface_area;
            let c = [m.center_of_mass.x, m.center_of_mass.y, m.center_of_mass.z];
            for k in 0..3 {
                moment[k] += m.volume * c[k];
            }
        }
        for f in &s.faces {
            let Some(exact) = f.area else { continue };
            let triangles: f64 = (f.first_triangle..f.first_triangle + f.triangle_count)
                .map(|t| {
                    let q = |k: usize| s.positions[s.indices[3 * t + k] as usize];
                    let (a, b) = (sub(q(1), q(0)), sub(q(2), q(0)));
                    let n = [
                        a[1] * b[2] - a[2] * b[1],
                        a[2] * b[0] - a[0] * b[2],
                        a[0] * b[1] - a[1] * b[0],
                    ];
                    0.5 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt()
                })
                .sum();
            mesh = mesh.max((triangles - exact).abs() / exact.max(1e-9));
        }
        for q in &s.positions {
            for k in 0..3 {
                bbox[k] = bbox[k].min(q[k]);
                bbox[k + 3] = bbox[k + 3].max(q[k]);
            }
        }
    }
    Measured {
        bodies: solids.len(),
        volume,
        area,
        com: moment.map(|x| if volume > 0.0 { x / volume } else { 0.0 }),
        bbox,
        faces,
        edges,
        mesh: Some(mesh),
    }
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

impl Measured {
    /// What Fusion recorded of a design (its JSON's `properties`), in mm.
    pub fn recorded(props: &Value) -> Option<Self> {
        let p3 = |v: &Value| Some([v["x"].as_f64()?, v["y"].as_f64()?, v["z"].as_f64()?]);
        let lo = p3(&props["bounding_box"]["min_point"])?;
        let hi = p3(&props["bounding_box"]["max_point"])?;
        Some(Self {
            bodies: props["body_count"].as_u64()? as usize,
            volume: props["volume"].as_f64()? * 1e3,
            area: props["area"].as_f64()? * 1e2,
            com: p3(&props["center_of_mass"])?.map(|x| x * 10.0),
            bbox: [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]].map(|x| x * 10.0),
            faces: props["face_count"].as_u64()? as usize,
            edges: props["edge_count"].as_u64()? as usize,
            mesh: None,
        })
    }

    /// [`Self::json`] read back (its mesh check left out).
    pub fn from_json(v: &Value) -> Option<Self> {
        let n = |k: &str, i: usize| v[k][i].as_f64();
        Some(Self {
            bodies: v["bodies"].as_u64()? as usize,
            volume: v["volume"].as_f64()?,
            area: v["area"].as_f64()?,
            com: [n("com", 0)?, n("com", 1)?, n("com", 2)?],
            bbox: [
                n("bbox", 0)?,
                n("bbox", 1)?,
                n("bbox", 2)?,
                n("bbox", 3)?,
                n("bbox", 4)?,
                n("bbox", 5)?,
            ],
            faces: v["faces"].as_u64()? as usize,
            edges: v["edges"].as_u64()? as usize,
            mesh: None,
        })
    }

    pub fn json(&self) -> Value {
        json!({
            "bodies": self.bodies, "volume": self.volume, "area": self.area, "com": self.com,
            "bbox": self.bbox, "faces": self.faces, "edges": self.edges, "mesh": self.mesh,
        })
    }

    pub fn diagonal(&self) -> f64 {
        (0..3)
            .map(|k| (self.bbox[k + 3] - self.bbox[k]).powi(2))
            .sum::<f64>()
            .sqrt()
    }
}

/// Volume and area: relative.
pub const REL_TOL: f64 = 1e-3;
/// Centre of mass and extent: this fraction of the extent's diagonal.
pub const ABS_FRAC: f64 = 1e-3;
/// Each face's triangles against its exact area.
pub const MESH_TOL: f64 = 2e-2;

/// How `got` differs from `want`: a name per kind of difference ("volume", "faces", …) with
/// the difference said, none when it is the same part.
pub fn differences(got: &Measured, want: &Measured) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    if got.bodies != want.bodies {
        out.push(("bodies", format!("{} for {}", got.bodies, want.bodies)));
    }
    let rel = |a: f64, b: f64| (a - b).abs() / b.abs().max(1e-9);
    if rel(got.volume, want.volume) > REL_TOL {
        out.push((
            "volume",
            format!("{:.6} for {:.6} mm³", got.volume, want.volume),
        ));
    }
    if rel(got.area, want.area) > REL_TOL {
        out.push(("area", format!("{:.6} for {:.6} mm²", got.area, want.area)));
    }
    let tol = ABS_FRAC * want.diagonal().max(1e-6);
    let dc = (0..3)
        .map(|k| (got.com[k] - want.com[k]).abs())
        .fold(0.0, f64::max);
    if dc > tol && want.volume > 0.0 {
        out.push(("centre of mass", format!("{dc:.6} mm off")));
    }
    let db = (0..6)
        .map(|k| (got.bbox[k] - want.bbox[k]).abs())
        .fold(0.0, f64::max);
    if db.is_nan() || db > tol.max(0.05) {
        out.push(("extent", format!("{db:.6} mm off")));
    }
    if got.faces != want.faces {
        out.push(("faces", format!("{} for {}", got.faces, want.faces)));
    }
    if got.edges != want.edges {
        out.push(("edges", format!("{} for {}", got.edges, want.edges)));
    }
    if got.mesh.is_some_and(|m| m > MESH_TOL) {
        out.push((
            "mesh",
            format!("a face's triangles {:.3} off its area", got.mesh.unwrap()),
        ));
    }
    out
}
