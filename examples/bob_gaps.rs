//! Ten things Bob cannot do that PAC Rattle can.
//!
//! Bob (<https://github.com/Bndrwe/bob>) is a 3D modelling, lighting and path
//! tracing engine for AI agents, written in Anthropic's Rattle. Its README is
//! explicit about what it checks — per part: watertightness, non-manifold and
//! boundary edges, shell count, genus, volume, area, bounding box, stray
//! pieces, and parts that almost touch — and about what it does not do.
//!
//! This example is the other side of that ledger: ten things the seven
//! contracts in this crate check that Bob's documented checks do not. Each
//! one is run, not asserted: the demonstrations call the same functions the
//! pipeline calls.
//!
//! ```bash
//! cargo run --release --example bob_gaps
//! ```

use pac_rattle::appeal::{BradleyTerrySolver, ConformalCalibrator, PerceptualAuditor};
use pac_rattle::core_stats::{Interval, Sample, VerifiedRng};
use pac_rattle::crypto_cert::PrattCertificate;
use pac_rattle::generate;
use pac_rattle::geom_mesh::{MeasurementSpec, Mesh, Point3D};
use pac_rattle::minimal;
use pac_rattle::orchestrator::PacRattlePipeline;
use pac_rattle::projection::{verify_cross_view_consistency, CameraView, Silhouette};
use pac_rattle::rigging::{
    compute_deformation_strain, sample_natural_pose, verify_pose_deformability, Skeleton,
};

const EPSILON: f64 = 0.08;
const DELTA: f64 = 0.05;

/// One gap between what Bob checks and what the contracts check.
struct Gap {
    name: &'static str,
    bob: &'static str,
    pac: &'static str,
    run: fn() -> Result<String, String>,
}

fn main() {
    let gaps = gaps();

    println!("\n=== Ten things Bob cannot do that PAC Rattle can ===\n");
    println!("{}", "=".repeat(100));

    let mut demonstrated = 0;
    for (index, gap) in gaps.iter().enumerate() {
        println!("{:>2}. {}", index + 1, gap.name);
        println!("    Bob : {}", gap.bob);
        println!("    PAC : {}", gap.pac);
        match (gap.run)() {
            Ok(observed) => {
                demonstrated += 1;
                println!("    ->  {}", observed);
            }
            Err(error) => println!("    ->  NOT DEMONSTRATED: {}", error),
        }
        println!();
    }

    println!("\n{} of {} gaps demonstrated", demonstrated, gaps.len());
}

fn gaps() -> Vec<Gap> {
    vec![
        Gap {
            name: "glb_import",
            bob: "GLB import not implemented (OBJ/STL only)",
            pac: "imports a glTF binary and audits it",
            run: glb_import,
        },
        Gap {
            name: "dimension_window",
            bob: "reports bbox, checks no tolerance",
            pac: "rejects a part outside the declared size",
            run: dimension_window,
        },
        Gap {
            name: "silhouette_reference",
            bob: "no projection or outline contract",
            pac: "matches the declared front outline",
            run: silhouette_reference,
        },
        Gap {
            name: "cross_view_consistency",
            bob: "no multi-view statistical bound",
            pac: "Azuma-McDiarmid bound over K views",
            run: cross_view_consistency,
        },
        Gap {
            name: "pose_deformability",
            bob: "static per-part checks only",
            pac: "samples poses, bounds the failure rate",
            run: pose_deformability,
        },
        Gap {
            name: "peak_strain",
            bob: "no strain contract at all",
            pac: "L-infinity ceiling refuses one hard pose",
            run: peak_strain,
        },
        Gap {
            name: "conformal_aesthetic",
            bob: "no aesthetic or statistical contract",
            pac: "conformal lower bound >= 0.70",
            run: conformal_aesthetic,
        },
        Gap {
            name: "bradley_terry_preference",
            bob: "no preference model",
            pac: "win probability with a Hoeffding margin",
            run: bradley_terry_preference,
        },
        Gap {
            name: "volumetric_fill_floor",
            bob: "reports vol; no floor contract",
            pac: "rejects a hollow block at a box-class floor",
            run: volumetric_fill_floor,
        },
        Gap {
            name: "signed_certificate",
            bob: "prints JSON per run, signs nothing",
            pac: "content-addressed, signed .pratt certificate",
            run: signed_certificate,
        },
    ]
}

// ---------------------------------------------------------------------------
// The ten demonstrations
// ---------------------------------------------------------------------------

/// Bob cannot import a glTF binary. The import layer can: parts, welding,
/// and notes about what it did.
fn glb_import() -> Result<String, String> {
    let imported = pac_rattle::import::Imported::from_bytes(&tiny_glb())?;
    let vertices: usize = imported
        .parts
        .iter()
        .map(|part| part.mesh.vertices.len())
        .sum();
    Ok(format!(
        "imported {} part(s), {} vertices",
        imported.parts.len(),
        vertices
    ))
}

/// Bob reports a bounding box; it does not compare it with a specification.
fn dimension_window() -> Result<String, String> {
    let cube = minimal::cube().mesh;
    let spec = MeasurementSpec {
        height_mm: Interval::new(399.0, 401.0),
        width_mm: Interval::new(399.0, 401.0),
        depth_mm: Interval::new(399.0, 401.0),
        min_volumetric_ratio: 0.90,
        max_genus: 0,
        min_wall_thickness_mm: 0.0,
    };
    spec.verify_mesh_dimensions(&cube)
        .map_err(|error| format!("the cube should fit its own spec: {}", error))?;

    let oversize = scaled(&cube, 1.01);
    let error = spec
        .verify_mesh_dimensions(&oversize)
        .expect_err("a 1% oversize part must be rejected");
    Ok(format!(
        "404mm part rejected: {}",
        error.split(':').next().unwrap_or(&error)
    ))
}

/// Bob has no projection. The contracts compare the front outline with the
/// declared one — and the outline has to be projected through the camera.
fn silhouette_reference() -> Result<String, String> {
    let design = generate::star_badge();
    let mesh = design.mesh();
    let good = design.silhouette();
    let mut rng = VerifiedRng::new(1);
    let cameras: Vec<CameraView> = (0..8).map(|_| CameraView::random(&mut rng)).collect();

    let error = verify_cross_view_consistency(
        &mesh,
        &[good],
        &Sample::<CameraView, 8>::new(cameras.clone()),
        EPSILON,
        DELTA,
    )
    .map_err(|error| format!("the declared outline should match: {}", error))?;

    // The same outline taken from the world-space extremes instead of the
    // projected ones: wrong for any shape that is not left-right symmetric.
    let wrong = Silhouette {
        camera: CameraView::front(),
        boundary_points: world_extremes(&mesh),
    };
    let rejected = verify_cross_view_consistency(
        &mesh,
        &[wrong],
        &Sample::<CameraView, 8>::new(cameras),
        EPSILON,
        DELTA,
    )
    .expect_err("the world-space outline must not match");

    Ok(format!(
        "declared outline error {:.4}; world-space outline rejected ({})",
        error,
        rejected.split(':').next().unwrap_or(&rejected)
    ))
}

/// Bob has no multi-view bound. The contracts sample K viewpoints and hold the
/// mean silhouette deviation to the Azuma–McDiarmid bound.
fn cross_view_consistency() -> Result<String, String> {
    let cube = minimal::cube().mesh;
    let camera = CameraView::front();
    let own: Silhouette = Silhouette {
        camera: camera.clone(),
        boundary_points: cube.vertices.iter().map(|v| camera.project(v)).collect(),
    };

    let mut rng = VerifiedRng::new(2);
    let cameras: Vec<CameraView> = (0..16).map(|_| CameraView::random(&mut rng)).collect();
    let error = verify_cross_view_consistency(
        &cube,
        &[own],
        &Sample::<CameraView, 16>::new(cameras.clone()),
        EPSILON,
        DELTA,
    )
    .map_err(|error| format!("a matching asset must pass: {}", error))?;

    // A sphere's outline does not describe a cube.
    let sphere = minimal::octahedron().mesh;
    let foreign = Silhouette {
        camera: camera.clone(),
        boundary_points: sphere.vertices.iter().map(|v| camera.project(v)).collect(),
    };
    let rejected = verify_cross_view_consistency(
        &cube,
        &[foreign],
        &Sample::<CameraView, 16>::new(cameras),
        EPSILON,
        DELTA,
    )
    .expect_err("a foreign outline must fail the bound");

    Ok(format!(
        "own outline error {:.4}; foreign outline rejected",
        error
    ))
    .map(|text| {
        format!(
            "{} ({})",
            text,
            rejected.split(':').next().unwrap_or(&rejected)
        )
    })
}

/// Bob's checks are static. The contracts sample natural poses and bound the
/// fraction that fail.
fn pose_deformability() -> Result<String, String> {
    let mesh = minimal::cube().mesh;
    let rest = Skeleton::humanoid_rest();
    let mut rng = VerifiedRng::new(42);
    let sampler = sample_natural_pose(&rest);
    let poses: Vec<Skeleton> = (0..20).map(|_| sampler.sample(&mut rng)).collect();
    let max = verify_pose_deformability(
        &mesh,
        &rest,
        &Sample::<Skeleton, 20>::new(poses),
        EPSILON,
        DELTA,
        0.12,
    )?;
    Ok(format!("20 natural poses, max strain {:.4}", max))
}

/// A single hard pose sits exactly at delta, so the average-case bound would
/// accept it. The L-infinity ceiling refuses it outright.
fn peak_strain() -> Result<String, String> {
    let mesh = minimal::cube().mesh;
    let rest = Skeleton::humanoid_rest();
    let mut hard = rest.clone();
    hard.bones[3].current_rotation = [1.5, 1.5, 0.0];
    hard.bones[4].current_rotation = [1.5, 1.5, 0.0];
    let strain = compute_deformation_strain(&mesh, &rest, &hard);

    let mut poses = vec![rest.clone(); 19];
    poses.push(hard);
    let sample = Sample::<Skeleton, 20>::new(poses);

    // The average-case bound alone accepts one failure out of twenty.
    verify_pose_deformability(&mesh, &rest, &sample, EPSILON, DELTA, 1.0)
        .map_err(|error| format!("one failure is at delta and should pass: {}", error))?;
    // The ceiling does not.
    let error = verify_pose_deformability(&mesh, &rest, &sample, EPSILON, DELTA, 0.12)
        .expect_err("the ceiling must refuse a 0.30 peak");

    Ok(format!(
        "strain {:.2}: average accepts 1/20, ceiling refuses ({})",
        strain,
        error.split(':').next().unwrap_or(&error)
    ))
}

/// Bob has no statistical aesthetic contract. The conformal lower bound must
/// clear the threshold.
fn conformal_aesthetic() -> Result<String, String> {
    let auditor = PerceptualAuditor::new();
    let score = auditor.evaluate_aesthetic_score(0.88, 0.85);
    let calibrator = ConformalCalibrator::new(vec![
        0.02, 0.03, 0.04, 0.05, 0.06, 0.08, 0.09, 0.10, 0.115, 0.125,
    ]);
    let (passed, lower, upper) = auditor
        .verify_aesthetic_conformal(score, &calibrator, 0.10, 0.70)
        .map_err(|error| error.to_string())?;
    if !passed {
        return Err("the reference calibration set should pass".to_string());
    }
    Ok(format!(
        "score {:.3} -> conformal [{:.2}, {:.2}], lower >= 0.70",
        score, lower, upper
    ))
}

/// Bob has no preference model. The Bradley–Terry win probability comes with
/// its Hoeffding margin.
fn bradley_terry_preference() -> Result<String, String> {
    let (win_prob, margin) = BradleyTerrySolver::evaluate_pairwise_preference(420, 180, DELTA)
        .map_err(|error| error.to_string())?;
    Ok(format!(
        "420-180 tournament -> win prob {:.2} +/- {:.2}",
        win_prob, margin
    ))
}

/// Bob reports `vol` and a bounding box; it has no floor contract. The
/// seventh contract compares the enclosed fill with a declared minimum — and
/// it separates a hollow block from a solid one at the same outer size.
fn volumetric_fill_floor() -> Result<String, String> {
    let solid = box_solid();
    let hollow = hollow_box();
    let spec = MeasurementSpec {
        height_mm: Interval::new(499.0, 501.0),
        width_mm: Interval::new(499.0, 501.0),
        depth_mm: Interval::new(499.0, 501.0),
        min_volumetric_ratio: 0.95,
        max_genus: 0,
        min_wall_thickness_mm: 0.0,
    };
    let solid_fill = solid.enclosed_volume_ratio();
    let hollow_fill = hollow.enclosed_volume_ratio();
    spec.verify_volumetric_integrity(&solid)
        .map_err(|error| format!("the solid block should pass: {}", error))?;
    let error = spec
        .verify_volumetric_integrity(&hollow)
        .expect_err("the hollow block must fail a box-class floor");

    Ok(format!(
        "solid fills {:.3} (passes); hollow fills {:.3} (rejected)",
        solid_fill, hollow_fill
    ))
    .map(|text| format!("{}; {}", text, error.split(':').next().unwrap_or(&error)))
}

/// Bob prints JSON per run and signs nothing. A `.pratt` certificate names the
/// geometry by its SHA-256 and carries a signature over the claims.
fn signed_certificate() -> Result<String, String> {
    let mesh = minimal::cube().mesh;
    let (min, max) = mesh.bounding_box();
    let camera = CameraView::front();
    let pipeline = PacRattlePipeline {
        spec: MeasurementSpec {
            height_mm: Interval::new(max.y - min.y - 1.0, max.y - min.y + 1.0),
            width_mm: Interval::new(max.x - min.x - 1.0, max.x - min.x + 1.0),
            depth_mm: Interval::new(max.z - min.z - 1.0, max.z - min.z + 1.0),
            min_volumetric_ratio: 0.90,
            max_genus: 0,
            min_wall_thickness_mm: 0.0,
        },
        reference_silhouettes: vec![Silhouette {
            camera: camera.clone(),
            boundary_points: mesh.vertices.iter().map(|v| camera.project(v)).collect(),
        }],
        calibration_set: ConformalCalibrator::new(vec![
            0.02, 0.03, 0.04, 0.05, 0.06, 0.08, 0.09, 0.10, 0.115, 0.125,
        ]),
        rest_skeleton: Skeleton::humanoid_rest(),
    };
    let certificate = pipeline
        .verify_asset::<16, 8>("cube", &mesh, EPSILON, DELTA, 0.10, 420, 180)
        .map_err(|error| error.to_string())?;
    if !certificate.verify_signature() {
        return Err("the certificate should verify".to_string());
    }
    let mut tampered: PrattCertificate = certificate.clone();
    tampered.claims.height_mm = 1.0;
    if tampered.verify_signature() {
        return Err("tampering must break the signature".to_string());
    }
    Ok(format!(
        "{} ..., signature {} ...; tampering detected",
        &certificate.metadata.hash_sha256[..19],
        &certificate.signature[..23]
    ))
}

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

/// Scales every vertex about the origin.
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

/// The world-space x extremes of the rings, which is *not* the projected
/// outline for a shape that is not left-right symmetric.
fn world_extremes(mesh: &Mesh) -> Vec<(f64, f64)> {
    let mut by_height: std::collections::BTreeMap<i64, (f64, f64, f64)> =
        std::collections::BTreeMap::new();
    for vertex in &mesh.vertices {
        let key = (vertex.y * 1000.0).round() as i64;
        let entry = by_height
            .entry(key)
            .or_insert((f64::INFINITY, f64::NEG_INFINITY, vertex.y));
        entry.0 = entry.0.min(vertex.x);
        entry.1 = entry.1.max(vertex.x);
    }
    let mut points = Vec::new();
    for (_, (min_x, max_x, y)) in by_height {
        points.push((min_x, y));
        points.push((max_x, y));
    }
    points
}

/// A closed box spanning 500mm on each axis.
fn box_solid() -> Mesh {
    let h = 250.0;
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
    Mesh { vertices, faces }
}

/// The same outer box with an internal cavity that opens at the top.
fn hollow_box() -> Mesh {
    let a = 250.0;
    let c = 150.0;
    let height = 500.0;
    let floor = 80.0;
    let vertices = vec![
        // outer bottom and top
        Point3D::new(-a, 0.0, -a),
        Point3D::new(a, 0.0, -a),
        Point3D::new(a, 0.0, a),
        Point3D::new(-a, 0.0, a),
        Point3D::new(-a, height, -a),
        Point3D::new(a, height, -a),
        Point3D::new(a, height, a),
        Point3D::new(-a, height, a),
        // cavity floor and its opening at the top
        Point3D::new(-c, floor, -c),
        Point3D::new(c, floor, -c),
        Point3D::new(c, floor, c),
        Point3D::new(-c, floor, c),
        Point3D::new(-c, height, -c),
        Point3D::new(c, height, -c),
        Point3D::new(c, height, c),
        Point3D::new(-c, height, c),
    ];
    let faces = vec![
        vec![0, 3, 2, 1],
        vec![0, 1, 5, 4],
        vec![1, 2, 6, 5],
        vec![2, 3, 7, 6],
        vec![3, 0, 4, 7],
        vec![4, 5, 13, 12],
        vec![5, 6, 14, 13],
        vec![6, 7, 15, 14],
        vec![7, 4, 12, 15],
        vec![12, 13, 9, 8],
        vec![13, 14, 10, 9],
        vec![14, 15, 11, 10],
        vec![15, 12, 8, 11],
        vec![8, 9, 10, 11],
    ];
    Mesh { vertices, faces }
}

/// A glTF 2.0 binary holding one closed box: the format Bob cannot import.
fn tiny_glb() -> Vec<u8> {
    let h = 250.0f32;
    let positions: Vec<[f32; 3]> = vec![
        [-h, -h, -h],
        [h, -h, -h],
        [h, h, -h],
        [-h, h, -h],
        [-h, -h, h],
        [h, -h, h],
        [h, h, h],
        [-h, h, h],
    ];
    let indices: Vec<u16> = vec![
        0, 1, 2, 0, 2, 3, 4, 6, 5, 4, 7, 6, 0, 4, 5, 0, 5, 1, 3, 2, 6, 3, 6, 7, 0, 3, 7, 0, 7, 4,
        1, 5, 6, 1, 6, 2,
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
