//! Main executable demonstrating PAC Rattle verification on 3D Character Generation.
//!
//! This binary exercises the `pac_rattle` library surface; the full command line
//! tooling lives in `src/bin/pac-rattle-verify.rs`.

use pac_rattle::appeal::ConformalCalibrator;
use pac_rattle::core_stats::Interval;
use pac_rattle::geom_mesh::{MeasurementSpec, Mesh, Point3D};
use pac_rattle::orchestrator::PacRattlePipeline;
use pac_rattle::projection::{CameraView, Silhouette};
use pac_rattle::rigging::Skeleton;

/// Deterministic generator noise applied around the ideal reference geometry.
/// Bounded by ±0.03mm on the horizontal axes so that topology and the measured
/// height stay exact while the silhouette audit observes a realistic residual.
fn generator_noise(index: usize, axis: usize) -> f64 {
    const AMPLITUDE: f64 = 0.03;
    let pattern = ((index * 7 + axis * 13) % 5) as f64 - 2.0; // -2.0 ..= 2.0
    AMPLITUDE * pattern * 0.5
}

fn create_mock_humanoid_mesh(height: f64, width: f64, depth: f64) -> Mesh {
    // Generates a proper genus-0 watertight humanoid bounding mesh:
    // three quad rings (base, chest, head) closed by a base cap and a head cap.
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
            vertices.push(Point3D::new(
                sx * width * wf + generator_noise(index, 0),
                *y,
                sz * depth * df + generator_noise(index, 2),
            ));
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

fn create_mock_defective_mesh() -> Mesh {
    // Has non-manifold boundary (missing faces) and wrong measurements
    let vertices = vec![
        Point3D::new(0.0, 0.0, 0.0),
        Point3D::new(100.0, 0.0, 0.0),
        Point3D::new(100.0, 100.0, 0.0),
        Point3D::new(0.0, 100.0, 0.0),
    ];
    let faces = vec![vec![0, 1, 2]];
    // Open triangle, non-manifold
    Mesh { vertices, faces }
}

fn build_pipeline() -> PacRattlePipeline {
    // 1. Setup Measurement Specifications (Height: 1800mm, Width: 500mm, Depth: 300mm)
    let spec = MeasurementSpec {
        height_mm: Interval::new(1780.0, 1820.0),
        width_mm: Interval::new(480.0, 520.0),
        depth_mm: Interval::new(280.0, 320.0),
        // The reference humanoid is a tapered figure: it fills about 0.47 of
        // its bounding box, so the floor sits below that.
        min_volumetric_ratio: 0.40,
        max_genus: 0,
        min_wall_thickness_mm: 0.0,
    };
    // 2. Setup Reference Silhouettes (front view outline of the ideal reference geometry)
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
    // 3. Setup Conformal Calibration Scores (nonconformity residuals of the aesthetic
    //    scorer against the 3D Arena benchmark: |human rating - model score|)
    let calibration_scores = vec![0.02, 0.03, 0.04, 0.05, 0.06, 0.08, 0.09, 0.10, 0.115, 0.125];
    let calibrator = ConformalCalibrator::new(calibration_scores);
    // 4. Setup Rest Skeleton
    let rest_skeleton = Skeleton::humanoid_rest();
    // 5. Initialize PAC Rattle Pipeline
    PacRattlePipeline {
        spec,
        reference_silhouettes: vec![ref_silhouette],
        calibration_set: calibrator,
        rest_skeleton,
    }
}

fn main() {
    println!("=========================================================");
    println!(" PAC RATTLE VERIFIER TEST SUITE ");
    println!("=========================================================\n");

    let pipeline = build_pipeline();

    // Parameters: K=40 view samples, P=20 poses, epsilon=0.08, delta=0.05, alpha=0.10
    const K_VIEWS: usize = 40;
    const P_POSES: usize = 20;
    let epsilon = 0.08;
    let delta = 0.05;
    let alpha = 0.10;

    // SCENARIO A: Valid 3D Model Verification
    println!("--- Running Scenario A: Valid 3D Character Model ---");
    let valid_mesh = create_mock_humanoid_mesh(1800.0, 500.0, 300.0);
    match pipeline.verify_asset::<K_VIEWS, P_POSES>(
        "Paladin_Hero_01",
        &valid_mesh,
        epsilon,
        delta,
        alpha,
        420, // Wins A
        180, // Wins B
    ) {
        Ok(cert) => {
            println!("SUCCESS: Asset 'Paladin_Hero_01' fully verified!");
            println!(" Certificate Hash: {}", cert.metadata.hash_sha256);
            println!(
                " Signature Status: {}",
                if cert.verify_signature() {
                    "VALID"
                } else {
                    "INVALID"
                }
            );
            println!(
                " Conformal Aesthetic Bound: {:.2}",
                cert.claims.aesthetic_conformal_lower
            );
            println!(
                " Pairwise Win Prob: {:.2}",
                cert.claims.bradley_terry_win_prob
            );
            println!(
                " Euler Characteristic: {}",
                cert.claims.euler_characteristic
            );
            println!(" Height: {:.1}mm", cert.claims.height_mm);
        }
        Err(e) => {
            eprintln!("ERROR verifying valid model: {}", e);
        }
    }

    println!("\n---------------------------------------------------------");
    // SCENARIO B: Defective Mesh (Non-manifold, missing measurements)
    println!("--- Running Scenario B: Defective Mesh ---");
    let defective_mesh = create_mock_defective_mesh();
    match pipeline.verify_asset::<K_VIEWS, P_POSES>(
        "Broken_Asset_Draft",
        &defective_mesh,
        epsilon,
        delta,
        alpha,
        150,
        450,
    ) {
        Ok(_) => {
            println!("FAILURE: Defective mesh was incorrectly approved!");
        }
        Err(e) => {
            println!(
                "PASSED REJECTION: Pipeline correctly rejected defective asset:\n -> {}",
                e
            );
        }
    }

    println!("\n=========================================================");
    println!(" ALL PAC RATTLE VERIFICATION COMPLETED ");
    println!("=========================================================");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_humanoid_is_a_closed_genus_zero_surface() {
        let mesh = create_mock_humanoid_mesh(1800.0, 500.0, 300.0);
        let (chi, v, e, f) = mesh.euler_characteristic();
        assert_eq!(chi, 2, "expected a genus-0 surface, got chi={}", chi);
        assert_eq!((v, e, f), (12, 20, 10));
        assert!(mesh.is_watertight_manifold());
    }

    #[test]
    fn mock_humanoid_matches_the_measurement_spec() {
        let mesh = create_mock_humanoid_mesh(1800.0, 500.0, 300.0);
        let spec = MeasurementSpec {
            height_mm: Interval::new(1780.0, 1820.0),
            width_mm: Interval::new(480.0, 520.0),
            depth_mm: Interval::new(280.0, 320.0),
            min_volumetric_ratio: 0.40,
            max_genus: 0,
            min_wall_thickness_mm: 0.0,
        };
        assert!(spec.verify_mesh_dimensions(&mesh).is_ok());
        let (min_pt, max_pt) = mesh.bounding_box();
        assert_eq!(max_pt.y - min_pt.y, 1800.0);
    }

    #[test]
    fn defective_mock_is_rejected_by_the_pipeline() {
        let pipeline = build_pipeline();
        let mesh = create_mock_defective_mesh();
        let result =
            pipeline.verify_asset::<8, 4>("Broken_Asset_Draft", &mesh, 0.08, 0.05, 0.10, 150, 450);
        let err = result.unwrap_err().to_string();
        assert!(
            err.contains("Non-manifold edge"),
            "unexpected rejection reason: {}",
            err
        );
    }

    #[test]
    fn valid_mock_is_certified_by_the_pipeline() {
        let pipeline = build_pipeline();
        let mesh = create_mock_humanoid_mesh(1800.0, 500.0, 300.0);
        let cert = pipeline
            .verify_asset::<40, 20>("Paladin_Hero_01", &mesh, 0.08, 0.05, 0.10, 420, 180)
            .expect("the reference asset must verify");
        assert!(cert.verify_signature());
        assert_eq!(cert.claims.euler_characteristic, 2);
        assert!(cert.claims.is_manifold);
        assert!(cert.claims.max_projection_error < 0.08);
        assert!(cert.claims.max_deformation_strain < 0.08);
        assert!(cert.claims.aesthetic_conformal_lower >= 0.70);
        assert!((cert.claims.bradley_terry_win_prob - 0.70).abs() < 1e-12);
    }
}
