//! Ten procedural assets, generated from scratch, each designed against the
//! specification it is certified against.
//!
//! The pipeline in this crate certifies that an asset matches a specification:
//! a size, a fill floor, and a reference outline. These ten designs are the
//! other half of that pair — generators written against the contracts. Each
//! one builds its rings from a handful of numbers, and the same numbers also
//! declare the size range and the outline it must present.
//!
//! Nothing here reads a file or takes an input: the geometry is a function of
//! the parameters.
//!
//! A "ring" is a closed loop of `(x, z)` points at a height `y`. Stacking rings
//! bottom to top is enough to describe every shape here: a sphere is a stack of
//! circles, a prism a stack of polygons, a pyramid a stack that collapses to a
//! point.

use crate::core_stats::Interval;
use crate::geom_mesh::{MeasurementSpec, Mesh, Point3D};
use crate::projection::{CameraView, Silhouette};

/// A procedural asset: its name, its rings, and the specification it was
/// drawn against.
#[derive(Debug, Clone)]
pub struct Design {
    /// The asset name carried by the certificate.
    pub name: &'static str,
    /// One line about what the shape is.
    pub description: &'static str,
    /// Rings from the lowest `y` to the highest; each is `(y, points)`.
    /// A ring with a single point is a pole.
    pub rings: Vec<(f64, Vec<(f64, f64)>)>,
    /// The smallest fraction of the bounding box the design fills.
    pub min_fill: f64,
}

impl Design {
    /// Builds the mesh from the rings.
    pub fn mesh(&self) -> Mesh {
        loft(&self.rings)
    }

    /// The size range the design declares, read from its own rings.
    ///
    /// It is the envelope the rings describe, with a millimetre of tolerance,
    /// so the measurement audit checks that lofting produced the shape the
    /// design asked for.
    pub fn spec(&self) -> MeasurementSpec {
        let (width, height, depth) = self.extent();
        let tolerance = 1.0;
        MeasurementSpec {
            height_mm: Interval::new(height - tolerance, height + tolerance),
            width_mm: Interval::new(width - tolerance, width + tolerance),
            depth_mm: Interval::new(depth - tolerance, depth + tolerance),
            min_volumetric_ratio: self.min_fill,
            max_genus: 0,
            min_wall_thickness_mm: 0.0,
        }
    }

    /// The width, height and depth the rings span.
    fn extent(&self) -> (f64, f64, f64) {
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut min_z = f64::INFINITY;
        let mut max_z = f64::NEG_INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for (y, points) in &self.rings {
            min_y = min_y.min(*y);
            max_y = max_y.max(*y);
            for (x, z) in points {
                min_x = min_x.min(*x);
                max_x = max_x.max(*x);
                min_z = min_z.min(*z);
                max_z = max_z.max(*z);
            }
        }
        (max_x - min_x, max_y - min_y, max_z - min_z)
    }

    /// The outline the design promises to present from the front.
    ///
    /// It is read off the same rings the mesh is built from — the leftmost and
    /// rightmost point of each ring, which is where the silhouette turns — so
    /// the silhouette audit checks the built geometry against the design, not
    /// against itself.
    pub fn silhouette(&self) -> Silhouette {
        let camera = CameraView::front();
        let mut boundary_points = Vec::new();
        for (y, points) in &self.rings {
            // Project through the same camera the audit uses: the front view
            // looks along -Z, so the screen x is the negated world x. Taking
            // the extremes in world coordinates would be wrong for any shape
            // that is not symmetric about the vertical axis.
            let mut left = f64::INFINITY;
            let mut right = f64::NEG_INFINITY;
            for (x, z) in points {
                let (screen_x, _) = camera.project(&Point3D::new(*x, *y, *z));
                left = left.min(screen_x);
                right = right.max(screen_x);
            }
            boundary_points.push((left, *y));
            boundary_points.push((right, *y));
        }
        Silhouette {
            camera,
            boundary_points,
        }
    }
}

// ---------------------------------------------------------------------------
// Ring primitives
// ---------------------------------------------------------------------------

/// A circle of radius `radius`, sampled at `segments` points.
fn circle(radius: f64, segments: usize) -> Vec<(f64, f64)> {
    (0..segments)
        .map(|index| {
            let angle = 2.0 * std::f64::consts::PI * index as f64 / segments as f64;
            (radius * angle.cos(), radius * angle.sin())
        })
        .collect()
}

/// A regular polygon with `sides` corners, turned by `phase` radians.
fn polygon(radius: f64, sides: usize, phase: f64) -> Vec<(f64, f64)> {
    (0..sides)
        .map(|index| {
            let angle = phase + 2.0 * std::f64::consts::PI * index as f64 / sides as f64;
            (radius * angle.cos(), radius * angle.sin())
        })
        .collect()
}

/// An axis-aligned square of half-width `half`.
fn square(half: f64) -> Vec<(f64, f64)> {
    polygon(
        half * std::f64::consts::SQRT_2,
        4,
        std::f64::consts::FRAC_PI_4,
    )
}

/// A star with `points` tips, alternating between `outer` and `inner`.
fn star(outer: f64, inner: f64, points: usize) -> Vec<(f64, f64)> {
    (0..points * 2)
        .map(|index| {
            let angle = std::f64::consts::PI * index as f64 / points as f64;
            let radius = if index % 2 == 0 { outer } else { inner };
            (radius * angle.cos(), radius * angle.sin())
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Lofting: the one operation that turns rings into a closed surface
// ---------------------------------------------------------------------------

/// Turns a stack of rings into a closed triangle-and-quad surface.
///
/// Each ring is `(y, points)` and every ring with more than one point must
/// have the same number of points, in the same angular order. A ring with one
/// point is a pole. The first and last non-pole rings are capped.
///
/// The winding is the one that faces outward: side quads run
/// `[lower_k, upper_k, upper_k+1, lower_k+1]`, the bottom cap keeps the ring's
/// order and the top cap reverses it.
pub fn loft(rings: &[(f64, Vec<(f64, f64)>)]) -> Mesh {
    let mut vertices = Vec::new();
    let mut faces = Vec::new();
    let mut starts = Vec::with_capacity(rings.len());

    for (y, points) in rings {
        starts.push(vertices.len());
        for (x, z) in points {
            vertices.push(Point3D::new(*x, *y, *z));
        }
    }

    for lower in 0..rings.len() - 1 {
        let upper = lower + 1;
        let (lower_start, lower_points) = (starts[lower], &rings[lower].1);
        let (upper_start, upper_points) = (starts[upper], &rings[upper].1);

        if lower_points.len() == 1 {
            // A pole at the bottom: a fan down to the ring above it.
            let pole = lower_start;
            let count = upper_points.len();
            for k in 0..count {
                faces.push(vec![pole, upper_start + k, upper_start + (k + 1) % count]);
            }
        } else if upper_points.len() == 1 {
            // A pole at the top: a fan up to it.
            let pole = upper_start;
            let count = lower_points.len();
            for k in 0..count {
                faces.push(vec![pole, lower_start + (k + 1) % count, lower_start + k]);
            }
        } else {
            let count = lower_points.len();
            assert_eq!(
                count,
                upper_points.len(),
                "every ring must have the same number of points"
            );
            for k in 0..count {
                faces.push(vec![
                    lower_start + k,
                    upper_start + k,
                    upper_start + (k + 1) % count,
                    lower_start + (k + 1) % count,
                ]);
            }
        }
    }

    // Caps: the bottom ring faces down, the top ring faces up.
    let first = &rings[0].1;
    if first.len() > 1 {
        let base = starts[0];
        faces.push((0..first.len()).map(|k| base + k).collect());
    }
    let last_index = rings.len() - 1;
    let last = &rings[last_index].1;
    if last.len() > 1 {
        let base = starts[last_index];
        faces.push((0..last.len()).rev().map(|k| base + k).collect());
    }

    Mesh { vertices, faces }
}

/// A surface of revolution: a profile of `(radius, y)` revolved around the
/// vertical axis. A radius of zero is a pole.
fn lathe(profile: &[(f64, f64)], segments: usize) -> Vec<(f64, Vec<(f64, f64)>)> {
    // A radius that is zero up to floating-point noise is a pole, not a ring
    // of coincident points: sin(pi) is 3.7e-14, and a 24-vertex ring of points
    // that all sit on the axis self-intersects.
    const POLE: f64 = 1e-9;
    profile
        .iter()
        .map(|(radius, y)| {
            if *radius <= POLE {
                (*y, vec![(0.0, 0.0)])
            } else {
                (*y, circle(*radius, segments))
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// The ten designs
// ---------------------------------------------------------------------------

/// Every design in the collection.
pub fn designs() -> Vec<Design> {
    vec![
        sphere(),
        capsule(),
        barrel(),
        vase(),
        teardrop(),
        hex_prism(),
        obelisk(),
        pyramid(),
        star_badge(),
        gem(),
    ]
}

/// A sphere, lathed from a half circle.
pub fn sphere() -> Design {
    let radius = 300.0;
    let bands = 12;
    let profile: Vec<(f64, f64)> = (0..=bands)
        .map(|band| {
            let angle = std::f64::consts::PI * band as f64 / bands as f64;
            (radius * angle.sin(), radius - radius * angle.cos())
        })
        .collect();
    Design {
        name: "sphere",
        description: "a sphere, lathed from a half circle",
        rings: lathe(&profile, 24),
        min_fill: 0.45,
    }
}

/// A capsule: a cylinder with hemispherical ends.
pub fn capsule() -> Design {
    let radius = 200.0;
    let half_length = 400.0;
    let mut profile = Vec::new();
    let cap_bands = 5;
    for band in 0..=cap_bands {
        let angle = std::f64::consts::FRAC_PI_2 * band as f64 / cap_bands as f64;
        profile.push((radius * angle.sin(), radius - radius * angle.cos()));
    }
    let cylinder_top = radius + 2.0 * half_length;
    for band in 0..=cap_bands {
        let angle = std::f64::consts::FRAC_PI_2 * band as f64 / cap_bands as f64;
        profile.push((radius * angle.cos(), cylinder_top + radius * angle.sin()));
    }
    Design {
        name: "capsule",
        description: "a cylinder with hemispherical ends",
        rings: lathe(&profile, 20),
        min_fill: 0.40,
    }
}

/// A barrel: a cylinder whose waist bulges.
pub fn barrel() -> Design {
    let base = 260.0;
    let bulge = 330.0;
    let height = 600.0;
    let profile = vec![
        (base, 0.0),
        (base + 40.0, height * 0.25),
        (bulge, height * 0.5),
        (base + 40.0, height * 0.75),
        (base, height),
    ];
    Design {
        name: "barrel",
        description: "a cylinder whose waist bulges",
        rings: lathe(&profile, 24),
        min_fill: 0.55,
    }
}

/// A vase: a body that swells, a neck, and a lip.
pub fn vase() -> Design {
    let profile = vec![
        (150.0, 0.0),
        (240.0, 120.0),
        (300.0, 320.0),
        (260.0, 520.0),
        (120.0, 680.0),
        (110.0, 760.0),
        (170.0, 820.0),
        (180.0, 860.0),
    ];
    Design {
        name: "vase",
        description: "a body that swells, a neck, and a lip",
        rings: lathe(&profile, 24),
        min_fill: 0.35,
    }
}

/// A teardrop: pointed at the top, round at the bottom.
pub fn teardrop() -> Design {
    let radius = 250.0;
    let height = 900.0;
    let mut profile = Vec::new();
    let bands = 10;
    for band in 0..=bands {
        let t = band as f64 / bands as f64;
        // A profile that is round at the base and tapers to a point.
        let r = radius * (1.0 - t).sqrt() * (0.35 + 0.65 * (std::f64::consts::PI * t).sin());
        profile.push((r, height * t));
    }
    Design {
        name: "teardrop",
        description: "pointed at the top, round at the bottom",
        rings: lathe(&profile, 24),
        min_fill: 0.15,
    }
}

/// A hexagonal prism: two hexagons joined by six quads.
pub fn hex_prism() -> Design {
    let radius = 250.0;
    let height = 800.0;
    let rings = vec![
        (0.0, polygon(radius, 6, 0.0)),
        (height, polygon(radius, 6, 0.0)),
    ];
    Design {
        name: "hex_prism",
        description: "two hexagons joined by six quads",
        rings,
        min_fill: 0.75,
    }
}

/// An obelisk: a square shaft that tapers toward the top.
pub fn obelisk() -> Design {
    let base = 300.0;
    let top = 120.0;
    let height = 1200.0;
    let rings = vec![
        (0.0, square(base)),
        (height * 0.15, square(base)),
        (height, square(top)),
    ];
    Design {
        name: "obelisk",
        description: "a square shaft that tapers toward the top",
        rings,
        min_fill: 0.20,
    }
}

/// A pyramid: a square base collapsing to a point.
pub fn pyramid() -> Design {
    let base = 300.0;
    let height = 600.0;
    let rings = vec![(0.0, square(base)), (height, vec![(0.0, 0.0)])];
    Design {
        name: "pyramid",
        description: "a square base collapsing to a point",
        rings,
        min_fill: 0.30,
    }
}

/// A five-pointed star extruded into a badge.
pub fn star_badge() -> Design {
    let outer = 300.0;
    let inner = 130.0;
    let thickness = 80.0;
    let rings = vec![
        (0.0, star(outer, inner, 5)),
        (thickness, star(outer, inner, 5)),
    ];
    Design {
        name: "star_badge",
        description: "a five-pointed star extruded into a badge",
        rings,
        min_fill: 0.20,
    }
}

/// A gem: a bicone over an octagonal girdle.
pub fn gem() -> Design {
    let girdle = 250.0;
    let height = 500.0;
    let rings = vec![
        (0.0, vec![(0.0, 0.0)]),
        (height * 0.5, polygon(girdle, 8, 0.0)),
        (height, vec![(0.0, 0.0)]),
    ];
    Design {
        name: "gem",
        description: "a bicone over an octagonal girdle",
        rings,
        min_fill: 0.15,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_design_is_a_single_closed_genus_zero_surface() {
        for design in designs() {
            let mesh = design.mesh();
            let (chi, _, _, _) = mesh.euler_characteristic();
            assert_eq!(chi, 2, "{}: chi = {}", design.name, chi);
            assert!(
                mesh.verify_manifold_and_no_flaps().is_ok(),
                "{}: {}",
                design.name,
                mesh.verify_manifold_and_no_flaps().unwrap_err()
            );
        }
    }

    #[test]
    fn every_design_matches_the_size_it_declares() {
        for design in designs() {
            let mesh = design.mesh();
            assert!(
                design.spec().verify_mesh_dimensions(&mesh).is_ok(),
                "{}: {}",
                design.name,
                design.spec().verify_mesh_dimensions(&mesh).unwrap_err()
            );
        }
    }

    #[test]
    fn every_design_fills_at_least_the_floor_it_declares() {
        for design in designs() {
            let mesh = design.mesh();
            assert!(
                design.spec().verify_volumetric_integrity(&mesh).is_ok(),
                "{}: {}",
                design.name,
                design
                    .spec()
                    .verify_volumetric_integrity(&mesh)
                    .unwrap_err()
            );
        }
    }

    #[test]
    fn there_are_ten_designs_with_distinct_names() {
        let designs = designs();
        assert_eq!(designs.len(), 10);
        let mut names: Vec<&str> = designs.iter().map(|design| design.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 10);
    }
}
