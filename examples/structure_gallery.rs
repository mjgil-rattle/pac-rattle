//! Structure gallery: representative 3D structures and how they fare against
//! the PAC Rattle contracts and against Anthropic's Rattle design.
//!
//! The Rattle design in `docs/design.md` unifies every era under one signature
//!
//! ```text
//! Era_k : (u, v) -> (d, palette_t)
//! ```
//!
//! over the normalised canvas `(u, v) in [-1, 1]^2`: a clamped signed distance
//! plus a palette coordinate. Every era in that design — the Platonic wireframe,
//! the perspective floor, the Mondrian BSP grid, the Mandelbrot escape field,
//! the Newgrange spiral, the Girih rosette, the Lissajous field, the Riley
//! grating — is therefore a *two-dimensional* object. This example asks a
//! concrete question: which 3D structures can such a design express, and which
//! can it not?
//!
//! Run with: `cargo run --release --example structure_gallery`

use std::fs;
use std::path::Path;

use pac_rattle::appeal::ConformalCalibrator;
use pac_rattle::core_stats::{Interval, Sample};
use pac_rattle::geom_mesh::{MeasurementSpec, Mesh, Point3D};
use pac_rattle::orchestrator::PacRattlePipeline;
use pac_rattle::projection::{CameraView, Silhouette};
use pac_rattle::rigging::{compute_deformation_strain, verify_pose_deformability, Skeleton};

/// A named structure in the gallery.
struct Structure {
    name: &'static str,
    note: &'static str,
    mesh: Mesh,
}

/// Outer half-width and depth of the box structures.
const A: f64 = 250.0;
/// Outer height of the box structures.
const H: f64 = 500.0;
/// Half-width of the internal cavity.
const CAVITY: f64 = 150.0;
/// Thickness of the cavity floor.
const FLOOR: f64 = 80.0;

fn main() {
    let structures = gallery();

    println!("\n=== PAC Rattle structure gallery ===\n");
    println!(
        "{:<22} {:>4} {:>4} {:>4} {:>4} {:>9} {:>7}  {:<22} shape",
        "structure", "V", "E", "F", "chi", "manifold", "fill", "verdict"
    );
    println!("{}", "-".repeat(126));

    let output_dir = Path::new("target/structure-gallery");
    let _ = fs::create_dir_all(output_dir);

    for structure in &structures {
        let (chi, v, e, f) = structure.mesh.euler_characteristic();
        let manifold = structure.mesh.is_watertight_manifold();
        let verdict = audit(&structure.mesh);

        println!(
            "{:<22} {:>4} {:>4} {:>4} {:>4} {:>9} {:>7.3}  {:<22} {}",
            structure.name,
            v,
            e,
            f,
            chi,
            if manifold { "yes" } else { "no" },
            structure.mesh.enclosed_volume_ratio(),
            verdict,
            structure.note
        );

        let path = output_dir.join(format!("{}.json", structure.name));
        if let Ok(json) = serde_json::to_string_pretty(&structure.mesh) {
            let _ = fs::write(&path, json);
        }
    }

    println!("\nMeshes written to {}", output_dir.display());
    println!(
        "\nThe audit verdict isolates the *topological* contract: each structure is\n\
         audited against a measurement spec and a reference silhouette derived\n\
         from itself, so a rejection is always a topology or manifoldness\n\
         failure and never a size mismatch."
    );

    render_experiment();
    bobbing_experiment();
}

/// Audits a mesh against the deterministic contracts.
fn audit(mesh: &Mesh) -> String {
    let (min, max) = mesh.bounding_box();
    let pad = 1.0;
    let spec = MeasurementSpec {
        height_mm: Interval::new(max.y - min.y - pad, max.y - min.y + pad),
        width_mm: Interval::new(max.x - min.x - pad, max.x - min.x + pad),
        depth_mm: Interval::new(max.z - min.z - pad, max.z - min.z + pad),
        // The gallery reports the fill ratio rather than gating on it: the
        // threshold belongs to a per-asset calibration, and the gallery covers
        // shapes with legitimate fill ratios from 0.10 to 1.00.
        min_volumetric_ratio: 0.0,
        max_genus: 0,
        min_wall_thickness_mm: 0.0,
    };

    // The reference silhouette is the mesh's own front projection, so the
    // cross-view audit measures nothing beyond the topology contract.
    let camera = CameraView::front();
    let boundary_points = mesh.vertices.iter().map(|v| camera.project(v)).collect();
    let silhouette = Silhouette {
        camera,
        boundary_points,
    };

    let pipeline = PacRattlePipeline {
        spec,
        reference_silhouettes: vec![silhouette],
        calibration_set: ConformalCalibrator::new(vec![
            0.02, 0.03, 0.04, 0.05, 0.06, 0.08, 0.09, 0.10, 0.115, 0.125,
        ]),
        rest_skeleton: Skeleton::humanoid_rest(),
    };

    match pipeline.verify_asset::<16, 8>("Gallery", mesh, 0.08, 0.05, 0.10, 420, 180) {
        Ok(_) => "CERTIFIED".to_string(),
        Err(error) => {
            let text = error.to_string();
            if text.contains("Topological violation") {
                "rejected: topology".to_string()
            } else if text.contains("Non-manifold") {
                "rejected: manifold".to_string()
            } else if text.contains("Malformed mesh") {
                "rejected: malformed".to_string()
            } else if text.contains("deviation") {
                "rejected: measurement".to_string()
            } else {
                format!("rejected: {}", text.split(':').next().unwrap_or("other"))
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The gallery
// ---------------------------------------------------------------------------

fn gallery() -> Vec<Structure> {
    vec![
        Structure {
            name: "reference_humanoid",
            note: "the asset the pipeline certifies",
            mesh: reference_humanoid(),
        },
        Structure {
            name: "solid_cube",
            note: "genus-0 closed box",
            mesh: solid_cube(),
        },
        Structure {
            name: "hollow_open_cube",
            note: "genus-0 closed box with an internal cavity",
            mesh: hollow_open_cube(),
        },
        Structure {
            name: "uv_sphere",
            note: "genus-0 closed sphere",
            mesh: uv_sphere(16, 8),
        },
        Structure {
            name: "torus",
            note: "genus-1 closed tube",
            mesh: torus(32, 16),
        },
        Structure {
            name: "trefoil_tube",
            note: "genus-1 closed tube around a knot",
            mesh: knot_tube(true),
        },
        Structure {
            name: "helix_spring",
            note: "genus-1 closed tube around a helix",
            mesh: knot_tube(false),
        },
        Structure {
            name: "klein_bottle",
            note: "genus-1 tube around a self-intersecting immersion",
            mesh: klein_bottle(32, 16),
        },
        Structure {
            name: "mobius_strip",
            note: "non-orientable, with a boundary",
            mesh: mobius_strip(32, 8),
        },
        Structure {
            name: "non_manifold_edge",
            note: "two boxes sharing an edge",
            mesh: non_manifold_edge(),
        },
        Structure {
            name: "open_box",
            note: "box with a missing face",
            mesh: open_box(),
        },
        Structure {
            name: "truss",
            note: "four disjoint boxes",
            mesh: truss(),
        },
        Structure {
            name: "dangling_index",
            note: "malformed face index",
            mesh: dangling_index(),
        },
    ]
}

/// The reference humanoid: three quad rings closed by a base cap and a head cap.
fn reference_humanoid() -> Mesh {
    let rings = [(0.0, 0.5, 0.5), (1350.0, 0.25, 0.25), (1800.0, 0.1, 0.1)];
    let mut vertices = Vec::with_capacity(12);
    for (y, wf, df) in rings.iter() {
        for corner in 0..4 {
            let sx = if corner == 0 || corner == 3 {
                -1.0
            } else {
                1.0
            };
            let sz = if corner < 2 { -1.0 } else { 1.0 };
            vertices.push(Point3D::new(sx * 500.0 * wf, *y, sz * 300.0 * df));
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
fn solid_cube() -> Mesh {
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

/// The same outer box with an internal cavity that opens at the top.
///
/// The boundary is a single closed surface: five outer faces, a top annulus,
/// four cavity walls and a cavity floor. It is genus-0 and watertight, so the
/// deterministic contracts accept it, yet it is hollow.
fn hollow_open_cube() -> Mesh {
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

/// A closed UV sphere with `meridians` segments and `bands` latitude bands.
fn uv_sphere(meridians: usize, bands: usize) -> Mesh {
    let mut vertices = Vec::with_capacity(meridians * (bands - 1) + 2);
    // Interior latitude rings, from just below the north pole to just above
    // the south pole.
    for band in 1..bands {
        let phi = std::f64::consts::PI * band as f64 / bands as f64;
        let (sin_phi, cos_phi) = phi.sin_cos();
        for m in 0..meridians {
            let theta = 2.0 * std::f64::consts::PI * m as f64 / meridians as f64;
            vertices.push(Point3D::new(
                A * sin_phi * theta.cos(),
                A * cos_phi,
                A * sin_phi * theta.sin(),
            ));
        }
    }
    let north = vertices.len();
    vertices.push(Point3D::new(0.0, A, 0.0));
    let south = vertices.len();
    vertices.push(Point3D::new(0.0, -A, 0.0));

    let ring = |band: usize, m: usize| band * meridians + (m % meridians);
    let mut faces = Vec::with_capacity(meridians * bands);

    // North pole fan.
    for m in 0..meridians {
        faces.push(vec![north, ring(0, m), ring(0, m + 1)]);
    }
    // Latitude bands.
    for band in 0..bands - 2 {
        for m in 0..meridians {
            faces.push(vec![
                ring(band, m),
                ring(band + 1, m),
                ring(band + 1, m + 1),
                ring(band, m + 1),
            ]);
        }
    }
    // South pole fan.
    for m in 0..meridians {
        faces.push(vec![south, ring(bands - 2, m + 1), ring(bands - 2, m)]);
    }
    Mesh { vertices, faces }
}

/// A closed torus: genus-1.
fn torus(major: usize, minor: usize) -> Mesh {
    let (big, small) = (200.0f64, 80.0f64);
    let mut vertices = Vec::with_capacity(major * minor);
    for i in 0..major {
        let u = 2.0 * std::f64::consts::PI * i as f64 / major as f64;
        for j in 0..minor {
            let v = 2.0 * std::f64::consts::PI * j as f64 / minor as f64;
            let radial = big + small * v.cos();
            vertices.push(Point3D::new(
                radial * u.cos(),
                small * v.sin(),
                radial * u.sin(),
            ));
        }
    }
    let index = |i: usize, j: usize| (i % major) * minor + (j % minor);
    let mut faces = Vec::with_capacity(major * minor);
    for i in 0..major {
        for j in 0..minor {
            faces.push(vec![
                index(i, j),
                index(i + 1, j),
                index(i + 1, j + 1),
                index(i, j + 1),
            ]);
        }
    }
    Mesh { vertices, faces }
}

/// A closed tube of radius `tube` swept along a centre curve, using a
/// parallel-transported frame so the tube does not twist.
fn tube_along(centre: &[Point3D], tube: f64, sides: usize) -> Mesh {
    let n = centre.len();
    let mut vertices = Vec::with_capacity(n * sides);

    // Parallel transport an initial normal along the curve.
    let mut normal = Point3D::new(0.0, 1.0, 0.0);
    for i in 0..n {
        let previous = centre[(i + n - 1) % n];
        let next = centre[(i + 1) % n];
        let tangent = Point3D::new(
            next.x - previous.x,
            next.y - previous.y,
            next.z - previous.z,
        );
        let length = (tangent.x.powi(2) + tangent.y.powi(2) + tangent.z.powi(2)).sqrt();
        let tangent = Point3D::new(tangent.x / length, tangent.y / length, tangent.z / length);

        // Re-orthogonalise the transported normal against the new tangent.
        let dot = normal.x * tangent.x + normal.y * tangent.y + normal.z * tangent.z;
        normal = Point3D::new(
            normal.x - dot * tangent.x,
            normal.y - dot * tangent.y,
            normal.z - dot * tangent.z,
        );
        let length = (normal.x.powi(2) + normal.y.powi(2) + normal.z.powi(2)).sqrt();
        normal = Point3D::new(normal.x / length, normal.y / length, normal.z / length);

        let binormal = Point3D::new(
            tangent.y * normal.z - tangent.z * normal.y,
            tangent.z * normal.x - tangent.x * normal.z,
            tangent.x * normal.y - tangent.y * normal.x,
        );

        for k in 0..sides {
            let angle = 2.0 * std::f64::consts::PI * k as f64 / sides as f64;
            let (sin_a, cos_a) = angle.sin_cos();
            vertices.push(Point3D::new(
                centre[i].x + tube * (cos_a * normal.x + sin_a * binormal.x),
                centre[i].y + tube * (cos_a * normal.y + sin_a * binormal.y),
                centre[i].z + tube * (cos_a * normal.z + sin_a * binormal.z),
            ));
        }
    }

    let index = |i: usize, k: usize| (i % n) * sides + (k % sides);
    let mut faces = Vec::with_capacity(n * sides);
    for i in 0..n {
        for k in 0..sides {
            faces.push(vec![
                index(i, k),
                index(i + 1, k),
                index(i + 1, k + 1),
                index(i, k + 1),
            ]);
        }
    }
    Mesh { vertices, faces }
}

/// A trefoil knot or a helical spring, swept as a closed tube: genus-1.
fn knot_tube(trefoil: bool) -> Mesh {
    let steps = 180;
    let mut centre = Vec::with_capacity(steps);
    for i in 0..steps {
        let t = 2.0 * std::f64::consts::PI * i as f64 / steps as f64;
        if trefoil {
            centre.push(Point3D::new(
                120.0 * (t.sin() + 2.0 * (2.0 * t).sin()),
                120.0 * (t.cos() - 2.0 * (2.0 * t).cos()),
                -100.0 * (3.0 * t).sin(),
            ));
        } else {
            // A helix wound around the vertical axis: the shape of a spring.
            centre.push(Point3D::new(
                150.0 * t.cos(),
                400.0 * t / (2.0 * std::f64::consts::PI),
                150.0 * t.sin(),
            ));
        }
    }
    tube_along(&centre, 45.0, 12)
}

/// A Klein bottle as a closed tube around the standard figure-8 immersion.
/// The immersion self-intersects, which is the point: a Klein bottle has no
/// embedding in R^3.
fn klein_bottle(major: usize, minor: usize) -> Mesh {
    let (r, tube) = (200.0f64, 30.0f64);
    let index = |i: usize, j: usize| (i % major) * minor + (j % minor);
    let mut vertices = Vec::with_capacity(major * minor * 2);
    for i in 0..major {
        let u = 2.0 * std::f64::consts::PI * i as f64 / major as f64;
        for j in 0..minor {
            let v = 2.0 * std::f64::consts::PI * j as f64 / minor as f64;
            let (sin_u, cos_u) = u.sin_cos();
            let (sin_v, cos_v) = v.sin_cos();
            let (sin_2v, _) = (2.0 * v).sin_cos();
            let radius = r + cos_u / 2.0 * sin_v - sin_u / 2.0 * sin_2v;
            let point = Point3D::new(
                radius * cos_u,
                radius * sin_u,
                sin_u / 2.0 * sin_v + cos_u / 2.0 * sin_2v,
            );
            // Offset along the surface normal, approximated by the local radial
            // direction; the tube is thin enough that the approximation keeps
            // the topology intact.
            let normal = Point3D::new(cos_u * cos_v, sin_u * cos_v, sin_v);
            let length = (normal.x.powi(2) + normal.y.powi(2) + normal.z.powi(2)).sqrt();
            vertices.push(Point3D::new(
                point.x + tube * normal.x / length,
                point.y + tube * normal.y / length,
                point.z + tube * normal.z / length,
            ));
        }
    }
    let mut faces = Vec::with_capacity(major * minor);
    for i in 0..major {
        for j in 0..minor {
            faces.push(vec![
                index(i, j),
                index(i + 1, j),
                index(i + 1, j + 1),
                index(i, j + 1),
            ]);
        }
    }
    Mesh { vertices, faces }
}

/// A Möbius strip: non-orientable and with a boundary.
fn mobius_strip(major: usize, minor: usize) -> Mesh {
    let (r, half_width) = (200.0f64, 60.0f64);
    let mut vertices = Vec::with_capacity(major * minor);
    for i in 0..major {
        let u = 2.0 * std::f64::consts::PI * i as f64 / major as f64;
        for j in 0..minor {
            let v = -half_width + 2.0 * half_width * j as f64 / (minor - 1) as f64;
            let (sin_u, cos_u) = u.sin_cos();
            let (sin_u2, cos_u2) = (u / 2.0).sin_cos();
            vertices.push(Point3D::new(
                (r + v * cos_u2) * cos_u,
                (r + v * cos_u2) * sin_u,
                v * sin_u2,
            ));
        }
    }
    let index = |i: usize, j: usize| (i % major) * minor + (j % minor);
    let mut faces = Vec::with_capacity(major * (minor - 1));
    for i in 0..major {
        for j in 0..minor - 1 {
            faces.push(vec![
                index(i, j),
                index(i + 1, j),
                index(i + 1, j + 1),
                index(i, j + 1),
            ]);
        }
    }
    Mesh { vertices, faces }
}

/// A closed cube with a flap attached along one of its edges.
///
/// The shared edge is used by three faces, so the surface is not a manifold
/// even though its Euler characteristic is still 2: the topology check and
/// the manifoldness check catch different defects.
fn non_manifold_edge() -> Mesh {
    let mut mesh = solid_cube();
    // The top edge running along x at y = H, z = -A is vertices 4 and 5.
    let flap = vec![
        Point3D::new(-A, H, -A - 100.0),
        Point3D::new(A, H, -A - 100.0),
    ];
    let base = mesh.vertices.len();
    mesh.vertices.extend(flap);
    mesh.faces.push(vec![4, 5, base + 1, base]);
    mesh
}

/// A box with one face removed: a boundary hole.
fn open_box() -> Mesh {
    let mut mesh = solid_cube();
    mesh.faces.remove(5);
    mesh
}

/// Four disjoint boxes.
fn truss() -> Mesh {
    let mut mesh = Mesh {
        vertices: Vec::new(),
        faces: Vec::new(),
    };
    for (dx, dz) in [(-A, -A), (A, -A), (-A, A), (A, A)] {
        let base = mesh.vertices.len();
        mesh.vertices.extend(
            solid_cube()
                .vertices
                .into_iter()
                .map(|v| Point3D::new(v.x * 0.4 + dx, v.y * 0.4, v.z * 0.4 + dz)),
        );
        mesh.faces.extend(
            solid_cube()
                .faces
                .into_iter()
                .map(|face| face.into_iter().map(|i| i + base).collect()),
        );
    }
    mesh
}

/// A mesh whose face refers to a vertex that does not exist.
fn dangling_index() -> Mesh {
    let mut mesh = solid_cube();
    mesh.faces[0] = vec![0, 3, 2, 99];
    mesh
}

// ---------------------------------------------------------------------------
// The decisive experiment: can a 2D field tell two 3D structures apart?
// ---------------------------------------------------------------------------

/// Casts a ray along -Z and returns the depth of the nearest hit.
fn depth_along_z(mesh: &Mesh, x: f64, y: f64) -> Option<f64> {
    let origin = Point3D::new(x, y, 10_000.0);
    let direction = Point3D::new(0.0, 0.0, -1.0);
    let mut best: Option<f64> = None;
    for face in &mesh.faces {
        for tri in triangles(mesh, face) {
            if let Some(t) = ray_triangle(origin, direction, &tri[0], &tri[1], &tri[2]) {
                if best.is_none_or(|current| t < current) {
                    best = Some(t);
                }
            }
        }
    }
    best.map(|t| 10_000.0 - t)
}

/// Splits a face into triangles, resolving the vertex indices.
fn triangles(mesh: &Mesh, face: &[usize]) -> Vec<[Point3D; 3]> {
    let mut out = Vec::new();
    for i in 1..face.len().saturating_sub(1) {
        out.push([
            mesh.vertices[face[0]],
            mesh.vertices[face[i]],
            mesh.vertices[face[i + 1]],
        ]);
    }
    out
}

/// Moller-Trumbore ray/triangle intersection.
fn ray_triangle(
    origin: Point3D,
    direction: Point3D,
    a: &Point3D,
    b: &Point3D,
    c: &Point3D,
) -> Option<f64> {
    let edge1 = Point3D::new(b.x - a.x, b.y - a.y, b.z - a.z);
    let edge2 = Point3D::new(c.x - a.x, c.y - a.y, c.z - a.z);
    let h = cross(&direction, &edge2);
    let det = dot(&edge1, &h);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv_det = 1.0 / det;
    let s = Point3D::new(origin.x - a.x, origin.y - a.y, origin.z - a.z);
    let u = dot(&s, &h) * inv_det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = cross(&s, &edge1);
    let v = dot(&direction, &q) * inv_det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = dot(&edge2, &q) * inv_det;
    if t > 1e-9 {
        Some(t)
    } else {
        None
    }
}

fn cross(a: &Point3D, b: &Point3D) -> Point3D {
    Point3D::new(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    )
}

fn dot(a: &Point3D, b: &Point3D) -> f64 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

/// The signed volume enclosed by a closed mesh, by the divergence theorem.
fn enclosed_volume(mesh: &Mesh) -> f64 {
    let mut total = 0.0;
    for face in &mesh.faces {
        for tri in triangles(mesh, face) {
            total += dot(&tri[0], &cross(&tri[1], &tri[2])) / 6.0;
        }
    }
    total.abs()
}

/// Compares the front-view depth images of two meshes over a grid.
fn compare_front_views(a: &Mesh, b: &Mesh, samples: usize) -> (usize, usize, f64) {
    let mut both_hit = 0;
    let mut disagree = 0;
    let mut worst_depth = 0.0f64;
    let (min, max) = a.bounding_box();
    let step_x = (max.x - min.x) / samples as f64;
    let step_y = (max.y - min.y) / samples as f64;
    for iy in 0..samples {
        for ix in 0..samples {
            let x = min.x + (ix as f64 + 0.5) * step_x;
            let y = min.y + (iy as f64 + 0.5) * step_y;
            let da = depth_along_z(a, x, y);
            let db = depth_along_z(b, x, y);
            match (da, db) {
                (Some(va), Some(vb)) => {
                    both_hit += 1;
                    let delta = (va - vb).abs();
                    if delta > 1e-6 {
                        disagree += 1;
                        worst_depth = worst_depth.max(delta);
                    }
                }
                (None, None) => {}
                _ => {
                    disagree += 1;
                }
            }
        }
    }
    (both_hit, disagree, worst_depth)
}

/// Compares two meshes along the +Y axis instead, looking down into the cavity.
fn compare_top_views(a: &Mesh, b: &Mesh, samples: usize) -> (usize, usize, f64) {
    let mut both_hit = 0;
    let mut disagree = 0;
    let mut worst_depth = 0.0f64;
    let (min, max) = a.bounding_box();
    let step_x = (max.x - min.x) / samples as f64;
    let step_z = (max.z - min.z) / samples as f64;
    for iy in 0..samples {
        for ix in 0..samples {
            let x = min.x + (ix as f64 + 0.5) * step_x;
            let z = min.z + (iy as f64 + 0.5) * step_z;
            let da = depth_along_y(a, x, z);
            let db = depth_along_y(b, x, z);
            match (da, db) {
                (Some(va), Some(vb)) => {
                    both_hit += 1;
                    let delta = (va - vb).abs();
                    if delta > 1e-6 {
                        disagree += 1;
                        worst_depth = worst_depth.max(delta);
                    }
                }
                (None, None) => {}
                _ => {
                    disagree += 1;
                }
            }
        }
    }
    (both_hit, disagree, worst_depth)
}

/// Casts a ray along -Y and returns the depth of the nearest hit.
fn depth_along_y(mesh: &Mesh, x: f64, z: f64) -> Option<f64> {
    let origin = Point3D::new(x, 10_000.0, z);
    let direction = Point3D::new(0.0, -1.0, 0.0);
    let mut best: Option<f64> = None;
    for face in &mesh.faces {
        for tri in triangles(mesh, face) {
            if let Some(t) = ray_triangle(origin, direction, &tri[0], &tri[1], &tri[2]) {
                if best.is_none_or(|current| t < current) {
                    best = Some(t);
                }
            }
        }
    }
    best.map(|t| 10_000.0 - t)
}

/// How far a structure can move before the deformation contract rejects it.
///
/// The pipeline audits articulation by sampling natural poses and measuring the
/// strain the mesh would suffer. A structure that "bobs" is one whose motion
/// has to be checked, and a Rattle era has no way to express that motion at
/// all: `morph_sdf` interpolates a 2D field, never a 3D body.
fn bobbing_experiment() {
    use pac_rattle::core_stats::VerifiedRng;
    use pac_rattle::rigging::sample_natural_pose;

    let mesh = solid_cube();
    let rest = Skeleton::humanoid_rest();

    println!("\n=== Bobbing experiment: how far can a structure move? ===\n");

    // Natural poses, as the pipeline samples them.
    let mut rng = VerifiedRng::new(42);
    let sampler = sample_natural_pose(&rest);
    let mut natural_strain = 0.0f64;
    for _ in 0..20 {
        let posed = sampler.sample(&mut rng);
        natural_strain = natural_strain.max(compute_deformation_strain(&mesh, &rest, &posed));
    }
    println!("  natural poses, max strain      : {natural_strain:.4}  (epsilon 0.08)");

    // A hard bob: the shoulders rotate well past the joint range of motion.
    let mut hard = rest.clone();
    hard.bones[3].current_rotation = [1.5, 1.5, 0.0];
    hard.bones[4].current_rotation = [1.5, 1.5, 0.0];
    let hard_strain = compute_deformation_strain(&mesh, &rest, &hard);
    println!("  a hard bob, strain              : {hard_strain:.4}");

    // A bob that happens on a third of the poses: the empirical failure rate
    // is 0.15, which is above delta = 0.05.
    let poses = Sample::<Skeleton, 20>::new({
        let mut poses = vec![rest.clone(); 17];
        poses.push(hard.clone());
        poses.push(hard.clone());
        poses.push(hard);
        poses
    });
    match verify_pose_deformability(&mesh, &rest, &poses, 0.08, 0.05, 0.12) {
        Ok(strain) => println!("  deformation audit                : accepted, strain {strain:.4}"),
        Err(error) => println!("  deformation audit                : rejected, {error}"),
    }

    // The same poses with the peak ceiling lifted: now the average-case bound
    // is what refuses them.
    match verify_pose_deformability(&mesh, &rest, &poses, 0.08, 0.05, 1.0) {
        Ok(strain) => {
            println!("  without the peak ceiling          : accepted, strain {strain:.4}")
        }
        Err(error) => println!("  without the peak ceiling          : rejected, {error}"),
    }

    println!(
        "\n  The natural pose stays inside the tolerance; a hard bob does not. Two bounds catch it: the L-infinity ceiling refuses the peak outright, whatever the average says, and the average-case bound refuses the rate. A Rattle era cannot pose the question at all: its state is a 2D field rather than a body with joints, so morph_sdf interpolates a picture rather than a movement."
    );
}

fn render_experiment() {
    let solid = solid_cube();
    let hollow = hollow_open_cube();
    let samples = 96;

    println!("\n=== Render-equivalence experiment ===\n");
    println!(
        "A Rattle era renders a 2D field: (u, v) -> (d, palette_t). A structure is\n\
         therefore only observable through the image it produces. The question is\n\
         whether two different 3D structures can produce the same image."
    );

    let (hit, disagree, worst) = compare_front_views(&solid, &hollow, samples);
    println!("\nFront view (+Z), {samples}x{samples} samples over the outline:");
    println!("  samples hitting both meshes : {hit}");
    println!("  samples where they disagree  : {disagree}");
    println!("  largest depth difference      : {worst:.6} mm");
    if disagree == 0 {
        println!(
            "\n  => The two structures are INDISTINGUISHABLE from the front.\n\
             \x20    A 2D field cannot separate a solid block from a hollow one."
        );
    }

    let (hit, disagree, worst) = compare_top_views(&solid, &hollow, samples);
    println!("\nTop view (+Y), {samples}x{samples} samples over the outline:");
    println!("  samples hitting both meshes : {hit}");
    println!("  samples where they disagree  : {disagree}");
    println!("  largest depth difference      : {worst:.6} mm");
    if disagree > 0 {
        println!("\n  => The difference only shows once a view line enters the opening.");
    }

    println!("\nEnclosed volume versus the bounding box:");
    for (name, mesh) in [("solid_cube", &solid), ("hollow_open_cube", &hollow)] {
        let (min, max) = mesh.bounding_box();
        let box_volume = (max.x - min.x) * (max.y - min.y) * (max.z - min.z);
        let volume = enclosed_volume(mesh);
        println!(
            "  {name:<20} enclosed {:>14.1} mm^3   bbox {:>14.1} mm^3   solidity {:.3}",
            volume,
            box_volume,
            volume / box_volume
        );
    }
    println!(
        "\n  The seventh deterministic contract checks exactly this ratio, so the hollow block is rejected by a specification that demands a minimum fill. The threshold belongs to the asset specification, not to the library: the hollow block fills 0.698 of its box while a legitimate tapered figure fills 0.470, so no single global floor separates a cheat from a legitimate shape."
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The topology every gallery structure is expected to have.
    const EXPECTED: &[(&str, i32, bool)] = &[
        ("reference_humanoid", 2, true),
        ("solid_cube", 2, true),
        ("hollow_open_cube", 2, true),
        ("uv_sphere", 2, true),
        ("torus", 0, true),
        ("trefoil_tube", 0, true),
        ("helix_spring", 0, true),
        ("klein_bottle", 0, true),
        ("mobius_strip", 0, false),
        ("non_manifold_edge", 2, false),
        ("open_box", 1, false),
        ("truss", 8, true),
        ("dangling_index", 0, false),
    ];

    #[test]
    fn every_gallery_structure_has_its_expected_topology() {
        let structures = gallery();
        assert_eq!(structures.len(), EXPECTED.len());

        for structure in &structures {
            let (chi, _, _, _) = structure.mesh.euler_characteristic();
            let manifold = structure.mesh.is_watertight_manifold();
            let (_, expected_chi, expected_manifold) = EXPECTED
                .iter()
                .find(|(name, _, _)| *name == structure.name)
                .unwrap_or_else(|| panic!("{} is missing from the expectations", structure.name));
            assert_eq!(chi, *expected_chi, "{}: unexpected chi", structure.name);
            assert_eq!(
                manifold, *expected_manifold,
                "{}: unexpected manifoldness",
                structure.name
            );
        }
    }

    #[test]
    fn the_flap_keeps_the_euler_characteristic_but_breaks_the_manifold() {
        // The point of this case: chi alone would let it through.
        let flap = non_manifold_edge();
        let (chi, _, _, _) = flap.euler_characteristic();
        assert_eq!(chi, 2);
        assert!(!flap.is_watertight_manifold());
    }

    #[test]
    fn the_hollow_block_is_indistinguishable_from_the_front_but_not_from_above() {
        let solid = solid_cube();
        let hollow = hollow_open_cube();

        let (hit, disagree, worst) = compare_front_views(&solid, &hollow, 32);
        assert!(hit > 0, "the grid must actually hit the meshes");
        assert_eq!(disagree, 0, "the front views must agree everywhere");
        assert!(worst < 1e-9, "the front depths must be identical");

        let (_, disagree, worst) = compare_top_views(&solid, &hollow, 32);
        assert!(disagree > 0, "the top views must differ somewhere");
        assert!(worst > 1.0, "the top view difference must be material");
    }

    #[test]
    fn the_solidity_ratio_separates_the_solid_and_hollow_blocks() {
        let solid = solid_cube();
        let hollow = hollow_open_cube();
        assert!(enclosed_volume(&solid) > enclosed_volume(&hollow));
    }

    #[test]
    fn a_dangling_face_index_is_rejected_before_any_audit_indexes_the_mesh() {
        let malformed = dangling_index();
        assert_eq!(malformed.invalid_face_index(), Some(99));
        let verdict = audit(&malformed);
        assert_eq!(verdict, "rejected: malformed");
    }
}
