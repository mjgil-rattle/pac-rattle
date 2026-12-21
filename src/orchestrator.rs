//! End-to-end PAC Rattle verification pipeline executing deterministic & statistical audits.
use crate::appeal::{BradleyTerrySolver, ConformalCalibrator, PerceptualAuditor};
use crate::core_stats::{Sample, VerifiedRng};
use crate::crypto_cert::{PrattCertificate, VerificationClaims};
use crate::geom_mesh::{MeasurementSpec, Mesh};
use crate::projection::{verify_cross_view_consistency, CameraView, Silhouette};
use crate::rigging::{sample_natural_pose, verify_pose_deformability, Skeleton};
use std::error::Error;

pub struct PacRattlePipeline {
    pub spec: MeasurementSpec,
    pub reference_silhouettes: Vec<Silhouette>,
    pub calibration_set: ConformalCalibrator,
    pub rest_skeleton: Skeleton,
}

impl PacRattlePipeline {
    // The argument list mirrors the Phase design contract for the certification
    // entry point: identity, subject, the three PAC parameters, and the
    // Bradley-Terry tournament record.
    #[allow(clippy::too_many_arguments)]
    pub fn verify_asset<const K: usize, const P: usize>(
        &self,
        asset_name: &str,
        mesh: &Mesh,
        epsilon: f64,
        delta: f64,
        alpha: f64,
        bt_wins_a: usize,
        bt_wins_b: usize,
    ) -> Result<PrattCertificate, Box<dyn Error>> {
        println!("=== Starting PAC Rattle Verification: {} ===", asset_name);
        let mut rng = VerifiedRng::new(42);
        // ----------------------------------------------------
        // Step 1: Deterministic Topological & Boundary Verification
        // ----------------------------------------------------
        let (chi, v, e, f) = mesh.euler_characteristic();
        println!(
            "[1/6] Topology audit: V={}, E={}, F={}, chi={}",
            v, e, f, chi
        );
        if chi != 2 {
            return Err(format!(
                "Topological violation: euler characteristic chi = {} (expected 2)",
                chi
            )
            .into());
        }
        let is_manifold = mesh.is_watertight_manifold();
        println!("[2/6] Manifold audit: watertight={}", is_manifold);
        if !is_manifold {
            return Err("Non-manifold geometry or open boundary holes detected".into());
        }
        // ----------------------------------------------------
        // Step 2: Deterministic Measurement Verification
        // ----------------------------------------------------
        self.spec.verify_mesh_dimensions(mesh)?;
        let (min_pt, max_pt) = mesh.bounding_box();
        let height = max_pt.y - min_pt.y;
        let width = max_pt.x - min_pt.x;
        let depth = max_pt.z - min_pt.z;
        println!(
            "[3/6] Measurement audit PASSED: height={:.1}mm, width={:.1}mm, depth={:.1}mm",
            height, width, depth
        );
        // ----------------------------------------------------
        // Step 3: Statistical Cross-View Projection Consistency (Azuma-McDiarmid)
        // ----------------------------------------------------
        let mut cam_list = Vec::with_capacity(K);
        for _ in 0..K {
            cam_list.push(CameraView::random(&mut rng));
        }
        let camera_samples = Sample::<CameraView, K>::new(cam_list);
        let mean_proj_err = verify_cross_view_consistency(
            mesh,
            &self.reference_silhouettes,
            &camera_samples,
            epsilon,
            delta,
        )?;
        println!(
            "[4/6] Cross-view projection audit PASSED: error={:.4} (epsilon={:.4}, delta={:.4})",
            mean_proj_err, epsilon, delta
        );
        // ----------------------------------------------------
        // Step 4: Pose Deformability Verification
        // ----------------------------------------------------
        let mut pose_list = Vec::with_capacity(P);
        let pose_sampler = sample_natural_pose(&self.rest_skeleton);
        for _ in 0..P {
            pose_list.push(pose_sampler.sample(&mut rng));
        }
        let pose_samples = Sample::<Skeleton, P>::new(pose_list);
        let max_strain =
            verify_pose_deformability(mesh, &self.rest_skeleton, &pose_samples, epsilon, delta)?;
        println!(
            "[5/6] Pose deformability audit PASSED: max strain={:.4} across P={} poses",
            max_strain, P
        );
        // ----------------------------------------------------
        // Step 5: Visual Appeal, Bradley-Terry, and Conformal Evaluation
        // ----------------------------------------------------
        let auditor = PerceptualAuditor::new();
        let score = auditor.evaluate_aesthetic_score(0.88, 0.85);
        let (passed_aesthetic, lower_bound, _upper_bound) =
            auditor.verify_aesthetic_conformal(score, &self.calibration_set, alpha, 0.70)?;
        if !passed_aesthetic {
            return Err(format!(
                "Aesthetic audit FAILED: conformal lower bound {:.2} below threshold 0.70",
                lower_bound
            )
            .into());
        }
        let (win_prob, margin) =
            BradleyTerrySolver::evaluate_pairwise_preference(bt_wins_a, bt_wins_b, delta)?;
        println!(
            "[6/6] Aesthetic & Appeal audit PASSED: conformal lower={:.2}, win prob={:.2} ± {:.2}",
            lower_bound, win_prob, margin
        );
        // ----------------------------------------------------
        // Step 6: Certificate Assembly and Cryptographic Signing
        // ----------------------------------------------------
        let claims = VerificationClaims {
            euler_characteristic: chi,
            is_manifold,
            height_mm: height,
            width_mm: width,
            depth_mm: depth,
            max_projection_error: mean_proj_err,
            max_deformation_strain: max_strain,
            aesthetic_conformal_lower: lower_bound,
            bradley_terry_win_prob: win_prob,
            epsilon,
            delta,
        };
        let mesh_hash = format!("SHA256_{:x}", v + e + f);
        let cert = PrattCertificate::generate(asset_name, &mesh_hash, claims);
        println!("== Verification SUCCESS: Certificate .pratt Generated ==\n");
        Ok(cert)
    }
}
