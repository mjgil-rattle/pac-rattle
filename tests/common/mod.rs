//! Shared fixtures for the integration test suites.
//!
//! Every helper here is deterministic: the audit pipeline is seeded, and the
//! generators below contain no randomness, so a failing assertion always
//! points at the behaviour under test rather than at a flaky input.

#![allow(dead_code)]

use pac_rattle::appeal::ConformalCalibrator;
use pac_rattle::core_stats::Interval;
use pac_rattle::geom_mesh::{MeasurementSpec, Mesh, Point3D};
use pac_rattle::orchestrator::PacRattlePipeline;
use pac_rattle::projection::{CameraView, Silhouette};
use pac_rattle::rigging::Skeleton;

/// Outer half-width and depth of the box fixtures.
pub const A: f64 = 250.0;
/// Outer height of the box fixtures.
pub const H: f64 = 500.0;
/// Half-width of the internal cavity.
pub const CAVITY: f64 = 150.0;
/// Thickness of the cavity floor.
pub const FLOOR: f64 = 80.0;

/// The default humanoid measurement spec: 1800 x 500 x 300mm within tolerance.
pub fn default_spec() -> MeasurementSpec {
    MeasurementSpec {
        height_mm: Interval::new(1780.0, 1820.0),
        width_mm: Interval::new(480.0, 520.0),
        depth_mm: Interval::new(280.0, 320.0),
        // The reference humanoid fills about 0.47 of its bounding box.
        min_volumetric_ratio: 0.40,
        max_genus: 0,
        min_wall_thickness_mm: 0.0,
    }
}

/// The front-view reference silhouette that matches [`humanoid_mesh`].
pub fn reference_silhouette() -> Silhouette {
    Silhouette {
        camera: CameraView::front(),
        boundary_points: vec![
            (-250.0, 0.0),
            (250.0, 0.0),
            (-125.0, 1350.0),
            (125.0, 1350.0),
            (-50.0, 1800.0),
            (50.0, 1800.0),
        ],
    }
}

/// The conformal calibration residuals used by the reference pipeline.
pub fn calibration_set() -> ConformalCalibrator {
    ConformalCalibrator::new(vec![
        0.02, 0.03, 0.04, 0.05, 0.06, 0.08, 0.09, 0.10, 0.115, 0.125,
    ])
}

/// The reference pipeline used by the tests and by the CLI.
pub fn reference_pipeline() -> PacRattlePipeline {
    PacRattlePipeline {
        spec: default_spec(),
        reference_silhouettes: vec![reference_silhouette()],
        calibration_set: calibration_set(),
        rest_skeleton: Skeleton::humanoid_rest(),
    }
}

/// A closed genus-0 humanoid shell: 12 vertices, 20 edges, 10 faces.
///
/// The geometry matches the reference silhouette exactly, so the
/// cross-view projection audit observes a zero residual.
pub fn humanoid_mesh() -> Mesh {
    ringed_mesh(1800.0, 500.0, 300.0)
}

/// The same shell with deterministic generator noise on the horizontal axes.
///
/// The noise is bounded by +/-0.03mm, so the topology and the measured height
/// stay exact while the silhouette audit observes a realistic residual.
pub fn noisy_humanoid_mesh() -> Mesh {
    let mut mesh = ringed_mesh(1800.0, 500.0, 300.0);
    for (index, vertex) in mesh.vertices.iter_mut().enumerate() {
        vertex.x += generator_noise(index, 0);
        vertex.z += generator_noise(index, 2);
    }
    mesh
}

/// Deterministic generator noise in -0.03mm ..= 0.03mm.
fn generator_noise(index: usize, axis: usize) -> f64 {
    const AMPLITUDE: f64 = 0.03;
    let pattern = ((index * 7 + axis * 13) % 5) as f64 - 2.0;
    AMPLITUDE * pattern * 0.5
}

/// Three quad rings (base, chest, head) closed by a base cap and a head cap.
fn ringed_mesh(height: f64, width: f64, depth: f64) -> Mesh {
    let rings = [
        // (y, half width factor, half depth factor)
        (0.0, 0.5, 0.5),
        (height * 0.75, 0.25, 0.25),
        (height, 0.1, 0.1),
    ];
    let mut vertices = Vec::with_capacity(12);
    for (ring_index, (y, wf, df)) in rings.iter().enumerate() {
        for corner in 0..4 {
            let sx = if corner == 0 || corner == 3 {
                -1.0
            } else {
                1.0
            };
            let sz = if corner < 2 { -1.0 } else { 1.0 };
            let index = ring_index * 4 + corner;
            vertices.push(Point3D::new(sx * width * wf, *y, sz * depth * df));
            let _ = index;
        }
    }
    let faces = vec![
        vec![0, 1, 2, 3],
        vec![4, 5, 1, 0],
        vec![5, 6, 2, 1],
        vec![6, 7, 3, 2],
        vec![7, 4, 0, 3],
        vec![8, 9, 5, 4],
        vec![9, 10, 6, 5],
        vec![10, 11, 7, 6],
        vec![11, 8, 4, 7],
        vec![11, 10, 9, 8],
    ];
    Mesh { vertices, faces }
}

/// A closed box spanning x,z in [-A, A] and y in [0, H].
///
/// This is the solid counterpart of [`hollow_open_cube`]: the same outer
/// envelope, but with no cavity.
pub fn solid_box() -> Mesh {
    let vertices = vec![
        Point3D::new(-A, 0.0, -A),
        Point3D::new(A, 0.0, -A),
        Point3D::new(A, 0.0, A),
        Point3D::new(-A, 0.0, A),
        Point3D::new(-A, H, -A),
        Point3D::new(A, H, -A),
        Point3D::new(A, H, A),
        Point3D::new(-A, H, A),
    ];
    let faces = vec![
        vec![0, 3, 2, 1],
        vec![0, 1, 5, 4],
        vec![1, 2, 6, 5],
        vec![2, 3, 7, 6],
        vec![3, 0, 4, 7],
        vec![4, 5, 6, 7],
    ];
    Mesh { vertices, faces }
}

/// A closed box with an internal cavity that opens at the top.
///
/// The boundary is a single closed surface: five outer faces, a top annulus,
/// four cavity walls and a cavity floor. It is genus-0 and watertight, so
/// every topological contract accepts it, yet it is hollow: it encloses less
/// material than its bounding box can hold.
pub fn hollow_open_cube() -> Mesh {
    let c = CAVITY;
    let vertices = vec![
        // outer bottom
        Point3D::new(-A, 0.0, -A),
        Point3D::new(A, 0.0, -A),
        Point3D::new(A, 0.0, A),
        Point3D::new(-A, 0.0, A),
        // outer top
        Point3D::new(-A, H, -A),
        Point3D::new(A, H, -A),
        Point3D::new(A, H, A),
        Point3D::new(-A, H, A),
        // cavity floor
        Point3D::new(-c, FLOOR, -c),
        Point3D::new(c, FLOOR, -c),
        Point3D::new(c, FLOOR, c),
        Point3D::new(-c, FLOOR, c),
        // cavity opening at the top
        Point3D::new(-c, H, -c),
        Point3D::new(c, H, -c),
        Point3D::new(c, H, c),
        Point3D::new(-c, H, c),
    ];
    let faces = vec![
        // outer bottom and sides
        vec![0, 3, 2, 1],
        vec![0, 1, 5, 4],
        vec![1, 2, 6, 5],
        vec![2, 3, 7, 6],
        vec![3, 0, 4, 7],
        // top annulus from the outer square to the cavity opening
        vec![4, 5, 13, 12],
        vec![5, 6, 14, 13],
        vec![6, 7, 15, 14],
        vec![7, 4, 12, 15],
        // cavity walls
        vec![12, 13, 9, 8],
        vec![13, 14, 10, 9],
        vec![14, 15, 11, 10],
        vec![15, 12, 8, 11],
        // cavity floor
        vec![8, 9, 10, 11],
    ];
    Mesh { vertices, faces }
}

/// A glTF binary holding a single closed box, for the CLI's glTF path.
///
/// The box is a genus-0 closed surface with eight vertices and twelve edges,
/// so the topology contracts accept it.
pub fn box_glb() -> Vec<u8> {
    let half = 250.0f32;
    let positions: Vec<[f32; 3]> = vec![
        [-half, -half, -half],
        [half, -half, -half],
        [half, half, -half],
        [-half, half, -half],
        [-half, -half, half],
        [half, -half, half],
        [half, half, half],
        [-half, half, half],
    ];
    let indices: Vec<u16> = vec![
        0, 1, 2, 0, 2, 3, // -Z
        4, 6, 5, 4, 7, 6, // +Z
        0, 4, 5, 0, 5, 1, // -Y
        3, 2, 6, 3, 6, 7, // +Y
        0, 3, 7, 0, 7, 4, // -X
        1, 5, 6, 1, 6, 2, // +X
    ];

    let mut binary = Vec::new();
    for position in &positions {
        for value in position {
            binary.extend_from_slice(&value.to_le_bytes());
        }
    }
    let index_offset = binary.len();
    for index in &indices {
        binary.extend_from_slice(&index.to_le_bytes());
    }

    let json = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],
"nodes":[{{"mesh":0}}],
"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1,"mode":4}}]}}],
"accessors":[{{"bufferView":0,"byteOffset":0,"componentType":5126,"type":"VEC3","count":{}}},
{{"bufferView":1,"byteOffset":0,"componentType":5123,"type":"SCALAR","count":{}}}],
"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":{}}},
{{"buffer":0,"byteOffset":{},"byteLength":{}}}],
"buffers":[{{"byteLength":{}}}]}}"#,
        positions.len(),
        indices.len(),
        positions.len() * 12,
        index_offset,
        indices.len() * 2,
        binary.len(),
    );

    let mut json_bytes = json.into_bytes();
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }
    let mut binary_bytes = binary;
    while !binary_bytes.len().is_multiple_of(4) {
        binary_bytes.push(0);
    }

    let mut out = Vec::new();
    let total = 12 + 8 + json_bytes.len() + 8 + binary_bytes.len();
    out.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(binary_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    out.extend_from_slice(&binary_bytes);
    out
}

/// A closed cube: 8 vertices, 12 edges, 6 faces, genus-0 and watertight.
pub fn cube_mesh(size: f64) -> Mesh {
    let vertices = vec![
        Point3D::new(0.0, 0.0, 0.0),
        Point3D::new(size, 0.0, 0.0),
        Point3D::new(size, size, 0.0),
        Point3D::new(0.0, size, 0.0),
        Point3D::new(0.0, 0.0, size),
        Point3D::new(size, 0.0, size),
        Point3D::new(size, size, size),
        Point3D::new(0.0, size, size),
    ];
    let faces = vec![
        vec![0, 1, 2, 3],
        vec![1, 5, 6, 2],
        vec![5, 4, 7, 6],
        vec![4, 0, 3, 7],
        vec![3, 2, 6, 7],
        vec![4, 5, 1, 0],
    ];
    Mesh { vertices, faces }
}

/// A single open triangle: genus-0 but not watertight.
pub fn open_triangle() -> Mesh {
    Mesh {
        vertices: vec![
            Point3D::new(0.0, 0.0, 0.0),
            Point3D::new(100.0, 0.0, 0.0),
            Point3D::new(100.0, 100.0, 0.0),
            Point3D::new(0.0, 100.0, 0.0),
        ],
        faces: vec![vec![0, 1, 2]],
    }
}

/// Two disjoint boxes: genus-1 (chi = 4) and watertight.
pub fn two_disjoint_boxes() -> Mesh {
    let mut mesh = cube_mesh(100.0);
    let offset = 500.0;
    let base = mesh.vertices.len();
    mesh.vertices.extend(
        cube_mesh(100.0)
            .vertices
            .into_iter()
            .map(|v| Point3D::new(v.x + offset, v.y, v.z)),
    );
    let faces = cube_mesh(100.0).faces;
    mesh.faces.extend(
        faces
            .into_iter()
            .map(|face| face.into_iter().map(|i| i + base).collect()),
    );
    mesh
}
