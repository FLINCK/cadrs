//! The surface a ball rolling along two faces sweeps between its contacts with them, in closed
//! form: a constant-radius fillet whose ball's centre runs along an exact curve between faces
//! whose normals at the contacts are known from the centre alone (a plane's, a cylinder's, a
//! sphere's).
//!
//! The ball's centre keeps the radius from both faces, so it moves square to both contacts'
//! directions: each section is the great-circle arc between them, in the plane square to the
//! centre's curve. The surface is that arc's point,
//!
//! `S(u, v) = c(u) + r (cos(vθ) e₁ + sin(vθ) e₂)`,
//!
//! `c` the centre's curve, `e₁` the unit direction to the first contact, `e₂` the unit vector
//! square to it in the section toward the second, `θ(u)` the angle between the two: v = 0 on
//! the first face and 1 on the second, the arc's angle shared out evenly between.

use super::curve::Curve;
use super::math::*;
use super::nurbs::NurbsSurface;
use super::tol;

/// The unit direction from a rolling ball's centre to its contact with a face, which the centre
/// alone gives.
#[derive(Debug, Clone, PartialEq)]
pub enum Toward {
    /// A plane: the same everywhere.
    Fixed(V3),
    /// A cylinder about the line through `o` along the unit `z`: square to that line, away
    /// from it (`sign` 1) or to it (−1).
    #[allow(missing_docs)]
    Axis { o: P3, z: V3, sign: f64 },
    /// A sphere about `o`: away from it (`sign` 1) or to it (−1).
    #[allow(missing_docs)]
    Point { o: P3, sign: f64 },
}

/// A value along the centre's curve with its first and second derivatives.
#[derive(Clone, Copy)]
struct J<T>(T, T, T);

type Js = J<f64>;
type Jv = J<V3>;

impl Js {
    fn mul(self, o: Js) -> Js {
        J(
            self.0 * o.0,
            self.0 * o.1 + self.1 * o.0,
            self.0 * o.2 + 2.0 * self.1 * o.1 + self.2 * o.0,
        )
    }

    /// `f(self)`, from f and its first two derivatives at the value.
    fn map(self, f: f64, f1: f64, f2: f64) -> Js {
        J(f, f1 * self.1, f2 * self.1 * self.1 + f1 * self.2)
    }

    fn recip(self) -> Js {
        let i = 1.0 / self.0;
        self.map(i, -i * i, 2.0 * i * i * i)
    }

    fn sqrt(self) -> Js {
        let s = self.0.sqrt();
        self.map(s, 0.5 / s, -0.25 / (s * self.0))
    }

    fn sin_cos(self) -> (Js, Js) {
        let (s, c) = self.0.sin_cos();
        (self.map(s, c, -s), self.map(c, -s, -c))
    }
}

impl Jv {
    fn dot(self, o: Jv) -> Js {
        J(
            self.0.dot(&o.0),
            self.0.dot(&o.1) + self.1.dot(&o.0),
            self.0.dot(&o.2) + 2.0 * self.1.dot(&o.1) + self.2.dot(&o.0),
        )
    }

    fn scale(self, s: Js) -> Jv {
        J(
            self.0 * s.0,
            self.0 * s.1 + self.1 * s.0,
            self.0 * s.2 + self.1 * (2.0 * s.1) + self.2 * s.0,
        )
    }

    fn add(self, o: Jv) -> Jv {
        J(self.0 + o.0, self.1 + o.1, self.2 + o.2)
    }

    fn unit(self) -> Jv {
        self.scale(self.dot(self).sqrt().recip())
    }
}

impl Toward {
    /// The direction at a centre moving as `c` does.
    fn at(&self, c: &(P3, V3, V3)) -> Jv {
        match self {
            Toward::Fixed(n) => J(*n, V3::zeros(), V3::zeros()),
            Toward::Axis { o, z, sign } => {
                let square = |w: V3| (w - z * w.dot(z)) * *sign;
                J(square(c.0 - o), square(c.1), square(c.2)).unit()
            }
            Toward::Point { o, sign } => J((c.0 - o) * *sign, c.1 * *sign, c.2 * *sign).unit(),
        }
    }

    fn transformed(&self, m: &Affine) -> Toward {
        let dir = |v: &V3| m.vector(v) / m.scale();
        match self {
            Toward::Fixed(n) => Toward::Fixed(dir(n)),
            Toward::Axis { o, z, sign } => Toward::Axis {
                o: m.point(o),
                z: dir(z),
                sign: *sign,
            },
            Toward::Point { o, sign } => Toward::Point {
                o: m.point(o),
                sign: *sign,
            },
        }
    }
}

/// A rolling ball's surface (see the module docs).
#[derive(Debug, Clone, PartialEq)]
pub struct RollingBall {
    /// The curve the ball's centre runs along; u is its parameter.
    pub spine: Curve,
    /// The direction to each face's contact.
    pub to: [Toward; 2],
    /// The ball's radius.
    pub r: f64,
}

/// A section's frame along the spine: the centre, the two unit vectors its arc is drawn with,
/// and the arc's angle.
struct Section {
    c: Jv,
    e1: Jv,
    e2: Jv,
    theta: Js,
}

impl RollingBall {
    fn section(&self, u: f64) -> Section {
        let (p, d1, d2) = self.spine.d2(u);
        let (m1, m2) = (self.to[0].at(&(p, d1, d2)), self.to[1].at(&(p, d1, d2)));
        let cos = m1.dot(m2);
        let one = J(1.0, 0.0, 0.0);
        let sin = J(one.0 - cos.mul(cos).0, -cos.mul(cos).1, -cos.mul(cos).2).sqrt();
        // θ = atan2(sin, cos): θ′ = cos sin′ − sin cos′, and that once more.
        let t1 = cos.0 * sin.1 - sin.0 * cos.1;
        let theta = J(sin.0.atan2(cos.0), t1, cos.0 * sin.2 - sin.0 * cos.2);
        let e2 = m2
            .add(m1.scale(J(-cos.0, -cos.1, -cos.2)))
            .scale(sin.recip());
        Section {
            c: J(p.coords, d1, d2),
            e1: m1,
            e2,
            theta,
        }
    }

    /// The arc's angle at `u`: between the directions to the two contacts.
    pub fn angle(&self, u: f64) -> f64 {
        self.section(u).theta.0
    }

    /// The point and the derivatives S, Su, Sv, Suu, Suv, Svv.
    pub fn d2(&self, u: f64, v: f64) -> [V3; 6] {
        let s = self.section(u);
        let phi = J(s.theta.0 * v, s.theta.1 * v, s.theta.2 * v);
        let (sin, cos) = phi.sin_cos();
        let out = s.e1.scale(cos).add(s.e2.scale(sin));
        // (∂/∂v of the arc's direction, by θ.)
        let round =
            s.e1.scale(J(-sin.0, -sin.1, -sin.2))
                .add(s.e2.scale(cos))
                .scale(s.theta);
        [
            s.c.0 + out.0 * self.r,
            s.c.1 + out.1 * self.r,
            round.0 * self.r,
            s.c.2 + out.2 * self.r,
            round.1 * self.r,
            out.0 * (-self.r * s.theta.0 * s.theta.0),
        ]
    }

    /// The surface's point.
    pub fn point(&self, u: f64, v: f64) -> P3 {
        let s = self.section(u);
        let (sin, cos) = (s.theta.0 * v).sin_cos();
        P3::from(s.c.0 + (s.e1.0 * cos + s.e2.0 * sin) * self.r)
    }

    /// The spine's parameter range (a turn for one that closes).
    pub fn u_range(&self) -> (f64, f64) {
        self.spine
            .nurbs_range()
            .unwrap_or(if self.spine.is_periodic() {
                (0.0, TAU)
            } else {
                (-1e4, 1e4)
            })
    }

    /// The (u, v) of the surface's point nearest `p`: the surface's normals run through the
    /// spine square to it, so u is where the spine comes nearest, and v the angle of `p` round
    /// the section there.
    pub fn project(&self, p: &P3, hint: Option<(f64, f64)>) -> (f64, f64) {
        let (lo, hi) = match (self.spine.nurbs_range(), hint) {
            (Some(r), _) => r,
            (None, Some((hu, _))) if self.spine.is_periodic() => (hu - PI, hu + PI),
            (None, None) if self.spine.is_periodic() => (0.0, TAU),
            (None, Some((hu, _))) => (hu - 1e4, hu + 1e4),
            (None, None) => (-1e4, 1e4),
        };
        let u = self.spine.closest(p, lo, hi);
        let s = self.section(u);
        let d = p.coords - s.c.0;
        let phi = d.dot(&s.e2.0).atan2(d.dot(&s.e1.0));
        (u, phi / s.theta.0.max(tol::TINY))
    }

    /// The signed distance from `p` to the whole tube the ball sweeps, which the surface is a
    /// strip of (positive on its natural normal's side): no point of the surface is nearer.
    /// None for a centre's curve that isn't an ellipse or a circle.
    pub fn tube_distance(&self, p: &P3) -> Option<f64> {
        if !self.spine.is_periodic() {
            return None;
        }
        // (An ellipse has two nearest points to choose from at most: from each dip of the
        // distance round it.)
        const ROUND: usize = 32;
        let step = TAU / ROUND as f64;
        let d: [f64; ROUND] =
            std::array::from_fn(|i| (self.spine.point(step * i as f64) - p).norm_squared());
        let mut best = (0.0, f64::INFINITY);
        for i in 0..ROUND {
            if d[i] > d[(i + ROUND - 1) % ROUND] || d[i] > d[(i + 1) % ROUND] {
                continue;
            }
            let t = step * i as f64;
            let u = self.spine.closest(p, t - step, t + step);
            let e = (self.spine.point(u) - p).norm();
            if e < best.1 {
                best = (u, e);
            }
        }
        let s = self.section(best.0);
        // The natural normal points away from the centre where (c′, e₁, e₂) is left-handed.
        let out = -s.c.1.dot(&s.e1.0.cross(&s.e2.0)).signum();
        Some((best.1 - self.r) * out)
    }

    /// The surface moved by `m` (a rigid motion or an even scale).
    pub fn transformed(&self, m: &Affine) -> RollingBall {
        RollingBall {
            spine: self.spine.transformed(m),
            to: [self.to[0].transformed(m), self.to[1].transformed(m)],
            r: self.r * m.scale(),
        }
    }

    /// The surface over a parameter rectangle as a B-spline on the same parameters, within
    /// `tol`.
    pub fn fitted(&self, u: (f64, f64), v: (f64, f64), tol: f64) -> Option<NurbsSurface> {
        let turn = self.angle(0.5 * (u.0 + u.1)).max(tol::TANGENT);
        let nu = ((u.1 - u.0).abs() * self.spine.tangent(u.0).norm() / (4.0 * self.r)).ceil();
        let nv = ((v.1 - v.0).abs() * turn / 0.4).ceil();
        super::sweep_pipe::fit_patch(
            &|a, b| self.point(a, b),
            (u, v),
            ((nu as usize).clamp(4, 64), (nv as usize).clamp(2, 16)),
            tol,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The round of a radius-5 cylinder's slanted top grown by a half: the ball's centre on the
    /// crease's ellipse, its contacts along the plane's normal and out from the axis.
    fn slanted() -> RollingBall {
        let n = V3::new(-0.2, 0.0, 1.0).normalize();
        RollingBall {
            spine: Curve::Ellipse {
                c: P3::new(0.0, 0.0, 14.0),
                x: V3::new(1.0, 0.0, 0.2).normalize(),
                y: V3::y(),
                a: 5.0 * 1.04f64.sqrt(),
                b: 5.0,
            },
            to: [
                Toward::Fixed(n),
                Toward::Axis {
                    o: P3::origin(),
                    z: V3::z(),
                    sign: 1.0,
                },
            ],
            r: 0.5,
        }
    }

    #[test]
    fn its_edges_lie_on_the_faces_and_its_sections_are_arcs() {
        let s = slanted();
        let n = V3::new(-0.2, 0.0, 1.0).normalize();
        for i in 0..40 {
            let u = TAU * i as f64 / 40.0;
            let c = s.spine.point(u);
            // v = 0 on the plane moved a half out, v = 1 on the cylinder of radius 5.5.
            let (a, z) = (s.point(u, 0.0), s.point(u, 1.0));
            assert!(((a - P3::new(0.0, 0.0, 14.0)).dot(&n) - 0.5).abs() < tol::REL_FINE);
            assert!((z.x.hypot(z.y) - 5.5).abs() < tol::REL_FINE);
            for j in 0..=8 {
                let p = s.point(u, j as f64 / 8.0);
                assert!(((p - c).norm() - 0.5).abs() < tol::REL_FINE);
                assert!((p - c).dot(&s.spine.tangent(u)).abs() < tol::REL_FINE);
            }
        }
    }

    #[test]
    fn its_derivatives_are_its_differences() {
        let s = slanted();
        let h = 0.1 * tol::TANGENT;
        for (u, v) in [(0.3, 0.2), (1.7, 0.5), (3.9, 0.9), (5.5, 0.0), (2.2, 1.0)] {
            let d = s.d2(u, v);
            let at = |a: f64, b: f64| s.point(u + a * h, v + b * h).coords;
            let first = |a: f64, b: f64| (at(a, b) - at(-a, -b)) / (2.0 * h);
            let second = |a: f64, b: f64| (at(a, b) - at(0.0, 0.0) * 2.0 + at(-a, -b)) / (h * h);
            let cross =
                (at(1.0, 1.0) - at(1.0, -1.0) - at(-1.0, 1.0) + at(-1.0, -1.0)) / (4.0 * h * h);
            assert!((d[0] - at(0.0, 0.0)).norm() < tol::REL_FINE);
            assert!(
                (d[1] - first(1.0, 0.0)).norm() < tol::REL_POINT,
                "Su at {u} {v}"
            );
            assert!(
                (d[2] - first(0.0, 1.0)).norm() < tol::REL_POINT,
                "Sv at {u} {v}"
            );
            assert!(
                (d[3] - second(1.0, 0.0)).norm() < 10.0 * tol::REL_POINT,
                "Suu at {u} {v}"
            );
            assert!(
                (d[4] - cross).norm() < 10.0 * tol::REL_POINT,
                "Suv at {u} {v}"
            );
            assert!(
                (d[5] - second(0.0, 1.0)).norm() < 10.0 * tol::REL_POINT,
                "Svv at {u} {v}"
            );
        }
    }

    #[test]
    fn a_point_off_it_projects_to_its_foot() {
        let s = slanted();
        for (u, v, off) in [(0.4, 0.3, 0.1), (2.0, 0.7, -0.05), (4.4, 0.05, 0.2)] {
            let d = s.d2(u, v);
            let n = d[1].cross(&d[2]).normalize();
            let p = P3::from(d[0] + n * off);
            let (pu, pv) = s.project(&p, Some((u, v)));
            assert!(
                (pu - u).abs() < tol::REL && (pv - v).abs() < tol::REL,
                "{pu} {pv}"
            );
        }
    }

    #[test]
    fn its_tubes_distance_is_the_nearest_sections() {
        let s = slanted();
        for (i, p) in [
            P3::new(7.0, 1.0, 15.0),
            P3::new(0.1, -0.2, 14.0),
            P3::new(-3.0, 4.5, 13.2),
            P3::new(0.0, 0.0, 30.0),
            P3::new(4.9, 0.3, 14.9),
        ]
        .iter()
        .enumerate()
        {
            let brute = (0..20000)
                .map(|k| (s.spine.point(TAU * k as f64 / 20000.0) - p).norm())
                .fold(f64::INFINITY, f64::min)
                - s.r;
            let got = s.tube_distance(p).unwrap();
            assert!(
                (got.abs() - brute.abs()).abs() < 10.0 * tol::REL_POINT,
                "{i}: {got} vs {brute}"
            );
            // Its sign is the natural normal's side.
            let (u, v) = s.project(p, None);
            let [q, su, sv, ..] = s.d2(u, v);
            let side = su.cross(&sv).dot(&(p.coords - q));
            assert!(side * got >= 0.0, "{i}: {side} vs {got}");
        }
    }
}
