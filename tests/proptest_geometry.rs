//! Property-based tests with independent oracles for the geometry predicates.
//!
//! Each property states something a second, simpler source of truth agrees
//! with: the closed-form volume of a cube, the winding number of a point
//! (1 inside, 0 outside), the genus of a torus, invariance under a rigid
//! motion. They are the cheap half of the rig — they catch what a bounded
//! model checker cannot reach, and they run in normal CI.

use pac_rattle::core_stats::Interval;
use pac_rattle::geom_mesh::{Mesh, Point3D};
use pac_rattle::minimal;
use pac_rattle::proofs::conformal_quantile_index;
use proptest::prelude::*;

fn scaled(mesh: &Mesh, factor: f64) -> Mesh {
    Mesh {
        vertices: mesh
            .vertices
            .iter()
            .map(|v| Point3D::new(v.x * factor, v.y * factor, v.z * factor))
            .collect(),
        faces: mesh.faces.clone(),
    }
}

/// A closed torus: genus 1, one shell.
fn torus(major: f64, minor: f64, rings: usize, sides: usize) -> Mesh {
    let mut vertices = Vec::new();
    for ring in 0..rings {
        let u = 2.0 * std::f64::consts::PI * ring as f64 / rings as f64;
        for side in 0..sides {
            let v = 2.0 * std::f64::consts::PI * side as f64 / sides as f64;
            let radius = major + minor * v.cos();
            vertices.push(Point3D::new(
                radius * u.cos(),
                minor * v.sin(),
                radius * u.sin(),
            ));
        }
    }
    let mut faces = Vec::new();
    for ring in 0..rings {
        for side in 0..sides {
            let a = ring * sides + side;
            let b = ((ring + 1) % rings) * sides + side;
            let c = ((ring + 1) % rings) * sides + (side + 1) % sides;
            let d = ring * sides + (side + 1) % sides;
            faces.push(vec![a, b, c, d]);
        }
    }
    Mesh { vertices, faces }
}

proptest! {
    /// The cube's volume is its side cubed — the closed-form oracle.
    #[test]
    fn volume_scales_with_the_cube_side(side in 1.0f64..500.0) {
        let cube = scaled(&minimal::cube().mesh, side / 400.0);
        let volume = cube.compute_signed_volume();
        prop_assert!((volume - side.powi(3)).abs() <= side.powi(3) * 1e-9,
            "volume {} != {}", volume, side.powi(3));
    }

    /// Winding number: 1 inside a closed cube, 0 outside — and `contains`
    /// agrees with the sign of the point's offset from the cube's half-side.
    #[test]
    fn winding_number_is_one_inside_and_zero_outside(
        x in -600.0f64..600.0,
        y in -600.0f64..600.0,
        z in -600.0f64..600.0,
    ) {
        let cube = minimal::cube().mesh; // spans -200..200
        let point = Point3D::new(x, y, z);
        let inside = x.abs() < 200.0 && y.abs() < 200.0 && z.abs() < 200.0;
        let w = cube.winding_number(&point);
        if inside {
            prop_assert!((w.abs() - 1.0).abs() < 1e-6, "inside winding {}", w);
        } else {
            prop_assert!(w.abs() < 1e-6, "outside winding {}", w);
        }
        prop_assert_eq!(cube.contains(&point), inside);
    }

    /// A convex solid does not intersect itself at any scale.
    #[test]
    fn a_scaled_cube_has_no_self_intersection(factor in 0.01f64..100.0) {
        let cube = scaled(&minimal::cube().mesh, factor);
        prop_assert!(cube.first_self_intersection().is_none());
    }

    /// Genus, shells and the Euler characteristic are invariant under scale.
    #[test]
    fn topology_is_scale_invariant(factor in 0.01f64..100.0) {
        let cube = minimal::cube().mesh;
        let big = scaled(&cube, factor);
        prop_assert_eq!(cube.euler_characteristic().0, big.euler_characteristic().0);
        prop_assert_eq!(cube.genus(), big.genus());
        prop_assert_eq!(cube.connected_components(), big.connected_components());
    }

    /// A torus is genus 1, one shell, chi = 0, and watertight — the oracle for
    /// the genus arithmetic.
    #[test]
    fn a_torus_is_genus_one(
        major in 150.0f64..400.0,
        minor_frac in 0.1f64..0.45,
        rings in 8usize..24,
        sides in 6usize..14,
    ) {
        let minor = major * minor_frac;
        let t = torus(major, minor, rings, sides);
        prop_assert_eq!(t.euler_characteristic().0, 0);
        prop_assert_eq!(t.genus(), Some(1));
        prop_assert_eq!(t.connected_components(), 1);
        prop_assert!(t.verify_manifold_and_no_flaps().is_ok());
    }

    /// Two disjoint boxes are two shells, and the genus of the union is 0.
    #[test]
    fn two_disjoint_boxes_are_two_shells(gap in 1.0f64..1000.0) {
        let a = minimal::cube().mesh;
        let mut union = a.clone();
        let base = union.vertices.len();
        union.vertices.extend(a.vertices.iter().map(|v| Point3D::new(v.x + 400.0 + gap, v.y, v.z)));
        union.faces.extend(a.faces.iter().map(|f| f.iter().map(|&i| i + base).collect::<Vec<_>>()));
        prop_assert_eq!(union.connected_components(), 2);
        prop_assert_eq!(union.genus(), Some(0));
        prop_assert!(union.first_self_intersection().is_none());
    }

    /// Welding an unwelded cube (one copy of each corner per face) restores
    /// the genus-0 closed surface.
    #[test]
    fn welding_an_unwelded_cube_restores_the_topology(_dummy in 0u8..2) {
        // Every face carries its own four corners.
        let corners = [
            Point3D::new(0.0, 0.0, 0.0), Point3D::new(10.0, 0.0, 0.0),
            Point3D::new(10.0, 10.0, 0.0), Point3D::new(0.0, 10.0, 0.0),
            Point3D::new(0.0, 0.0, 10.0), Point3D::new(10.0, 0.0, 10.0),
            Point3D::new(10.0, 10.0, 10.0), Point3D::new(0.0, 10.0, 10.0),
        ];
        let faces = [[0usize,1,2,3],[1,5,6,2],[5,4,7,6],[4,0,3,7],[3,2,6,7],[4,5,1,0]];
        let mut vertices = Vec::new();
        let mut mesh_faces = Vec::new();
        for face in faces {
            let base = vertices.len();
            for &c in &face { vertices.push(corners[c]); }
            mesh_faces.push((base..base + 4).collect());
        }
        let raw = Mesh { vertices, faces: mesh_faces };
        prop_assert!(raw.verify_manifold_and_no_flaps().is_err());
        let welded = raw.welded(1e-6);
        prop_assert_eq!(welded.euler_characteristic().0, 2);
        prop_assert_eq!(welded.genus(), Some(0));
        prop_assert!(welded.verify_manifold_and_no_flaps().is_ok());
    }

    /// The split-conformal quantile index is inside the calibration set for
    /// any coverage level in [0, 1) and any non-empty set.
    #[test]
    fn conformal_quantile_index_is_in_range(n in 1usize..256, alpha in 0.0f64..0.999999) {
        let index = conformal_quantile_index(n, alpha);
        prop_assert!(index < n, "index {} of {}", index, n);
    }

    /// A closed interval contains exactly the values between its ends.
    #[test]
    fn interval_contains_is_the_closed_interval(
        low in -1000.0f64..1000.0, width in 0.0f64..1000.0, value in -2000.0f64..2000.0,
    ) {
        let interval = Interval::new(low, low + width);
        prop_assert_eq!(interval.contains(value), value >= low && value <= low + width);
    }
}
