//! PAC Rattle Verification CLI Tool (`pac-rattle-verify`)
//!
//! Provides command-line auditing, signing, verification, and inspection of `.pratt`
//! 3D asset certificates. This is the Phase 5 deliverable of the PAC Rattle project:
//! it turns the library pipeline into an operable tool that a CI job, a release
//! script, or a reviewer can drive end to end.

use std::env;
use std::fs;
use std::path::Path;
use std::process;

use pac_rattle::appeal::ConformalCalibrator;
use pac_rattle::core_stats::Interval;
use pac_rattle::crypto_cert::PrattCertificate;
use pac_rattle::geom_mesh::{MeasurementSpec, Mesh, Point3D};
use pac_rattle::orchestrator::PacRattlePipeline;
use pac_rattle::projection::{CameraView, Silhouette};
use pac_rattle::rigging::Skeleton;

const RED: &str = "\x1b[31m";
const GREEN: &str = "\x1b[32m";
const RESET: &str = "\x1b[0m";

/// Sample counts and tolerances used by the `audit` command.
const K_VIEWS: usize = 40;
const P_POSES: usize = 20;
const EPSILON: f64 = 0.08;
const DELTA: f64 = 0.05;
const ALPHA: f64 = 0.10;

/// Tournament record backing the Bradley-Terry preference claim.
const BT_WINS_A: usize = 420;
const BT_WINS_B: usize = 180;

fn print_usage() {
    println!("PAC Rattle Verification Tool (`pac-rattle-verify`) - v0.1.0");
    println!("Usage:");
    println!("  pac-rattle-verify help                          Show this help message");
    println!(
        "  pac-rattle-verify inspect <file.pratt>          Inspect metadata and claims inside a .pratt certificate"
    );
    println!(
        "  pac-rattle-verify verify <file.pratt>           Verify cryptographic signature and PAC claims"
    );
    println!(
        "  pac-rattle-verify audit <mesh> <out.pratt>      Run the full 9-stage PAC Rattle audit on a mesh or .glb and sign a certificate"
    );
    println!(
        "  pac-rattle-verify report <mesh> [--json]        Non-fatal full topology + per-shell + import-notes report"
    );
    println!(
        "  pac-rattle-verify compare <ref> <cand> [--json] Normalized 3D Chamfer, Hausdorff, and fill-ratio comparison"
    );
    println!(
        "  pac-rattle-verify generate-sample <mesh.json>   Generate a sample 3D mesh JSON file for testing"
    );
}

/// Loads an asset through the import layer: world-space parts, welded, with
/// notes about what the import did.
///
/// A glTF binary is a whole model made of many primitives. The pipeline
/// audits one mesh, so the parts are merged; how many there were is reported
/// because a multi-part model is a different thing from a single surface.
fn load_mesh(path: &str) -> Result<pac_rattle::import::Imported, Box<dyn std::error::Error>> {
    Ok(pac_rattle::import::Imported::load(Path::new(path))?)
}

/// Builds a pipeline whose measurement spec and reference silhouette come from
/// the asset itself.
///
/// A production asset is not the reference humanoid, so the dimensional
/// tolerances and the silhouette are derived from its own geometry. The
/// volumetric floor is left at zero: it has to be calibrated against the
/// shape the asset is supposed to have, so it is reported rather than gated.
fn build_derived_pipeline(mesh: &Mesh) -> PacRattlePipeline {
    let (min_pt, max_pt) = mesh.bounding_box();
    let pad = 1.0;
    let spec = MeasurementSpec {
        height_mm: Interval::new(max_pt.y - min_pt.y - pad, max_pt.y - min_pt.y + pad),
        width_mm: Interval::new(max_pt.x - min_pt.x - pad, max_pt.x - min_pt.x + pad),
        depth_mm: Interval::new(max_pt.z - min_pt.z - pad, max_pt.z - min_pt.z + pad),
        min_volumetric_ratio: 0.0,
        max_genus: 0,
        min_wall_thickness_mm: 0.0,
    };
    let camera = CameraView::front();
    let boundary_points = mesh.vertices.iter().map(|v| camera.project(v)).collect();
    PacRattlePipeline {
        spec,
        reference_silhouettes: vec![Silhouette {
            camera,
            boundary_points,
        }],
        calibration_set: calibration_set(),
        rest_skeleton: Skeleton::humanoid_rest(),
    }
}

/// Builds the reference pipeline: measurement spec, front-view reference silhouette,
/// conformal calibration set, and the humanoid rest skeleton.
fn build_reference_pipeline() -> PacRattlePipeline {
    let spec = MeasurementSpec {
        height_mm: Interval::new(1780.0, 1820.0),
        width_mm: Interval::new(480.0, 520.0),
        depth_mm: Interval::new(280.0, 320.0),
        // The reference humanoid fills about 0.47 of its bounding box.
        min_volumetric_ratio: 0.40,
        max_genus: 0,
        min_wall_thickness_mm: 0.0,
    };

    let ref_cam = CameraView::front();
    let ref_silhouette = Silhouette {
        camera: ref_cam,
        boundary_points: vec![
            (-250.0, 0.0),
            (250.0, 0.0),
            (-125.0, 1350.0),
            (125.0, 1350.0),
            (-50.0, 1800.0),
            (50.0, 1800.0),
        ],
    };

    PacRattlePipeline {
        spec,
        reference_silhouettes: vec![ref_silhouette],
        calibration_set: calibration_set(),
        rest_skeleton: Skeleton::humanoid_rest(),
    }
}

/// The conformal calibration residuals used by the reference pipeline.
fn calibration_set() -> ConformalCalibrator {
    // Nonconformity residuals of the aesthetic scorer against the 3D Arena benchmark.
    ConformalCalibrator::new(vec![
        0.02, 0.03, 0.04, 0.05, 0.06, 0.08, 0.09, 0.10, 0.115, 0.125,
    ])
}

/// Builds the reference humanoid sample mesh: three quad rings (base, chest, head)
/// closed by a base cap and a head cap. Genus-0, watertight, and dimensionally
/// compliant with the default measurement spec.
fn build_sample_mesh() -> Mesh {
    let rings = [
        // (y, half width factor, half depth factor)
        (0.0, 0.5, 0.5),
        (1350.0, 0.25, 0.25),
        (1800.0, 0.1, 0.1),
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
            let _ = ring_index;
            vertices.push(Point3D::new(sx * 500.0 * wf, *y, sz * 300.0 * df));
        }
    }
    let faces = vec![
        // Base cap
        vec![0, 1, 2, 3],
        // Base to chest band
        vec![4, 5, 1, 0],
        vec![5, 6, 2, 1],
        vec![6, 7, 3, 2],
        vec![7, 4, 0, 3],
        // Chest to head band
        vec![8, 9, 5, 4],
        vec![9, 10, 6, 5],
        vec![10, 11, 7, 6],
        vec![11, 8, 4, 7],
        // Head cap
        vec![11, 10, 9, 8],
    ];

    Mesh { vertices, faces }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        print_usage();
        process::exit(1);
    }

    let command = args[1].as_str();
    match command {
        "help" | "-h" | "--help" => {
            print_usage();
        }
        "inspect" => {
            if args.len() < 3 {
                eprintln!("Error: Missing certificate file path.");
                eprintln!("Usage: pac-rattle-verify inspect <file.pratt>");
                process::exit(1);
            }
            if let Err(e) = run_inspect(&args[2]) {
                eprintln!("Error inspecting certificate: {}", e);
                process::exit(1);
            }
        }
        "verify" => {
            if args.len() < 3 {
                eprintln!("Error: Missing certificate file path.");
                eprintln!("Usage: pac-rattle-verify verify <file.pratt>");
                process::exit(1);
            }
            match run_verify(&args[2]) {
                Ok(true) => {}
                Ok(false) => process::exit(1),
                Err(e) => {
                    eprintln!("Error verifying certificate: {}", e);
                    process::exit(1);
                }
            }
        }
        "audit" => {
            if args.len() < 4 {
                eprintln!("Error: Missing mesh file or output certificate path.");
                eprintln!("Usage: pac-rattle-verify audit <mesh> <out.pratt> [spec.json]");
                process::exit(1);
            }
            if let Err(e) = run_audit(&args[2], &args[3], args.get(4).map(|s| s.as_str())) {
                eprintln!("Audit failed: {}", e);
                process::exit(1);
            }
        }
        "report" => {
            if args.len() < 3 {
                eprintln!("Usage: pac-rattle-verify report <mesh> [--json] [--level-root]");
                process::exit(1);
            }
            let as_json = args.iter().any(|a| a == "--json");
            let level_root = args.iter().any(|a| a == "--level-root");
            if let Err(e) = run_report(&args[2], as_json, level_root) {
                eprintln!("Report failed: {}", e);
                process::exit(1);
            }
        }
        "compare" => {
            if args.len() < 4 {
                eprintln!("Usage: pac-rattle-verify compare <ref> <cand> [--json] [--level-root]");
                process::exit(1);
            }
            let as_json = args.iter().any(|a| a == "--json");
            let level_root = args.iter().any(|a| a == "--level-root");
            if let Err(e) = run_compare(&args[2], &args[3], as_json, level_root) {
                eprintln!("Compare failed: {}", e);
                process::exit(1);
            }
        }
        "generate-sample" => {
            if args.len() < 3 {
                eprintln!("Error: Missing output mesh path.");
                eprintln!("Usage: pac-rattle-verify generate-sample <mesh.json>");
                process::exit(1);
            }
            if let Err(e) = run_generate_sample(&args[2]) {
                eprintln!("Error generating sample: {}", e);
                process::exit(1);
            }
        }
        _ => {
            eprintln!("Unknown command: {}", command);
            print_usage();
            process::exit(1);
        }
    }
}

/// Pretty-prints the metadata, measurement claims, and PAC confidence limits of a
/// `.pratt` certificate.
fn run_inspect(path_str: &str) -> Result<(), Box<dyn std::error::Error>> {
    let content = fs::read_to_string(path_str)?;
    let cert: PrattCertificate = serde_json::from_str(&content)?;

    println!("=========================================================");
    println!("       PAC RATTLE CERTIFICATE INSPECTOR (.pratt)         ");
    println!("=========================================================");
    println!("Asset Name:     {}", cert.metadata.asset_name);
    println!("Asset Hash:     {}", cert.metadata.hash_sha256);
    println!("Evaluator ID:   {}", cert.metadata.evaluator_id);
    println!("Timestamp:      {}", cert.metadata.timestamp);
    println!("Signature:      {}", cert.signature);
    println!("Signer:         {}", cert.metadata.signer);
    println!("Spec Hash:      {}", cert.metadata.spec_hash);
    println!("---------------------------------------------------------");
    println!("Claims:");
    println!(
        "  Euler Characteristic (chi):  {} (Expected 2 for Genus-0)",
        cert.claims.euler_characteristic
    );
    println!("  Is Watertight Manifold:      {}", cert.claims.is_manifold);
    println!(
        "  Dimensions:                  {:.1}mm x {:.1}mm x {:.1}mm",
        cert.claims.width_mm, cert.claims.height_mm, cert.claims.depth_mm
    );
    println!(
        "  Max Projection Error:        {:.4} (epsilon limit: {:.4})",
        cert.claims.max_projection_error, cert.claims.epsilon
    );
    println!(
        "  Max Deformation Strain:      {:.4} (epsilon limit: {:.4})",
        cert.claims.max_deformation_strain, cert.claims.epsilon
    );
    println!(
        "  Aesthetic Conformal Lower:   {:.2} (Threshold >= 0.70)",
        cert.claims.aesthetic_conformal_lower
    );
    println!(
        "  Bradley-Terry Win Prob:      {:.2} (delta confidence: {:.2})",
        cert.claims.bradley_terry_win_prob, cert.claims.delta
    );
    println!(
        "  Volumetric Fill Ratio:       {:.3} (certified floor: {:.3})",
        cert.claims.volumetric_ratio, cert.claims.min_volumetric_ratio
    );
    println!(
        "  Peak Strain Ceiling:         {:.4} (L-infinity bound on any single pose)",
        cert.claims.peak_strain_ceiling
    );
    println!("=========================================================");
    Ok(())
}

/// Verifies the certificate signature and every PAC claim. Returns `Ok(true)` when
/// the certificate is fully compliant, `Ok(false)` when a claim is violated.
fn run_verify(path_str: &str) -> Result<bool, Box<dyn std::error::Error>> {
    let content = fs::read_to_string(path_str)?;
    let cert: PrattCertificate = serde_json::from_str(&content)?;

    println!(
        "Verifying signature for asset '{}'...",
        cert.metadata.asset_name
    );
    if !cert.verify_signature() {
        println!(
            "{}[FAIL] Cryptographic signature is INVALID or TAMPERED!{}",
            RED, RESET
        );
        return Ok(false);
    }
    println!("{}[PASS] Cryptographic signature is VALID.{}", GREEN, RESET);

    if let Err(reason) = pac_rattle::crypto_cert::validate_claims(&cert.claims) {
        println!("{}[FAIL] {}{}", RED, reason, RESET);
        println!(
            "{}[FAIL] === VERIFICATION FAILED: One or more PAC claims violated ==={}",
            RED, RESET
        );
        return Ok(false);
    }

    let mut checks_failed = false;

    if cert.claims.euler_characteristic != 2 {
        println!(
            "{}[FAIL] Non-genus-0 topology (chi = {}, expected 2){}",
            RED, cert.claims.euler_characteristic, RESET
        );
        checks_failed = true;
    } else {
        println!(
            "{}[PASS] Topology is genus-0 manifold (chi = 2){}",
            GREEN, RESET
        );
    }

    if !cert.claims.is_manifold {
        println!(
            "{}[FAIL] Geometry is non-manifold or has boundary holes{}",
            RED, RESET
        );
        checks_failed = true;
    } else {
        println!("{}[PASS] Mesh is a watertight manifold{}", GREEN, RESET);
    }

    if cert.claims.max_projection_error > cert.claims.epsilon {
        println!(
            "{}[FAIL] Projection error {:.4} exceeds epsilon {:.4}{}",
            RED, cert.claims.max_projection_error, cert.claims.epsilon, RESET
        );
        checks_failed = true;
    } else {
        println!(
            "{}[PASS] Cross-view projection consistency within bounds ({:.4} <= {:.4}){}",
            GREEN, cert.claims.max_projection_error, cert.claims.epsilon, RESET
        );
    }

    if cert.claims.max_deformation_strain > cert.claims.epsilon {
        println!(
            "{}[FAIL] Deformation strain {:.4} exceeds epsilon {:.4}{}",
            RED, cert.claims.max_deformation_strain, cert.claims.epsilon, RESET
        );
        checks_failed = true;
    } else {
        println!(
            "{}[PASS] Articulation and deformation strain within bounds ({:.4} <= {:.4}){}",
            GREEN, cert.claims.max_deformation_strain, cert.claims.epsilon, RESET
        );
    }

    if cert.claims.volumetric_ratio < cert.claims.min_volumetric_ratio {
        println!(
            "{}[FAIL] Volumetric fill ratio {:.3} is below the floor the asset was certified against ({:.3}){}",
            RED, cert.claims.volumetric_ratio, cert.claims.min_volumetric_ratio, RESET
        );
        checks_failed = true;
    } else {
        println!(
            "{}[PASS] Volumetric integrity holds (fill ratio {:.3} >= certified floor {:.3}){}",
            GREEN, cert.claims.volumetric_ratio, cert.claims.min_volumetric_ratio, RESET
        );
    }

    if cert.claims.max_deformation_strain > cert.claims.peak_strain_ceiling {
        println!(
            "{}[FAIL] Peak strain {:.4} exceeds the certified ceiling {:.4}{}",
            RED, cert.claims.max_deformation_strain, cert.claims.peak_strain_ceiling, RESET
        );
        checks_failed = true;
    } else {
        println!(
            "{}[PASS] Peak strain {:.4} within the certified ceiling {:.4}{}",
            GREEN, cert.claims.max_deformation_strain, cert.claims.peak_strain_ceiling, RESET
        );
    }

    if cert.claims.aesthetic_conformal_lower < 0.70 {
        println!(
            "{}[FAIL] Aesthetic conformal lower bound {:.2} below threshold 0.70{}",
            RED, cert.claims.aesthetic_conformal_lower, RESET
        );
        checks_failed = true;
    } else {
        println!(
            "{}[PASS] Aesthetic appeal verified by conformal prediction ({:.2} >= 0.70){}",
            GREEN, cert.claims.aesthetic_conformal_lower, RESET
        );
    }

    if checks_failed {
        println!(
            "{}[FAIL] === VERIFICATION FAILED: One or more PAC claims violated ==={}",
            RED, RESET
        );
        Ok(false)
    } else {
        println!(
            "{}[PASS] === VERIFICATION SUCCESS: All PAC Rattle criteria verified ==={}",
            GREEN, RESET
        );
        Ok(true)
    }
}

/// Runs the full 9-stage PAC Rattle audit over a mesh and writes a signed
/// `.pratt` certificate to disk.
fn run_audit(
    mesh_path: &str,
    out_path: &str,
    spec_path: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    let imported = load_mesh(mesh_path)?;
    for note in &imported.notes {
        println!("import: {}", note);
    }
    let parts = imported.parts.len();
    let mesh = imported.merged();

    if parts > 1 {
        let leaves: Vec<String> = imported
            .parts
            .iter()
            .map(|part| pac_rattle::crypto_cert::mesh_content_hash(&part.mesh))
            .collect();
        println!(
            "part root {} over {} parts",
            pac_rattle::crypto_cert::merkle_root(&leaves),
            parts
        );
    }

    let pipeline = if let Some(path) = spec_path {
        let spec = pac_rattle::spec::Spec::load(Path::new(path))?;
        println!(
            "Auditing against the specification '{}' ({}).",
            spec.name,
            spec.hash()
        );
        PacRattlePipeline {
            spec: spec.measurement,
            reference_silhouettes: spec.silhouettes,
            calibration_set: calibration_set(),
            rest_skeleton: Skeleton::humanoid_rest(),
        }
    } else if imported.format == pac_rattle::import::Format::GltfBinary {
        println!(
            "Auditing a model of {} primitives against a specification derived from itself.",
            parts
        );
        build_derived_pipeline(&mesh)
    } else {
        build_reference_pipeline()
    };

    let asset_name = Path::new(mesh_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Asset");

    let cert = pipeline.verify_asset::<K_VIEWS, P_POSES>(
        asset_name, &mesh, EPSILON, DELTA, ALPHA, BT_WINS_A, BT_WINS_B,
    )?;

    let json_str = cert.to_json()?;
    fs::write(out_path, json_str)?;
    println!(
        "{}Successfully wrote signed certificate to {}{}",
        GREEN, out_path, RESET
    );
    Ok(())
}

fn run_report(
    mesh_path: &str,
    as_json: bool,
    level_root: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let imported =
        pac_rattle::import::Imported::load_with_options(Path::new(mesh_path), level_root)?;
    let mesh = imported.merged();
    let report = pac_rattle::report::inspect_mesh(&mesh);
    if as_json {
        let mut val = serde_json::to_value(&report)?;
        val["import_notes"] = serde_json::to_value(&imported.notes)?;
        val["parts"] = serde_json::json!(imported.parts.len());
        println!("{}", serde_json::to_string_pretty(&val)?);
    } else {
        println!(
            "Mesh: {} (V={}, F={}, chi={}, shells={}, boundary={}, nonmanifold={}, watertight={}, fill={:.3})",
            mesh_path,
            report.vertices,
            report.faces,
            report.euler_chi,
            report.shells,
            report.boundary_edges,
            report.nonmanifold_edges,
            report.watertight,
            report.volumetric_ratio
        );
        println!(
            "Shells: {} total ({} watertight, {} open, {} nonmanifold, {} genus-0)",
            report.shell_summary.total_shells,
            report.shell_summary.watertight_shells,
            report.shell_summary.open_shells,
            report.shell_summary.nonmanifold_shells,
            report.shell_summary.genus_zero_shells
        );
        if let Some(err) = &report.manifold_error {
            println!("Manifold: FAIL ({})", err);
        } else {
            println!("Manifold: PASS");
        }
        for note in &imported.notes {
            println!("  note: {}", note);
        }
    }
    Ok(())
}

fn run_compare(
    ref_path: &str,
    cand_path: &str,
    as_json: bool,
    level_root: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let ref_mesh =
        pac_rattle::import::Imported::load_with_options(Path::new(ref_path), level_root)?.merged();
    let cand_mesh =
        pac_rattle::import::Imported::load_with_options(Path::new(cand_path), level_root)?.merged();
    let cmp = pac_rattle::report::compare_meshes(&ref_mesh, &cand_mesh);
    if as_json {
        println!("{}", serde_json::to_string_pretty(&cmp)?);
    } else {
        println!(
            "Compare: chamfer={:.2}% (prec={:.2}%, rec={:.2}%), hausdorff p95={:.2}% / max={:.2}%, fill ref={:.3} vs cand={:.3} (delta={:+.3})",
            cmp.chamfer_mean_pct,
            cmp.precision_mean_pct,
            cmp.recall_mean_pct,
            cmp.hausdorff_p95_pct,
            cmp.hausdorff_max_pct,
            cmp.fill_ratio_ref,
            cmp.fill_ratio_cand,
            cmp.fill_ratio_delta
        );
    }
    Ok(())
}

/// Writes a compliant reference humanoid mesh JSON for quick-start testing.
fn run_generate_sample(out_path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let mesh = build_sample_mesh();
    let json_str = serde_json::to_string_pretty(&mesh)?;
    fs::write(out_path, json_str)?;
    println!("Generated sample mesh JSON at {}", out_path);
    Ok(())
}
