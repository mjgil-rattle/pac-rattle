//! Ten minimal closed genus-0 solids.
//!
//! "Minimal" means as few vertices as a closed genus-0 polyhedron can have, in
//! ascending order: 4, 5, 5, 6, 6, 6, 7, 7, 8, 8. Each is the smallest solid
//! that makes a particular point about what a *volume* is that a 2D view is
//! not.
//!
//! A 2D field (`Era_k : (u, v) -> (d, palette_t)` in the design document)
//! renders the outline these solids cast. It cannot see the faces behind the
//! outline, the volume they enclose, or whether the surface is closed at all
//! — a flat cut-out of the same outline is indistinguishable to it. The
//! seven contracts in this crate are statements about the solid: it has an
//! Euler characteristic of 2, its edges are shared by exactly two faces, and
//! the volume it encloses fills a declared share of its box.

use crate::geom_mesh::{Mesh, Point3D};

/// One minimal solid.
#[derive(Debug, Clone)]
pub struct MinimalSolid {
    /// The name carried by the certificate.
    pub name: &'static str,
    /// What it is, in a line.
    pub description: &'static str,
    /// The polygon faces, for the report.
    pub faces: usize,
    /// The solid.
    pub mesh: Mesh,
}

/// The ten solids, smallest first.
pub fn solids() -> Vec<MinimalSolid> {
    vec![
        tetrahedron(),
        square_pyramid(),
        triangular_bipyramid(),
        octahedron(),
        triangular_prism(),
        pentagonal_pyramid(),
        pentagonal_bipyramid(),
        hexagonal_pyramid(),
        cube(),
        square_antiprism(),
    ]
}

/// A regular tetrahedron: the smallest closed surface, 4 vertices, 4 triangles.
pub fn tetrahedron() -> MinimalSolid {
    let s = 170.0;
    let vertices = vec![
        Point3D::new(s, s, s),
        Point3D::new(s, -s, -s),
        Point3D::new(-s, s, -s),
        Point3D::new(-s, -s, s),
    ];
    let faces = vec![vec![0, 1, 2], vec![0, 3, 1], vec![0, 2, 3], vec![1, 3, 2]];
    MinimalSolid {
        name: "tetrahedron",
        description: "4 vertices, 4 triangles",
        faces: 4,
        mesh: outward(&vertices, faces),
    }
}

/// A square pyramid: 5 vertices — a square base and one apex.
pub fn square_pyramid() -> MinimalSolid {
    let half = 200.0;
    let vertices = vec![
        Point3D::new(-half, -half, 0.0),
        Point3D::new(half, -half, 0.0),
        Point3D::new(half, half, 0.0),
        Point3D::new(-half, half, 0.0),
        Point3D::new(0.0, 0.0, 300.0),
    ];
    let faces = vec![
        vec![0, 1, 2, 3],
        vec![0, 1, 4],
        vec![1, 2, 4],
        vec![2, 3, 4],
        vec![3, 0, 4],
    ];
    MinimalSolid {
        name: "square_pyramid",
        description: "5 vertices, a square base and one apex",
        faces: 5,
        mesh: outward(&vertices, faces),
    }
}

/// A triangular bipyramid: 5 vertices — a triangle with an apex on each side.
pub fn triangular_bipyramid() -> MinimalSolid {
    let ring = ring(3, 220.0, 0.0);
    let mut vertices = ring;
    vertices.push(Point3D::new(0.0, 0.0, 240.0));
    vertices.push(Point3D::new(0.0, 0.0, -240.0));
    let faces = vec![
        vec![0, 1, 3],
        vec![1, 2, 3],
        vec![2, 0, 3],
        vec![1, 0, 4],
        vec![2, 1, 4],
        vec![0, 2, 4],
    ];
    MinimalSolid {
        name: "triangular_bipyramid",
        description: "5 vertices, a triangle with an apex on each side",
        faces: 6,
        mesh: outward(&vertices, faces),
    }
}

/// A regular octahedron: 6 vertices, 8 triangles.
pub fn octahedron() -> MinimalSolid {
    let ring = ring(4, 200.0, std::f64::consts::FRAC_PI_4);
    let mut vertices = ring;
    vertices.push(Point3D::new(0.0, 0.0, 200.0));
    vertices.push(Point3D::new(0.0, 0.0, -200.0));
    let mut faces = Vec::new();
    for k in 0..4 {
        faces.push(vec![k, (k + 1) % 4, 4]);
        faces.push(vec![(k + 1) % 4, k, 5]);
    }
    MinimalSolid {
        name: "octahedron",
        description: "6 vertices, 8 triangles",
        faces: 8,
        mesh: outward(&vertices, faces),
    }
}

/// A triangular prism: 6 vertices, two triangles joined by three quads.
pub fn triangular_prism() -> MinimalSolid {
    let bottom = ring(3, 200.0, 0.0);
    let mut vertices = bottom.clone();
    vertices.extend(bottom.into_iter().map(|v| Point3D::new(v.x, v.y, 400.0)));
    let faces = vec![
        vec![0, 1, 2],
        vec![3, 4, 5],
        vec![0, 1, 4, 3],
        vec![1, 2, 5, 4],
        vec![2, 0, 3, 5],
    ];
    MinimalSolid {
        name: "triangular_prism",
        description: "6 vertices, two triangles joined by three quads",
        faces: 5,
        mesh: outward(&vertices, faces),
    }
}

/// A pentagonal pyramid: 6 vertices, five triangles and a pentagon.
pub fn pentagonal_pyramid() -> MinimalSolid {
    let mut vertices = ring(5, 200.0, 0.0);
    vertices.push(Point3D::new(0.0, 0.0, 300.0));
    let mut faces = vec![vec![0, 1, 2, 3, 4]];
    for k in 0..5 {
        faces.push(vec![k, (k + 1) % 5, 5]);
    }
    MinimalSolid {
        name: "pentagonal_pyramid",
        description: "6 vertices, five triangles and a pentagon",
        faces: 6,
        mesh: outward(&vertices, faces),
    }
}

/// A pentagonal bipyramid: 7 vertices, 10 triangles.
pub fn pentagonal_bipyramid() -> MinimalSolid {
    let mut vertices = ring(5, 200.0, 0.0);
    vertices.push(Point3D::new(0.0, 0.0, 260.0));
    vertices.push(Point3D::new(0.0, 0.0, -260.0));
    let mut faces = Vec::new();
    for k in 0..5 {
        faces.push(vec![k, (k + 1) % 5, 5]);
        faces.push(vec![(k + 1) % 5, k, 6]);
    }
    MinimalSolid {
        name: "pentagonal_bipyramid",
        description: "7 vertices, 10 triangles",
        faces: 10,
        mesh: outward(&vertices, faces),
    }
}

/// A hexagonal pyramid: 7 vertices, six triangles and a hexagon.
pub fn hexagonal_pyramid() -> MinimalSolid {
    let mut vertices = ring(6, 200.0, 0.0);
    vertices.push(Point3D::new(0.0, 0.0, 300.0));
    let mut faces = vec![vec![0, 1, 2, 3, 4, 5]];
    for k in 0..6 {
        faces.push(vec![k, (k + 1) % 6, 6]);
    }
    MinimalSolid {
        name: "hexagonal_pyramid",
        description: "7 vertices, six triangles and a hexagon",
        faces: 7,
        mesh: outward(&vertices, faces),
    }
}

/// A cube: 8 vertices, 6 quads.
pub fn cube() -> MinimalSolid {
    let h = 200.0;
    let vertices = vec![
        Point3D::new(-h, -h, -h),
        Point3D::new(h, -h, -h),
        Point3D::new(h, h, -h),
        Point3D::new(-h, h, -h),
        Point3D::new(-h, -h, h),
        Point3D::new(h, -h, h),
        Point3D::new(h, h, h),
        Point3D::new(-h, h, h),
    ];
    let faces = vec![
        vec![0, 1, 2, 3],
        vec![5, 4, 7, 6],
        vec![4, 0, 3, 7],
        vec![1, 5, 6, 2],
        vec![3, 2, 6, 7],
        vec![4, 5, 1, 0],
    ];
    MinimalSolid {
        name: "cube",
        description: "8 vertices, 6 quads",
        faces: 6,
        mesh: outward(&vertices, faces),
    }
}

/// A square antiprism: 8 vertices, two rotated squares joined by triangles.
pub fn square_antiprism() -> MinimalSolid {
    let bottom = ring(4, 200.0, std::f64::consts::FRAC_PI_4);
    let top = ring(4, 200.0, 0.0)
        .into_iter()
        .map(|v| Point3D::new(v.x, v.y, 320.0));
    let mut vertices = bottom;
    vertices.extend(top);
    let mut faces = vec![vec![0, 1, 2, 3], vec![4, 5, 6, 7]];
    for k in 0..4 {
        faces.push(vec![k, (k + 1) % 4, 4 + k]);
        faces.push(vec![(k + 1) % 4, 4 + ((k + 1) % 4), 4 + k]);
    }
    MinimalSolid {
        name: "square_antiprism",
        description: "8 vertices, two rotated squares joined by triangles",
        faces: 10,
        mesh: outward(&vertices, faces),
    }
}

/// `n` points on a circle in the `x`–`y` plane at `z = 0`.
fn ring(n: usize, radius: f64, phase: f64) -> Vec<Point3D> {
    (0..n)
        .map(|k| {
            let angle = phase + 2.0 * std::f64::consts::PI * k as f64 / n as f64;
            Point3D::new(radius * angle.cos(), radius * angle.sin(), 0.0)
        })
        .collect()
}

/// Reverses any face whose normal points toward the centroid, so that every
/// face is wound outward.
fn outward(vertices: &[Point3D], faces: Vec<Vec<usize>>) -> Mesh {
    let count = vertices.len() as f64;
    let centroid = Point3D::new(
        vertices.iter().map(|v| v.x).sum::<f64>() / count,
        vertices.iter().map(|v| v.y).sum::<f64>() / count,
        vertices.iter().map(|v| v.z).sum::<f64>() / count,
    );
    let mut fixed = Vec::with_capacity(faces.len());
    for face in faces {
        let p0 = vertices[face[0]];
        let mut normal = Point3D::new(0.0, 0.0, 0.0);
        for i in 1..face.len() - 1 {
            let a = sub(vertices[face[i]], p0);
            let b = sub(vertices[face[i + 1]], p0);
            normal = add(normal, cross(a, b));
        }
        let face_count = face.len() as f64;
        let face_centroid = Point3D::new(
            face.iter().map(|&i| vertices[i].x).sum::<f64>() / face_count,
            face.iter().map(|&i| vertices[i].y).sum::<f64>() / face_count,
            face.iter().map(|&i| vertices[i].z).sum::<f64>() / face_count,
        );
        let mut face = face;
        if dot(normal, sub(face_centroid, centroid)) < 0.0 {
            face.reverse();
        }
        fixed.push(face);
    }
    Mesh {
        vertices: vertices.to_vec(),
        faces: fixed,
    }
}

fn sub(a: Point3D, b: Point3D) -> Point3D {
    Point3D::new(a.x - b.x, a.y - b.y, a.z - b.z)
}

fn add(a: Point3D, b: Point3D) -> Point3D {
    Point3D::new(a.x + b.x, a.y + b.y, a.z + b.z)
}

fn cross(a: Point3D, b: Point3D) -> Point3D {
    Point3D::new(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    )
}

fn dot(a: Point3D, b: Point3D) -> f64 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_are_ten_solids_in_ascending_vertex_order() {
        let solids = solids();
        assert_eq!(solids.len(), 10);
        let mut previous = 0;
        for solid in &solids {
            let vertices = solid.mesh.vertices.len();
            assert!(
                vertices >= previous,
                "{} has {} vertices after {}",
                solid.name,
                vertices,
                previous
            );
            previous = vertices;
        }
        let counts: Vec<usize> = solids.iter().map(|s| s.mesh.vertices.len()).collect();
        assert_eq!(counts, vec![4, 5, 5, 6, 6, 6, 7, 7, 8, 8]);
    }

    #[test]
    fn every_solid_is_a_closed_consistently_wound_genus_zero_surface() {
        for solid in solids() {
            let (chi, _, _, _) = solid.mesh.euler_characteristic();
            assert_eq!(chi, 2, "{}: chi = {}", solid.name, chi);
            assert!(
                solid.mesh.verify_manifold_and_no_flaps().is_ok(),
                "{}: {}",
                solid.name,
                solid.mesh.verify_manifold_and_no_flaps().unwrap_err()
            );
        }
    }

    #[test]
    fn every_solid_encloses_a_positive_volume() {
        for solid in solids() {
            let volume = solid.mesh.compute_signed_volume();
            assert!(volume > 0.0, "{} enclosed {}", solid.name, volume);
        }
    }

    #[test]
    fn the_face_count_matches_the_report() {
        for solid in solids() {
            assert_eq!(solid.mesh.faces.len(), solid.faces, "{}", solid.name);
            let vertices = &solid.mesh.vertices;
            for i in 0..vertices.len() {
                for j in i + 1..vertices.len() {
                    assert!(
                        vertices[i].dist(&vertices[j]) > 1e-9,
                        "{} has duplicate vertices {} and {}",
                        solid.name,
                        i,
                        j
                    );
                }
            }
        }
    }
}
