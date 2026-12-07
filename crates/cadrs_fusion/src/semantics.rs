//! Fusion's extrude settings as a cadrs extrude: what the `.f3d` records and the gallery's
//! JSON (the Fusion API's `ExtrudeFeature`) both say, in mm and radians.

use cadrs_core::document::{BodyType, BooleanOp, EndCondition, EndType, ExtrudeFeature, Offset};
use cadrs_core::draft::{ExtrudeDraft, SecondDraft};

/// How far an extrude runs, on the profile plane's normal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Extent {
    /// `distance` along the normal (negative: against it).
    OneSide { distance: f64, taper: f64 },
    /// `distance` each side of the profile.
    Symmetric { distance: f64, taper: f64 },
    /// From `two` against the normal to `one` along it (each signed: both may lie on one side).
    TwoSides {
        one: f64,
        two: f64,
        taper_one: f64,
        taper_two: f64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Extrude {
    pub op: BooleanOp,
    /// A solid, not a surface.
    pub solid: bool,
    /// The profile's normal is against the cadrs plane's.
    pub reversed: bool,
    pub extent: Extent,
    /// The start moved off the profile plane, along its normal.
    pub start_offset: f64,
}

fn mm(v: f64) -> String {
    format!("{} mm", cadrs_cadir::fmt_num(v))
}

/// Fusion's taper angle as a draft: positive leans the sides out.
fn draft(taper: f64) -> Option<ExtrudeDraft> {
    (taper.abs() > 1e-12).then(|| {
        let deg = taper.abs().to_degrees();
        ExtrudeDraft {
            angle: deg,
            expr: format!("{} deg", cadrs_cadir::fmt_num(deg)),
            flip: taper > 0.0,
            ..ExtrudeDraft::default()
        }
    })
}

impl Extrude {
    /// The extrude, its profile left to fill in.
    pub fn feature(&self) -> ExtrudeFeature {
        let mut x = ExtrudeFeature {
            body: if self.solid {
                BodyType::Solid
            } else {
                BodyType::Surface
            },
            op: self.op,
            flip: self.reversed,
            end: EndType::Blind,
            ..ExtrudeFeature::default()
        };
        let mut start = self.start_offset;
        match self.extent {
            Extent::OneSide { distance, taper } => {
                x.flip ^= distance < 0.0;
                x.depth = distance.abs();
                x.draft = draft(taper);
            }
            Extent::Symmetric { distance, taper } => {
                x.symmetric = true;
                x.depth = 2.0 * distance.abs();
                x.draft = draft(taper);
            }
            Extent::TwoSides {
                one,
                two,
                taper_one,
                taper_two,
            } => {
                let (a, b) = ((-two).min(one), (-two).max(one));
                if a < 0.0 && b > 0.0 {
                    x.depth = b;
                    x.second = Some(EndCondition {
                        end: EndType::Blind,
                        depth: -a,
                        depth_expr: mm(-a),
                        ..EndCondition::default()
                    });
                    // (the side along the normal is `one`'s, unless the two crossed over)
                    let (first, second) = if one >= -two {
                        (taper_one, taper_two)
                    } else {
                        (taper_two, taper_one)
                    };
                    x.draft = draft(first);
                    x.second_draft = match draft(second) {
                        Some(d) => SecondDraft::Own(d),
                        None => SecondDraft::None,
                    };
                } else {
                    // (both on one side: a start offset and a depth, the far way flipped)
                    let (near, far) = if a >= 0.0 { (a, b) } else { (-b, -a) };
                    x.flip ^= a < 0.0;
                    x.depth = far - near;
                    x.draft = draft(taper_one);
                    start += if a >= 0.0 { near } else { -near };
                }
            }
        }
        x.depth_expr = mm(x.depth);
        if start.abs() > 1e-9 {
            x.start_offset = Some(Offset {
                value: start.abs(),
                expr: mm(start.abs()),
                // (a flipped offset runs against the extrude's direction)
                flip: (start < 0.0) != (x.flip != self.reversed),
            });
        }
        x
    }
}
