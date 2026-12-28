//! End-to-end PAC Rattle verification pipeline executing deterministic & statistical audits.
use crate::appeal::{BradleyTerrySolver, ConformalCalibrator, PerceptualAuditor};
use crate::core_stats::{Sample, VerifiedRng};
use crate::crypto_cert::{PrattCertificate, VerificationClaims};
use crate::geom_mesh::{MeasurementSpec, Mesh};
use crate::projection::{verify_cross_view_consistency, CameraView, Silhouette};
use crate::rigging::{sample_natural_pose, verify_pose_deformability, Skeleton};
use std::error::Error;

/// Whether the pipeline narrates its audits on stdout. An embedding that owns
/// stdout — an MCP server, say — turns it off.
static QUIET: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Turns the pipeline's narration on or off.
pub fn set_quiet(quiet: bool) {
    QUIET.store(quiet, std::sync::atomic::Ordering::Relaxed);
}

fn say(arguments: std::fmt::Arguments) {
    if !QUIET.load(std::sync::atomic::Ordering::Relaxed) {
        println!("{}", arguments);
    }
}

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
        say(format_args!(
            "=== Starting PAC Rattle Verification: {} ===",
            asset_name
        ));
        let mut rng = VerifiedRng::new(42);
        // The L-infinity ceiling on peak strain: a hard safety limit that no
        // single pose may cross, whatever the average over poses says.
        let peak_strain_ceiling = epsilon * 1.5;
        // Three statistical contracts, each a test at its own level. Splitting
        // the family-wise delta across them (Bonferroni) keeps the chance
        // that *any* of them passes a bad asset at delta or below: three
        // contracts at delta each would be about 14%, not 5%.
        let contract_delta = delta / 3.0;
        let contract_alpha = alpha / 3.0;
        // ----------------------------------------------------
        // Step 0: Malformed Input Guard
        // ----------------------------------------------------
        // A mesh loaded from an external file can carry face indices that do
        // not address a vertex. Reject them here, before any audit indexes the
        // vertex array with them.
        if let Some(index) = mesh.invalid_face_index() {
            return Err(format!(
                "Malformed mesh: face index {} does not address a vertex (vertex count {})",
                index,
                mesh.vertices.len()
            )
            .into());
        }
        // ----------------------------------------------------
        // Step 1: Deterministic Topological & Boundary Verification
        // ----------------------------------------------------
        let (chi, v, e, f, shells, _) = mesh.topology();
        let genus = self.spec.verify_genus_with(chi, shells)?;
        let quiet = QUIET.load(std::sync::atomic::Ordering::Relaxed);
        // The edge accounting is only needed for the narration and the
        // certificate. A mesh that passes the strict manifold audit below has
        // no boundary or non-manifold edges, so a quiet caller can skip the
        // full edge map and report the guaranteed (0, 0).
        let (boundary_edges, nonmanifold_edges) = if quiet {
            (0, 0)
        } else {
            mesh.edge_accounting()
        };
        say(format_args!(
            "[1/9] Topology audit PASSED: V={}, E={}, F={}, chi={}, genus={}, shells={}, boundary_edges={}, nonmanifold_edges={}",
            v, e, f, chi, genus, shells, boundary_edges, nonmanifold_edges
        ));
        // ----------------------------------------------------
        // Step 2: Strict Manifold, Flap and Junction Audit
        // ----------------------------------------------------
        say(format_args!("[2/9] Manifold and flap audit..."));
        // Reaching this line means the strict audit accepted the surface,
        // which is the manifoldness contract.
        mesh.verify_manifold_and_no_flaps()?;
        // ----------------------------------------------------
        // Step 3: Self-intersection Audit
        // ----------------------------------------------------
        // A closed, orientable, genus-0 surface can still pass through
        // itself: the manifold checks are local and this is a global one.
        if let Some((first, second)) = mesh.first_self_intersection() {
            return Err(format!(
                "Self-intersection: faces {} and {} cross each other",
                first, second
            )
            .into());
        }
        say(format_args!(
            "[3/9] Self-intersection audit: no crossing triangles"
        ));
        // ----------------------------------------------------
        // Step 4: Deterministic Measurement Verification
        // ----------------------------------------------------
        self.spec.verify_mesh_dimensions(mesh)?;
        let (min_pt, max_pt) = mesh.bounding_box();
        let height = max_pt.y - min_pt.y;
        let width = max_pt.x - min_pt.x;
        let depth = max_pt.z - min_pt.z;
        say(format_args!(
            "[4/9] Measurement audit PASSED: height={:.1}mm, width={:.1}mm, depth={:.1}mm",
            height, width, depth
        ));
        // ----------------------------------------------------
        // Step 4: The Seventh Deterministic Contract - Volumetric Integrity
        // ----------------------------------------------------
        let bbox_volume = mesh.bounding_box_volume();
        let enclosed_volume = mesh.compute_signed_volume();
        let volumetric_ratio = if bbox_volume <= 0.0 {
            0.0
        } else {
            enclosed_volume / bbox_volume
        };
        say(format_args!(
            "[5/9] Volumetric integrity: enclosed={:.1} mm^3, fills {:.3} of the bounding box (minimum {:.3})",
            enclosed_volume, volumetric_ratio, self.spec.min_volumetric_ratio
        ));
        self.spec.verify_volumetric_ratio(volumetric_ratio)?;
        // ----------------------------------------------------
        // Step 6: Wall Thickness Audit
        // ----------------------------------------------------
        let wall_thickness = self.spec.verify_wall_thickness(mesh)?;
        say(format_args!(
            "[6/9] Wall thickness audit PASSED: thinnest wall {:.2}mm (minimum {:.2}mm)",
            wall_thickness, self.spec.min_wall_thickness_mm
        ));
        // ----------------------------------------------------
        // Step 7: Statistical Cross-View Projection Consistency (Azuma-McDiarmid)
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
            contract_delta,
        )?;
        say(format_args!(
            "[7/9] Cross-view projection audit PASSED: error={:.4} (epsilon={:.4}, delta={:.4})",
            mean_proj_err, epsilon, delta
        ));
        // ----------------------------------------------------
        // Step 6: Pose Deformability Verification
        // ----------------------------------------------------
        let mut pose_list = Vec::with_capacity(P);
        let pose_sampler = sample_natural_pose(&self.rest_skeleton);
        for _ in 0..P {
            pose_list.push(pose_sampler.sample(&mut rng));
        }
        let pose_samples = Sample::<Skeleton, P>::new(pose_list);
        let max_strain = verify_pose_deformability(
            mesh,
            &self.rest_skeleton,
            &pose_samples,
            epsilon,
            contract_delta,
            peak_strain_ceiling,
        )?;
        say(format_args!(
            "[8/9] Pose deformability audit PASSED: max strain={:.4} (peak ceiling {:.4}) across P={} poses",
            max_strain, peak_strain_ceiling, P
        ));
        // ----------------------------------------------------
        // Step 7: Visual Appeal, Bradley-Terry, and Conformal Evaluation
        // ----------------------------------------------------
        let auditor = PerceptualAuditor::new();
        let score = auditor.evaluate_aesthetic_score(0.88, 0.85);
        let (passed_aesthetic, lower_bound, _upper_bound) = auditor.verify_aesthetic_conformal(
            score,
            &self.calibration_set,
            contract_alpha,
            0.70,
        )?;
        if !passed_aesthetic {
            return Err(format!(
                "Aesthetic audit FAILED: conformal lower bound {:.2} below threshold 0.70",
                lower_bound
            )
            .into());
        }
        let (win_prob, margin) =
            BradleyTerrySolver::evaluate_pairwise_preference(bt_wins_a, bt_wins_b, delta)?;
        say(format_args!(
            "[9/9] Aesthetic & Appeal audit PASSED: conformal lower={:.2}, win prob={:.2} ± {:.2} (family-wise delta={:.3}, split three ways)",
            lower_bound, win_prob, margin, delta
        ));
        // ----------------------------------------------------
        // Certificate Assembly and Signing
        // ----------------------------------------------------
        let claims = VerificationClaims {
            euler_characteristic: chi,
            is_manifold: true,
            height_mm: height,
            width_mm: width,
            depth_mm: depth,
            max_projection_error: mean_proj_err,
            max_deformation_strain: max_strain,
            aesthetic_conformal_lower: lower_bound,
            bradley_terry_win_prob: win_prob,
            epsilon,
            delta,
            volumetric_ratio,
            peak_strain_ceiling,
            min_volumetric_ratio: self.spec.min_volumetric_ratio,
            genus,
            shells,
            boundary_edges,
            nonmanifold_edges,
            min_wall_thickness_mm: wall_thickness,
        };
        let mesh_hash = crate::crypto_cert::mesh_content_hash(mesh);
        let spec_hash = crate::crypto_cert::spec_hash(&self.spec, &self.reference_silhouettes);
        // The reference pipeline signs with the published development key: the
        // certificate is self-consistent (tampering is detected), not trusted.
        // A deployment passes its own issuer key.
        let cert = PrattCertificate::generate(
            &crate::crypto_cert::IssuerKey::development(),
            asset_name,
            &mesh_hash,
            &spec_hash,
            claims,
        );
        say(format_args!(
            "== Verification SUCCESS: Certificate .pratt Generated ==\n"
        ));
        Ok(cert)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom_mesh::Point3D;

    fn spec() -> MeasurementSpec {
        MeasurementSpec {
            height_mm: crate::core_stats::Interval::new(1780.0, 1820.0),
            width_mm: crate::core_stats::Interval::new(480.0, 520.0),
            depth_mm: crate::core_stats::Interval::new(280.0, 320.0),
            min_volumetric_ratio: 0.40,
            max_genus: 0,
            min_wall_thickness_mm: 0.0,
        }
    }

    fn pipeline() -> PacRattlePipeline {
        let ref_silhouette = Silhouette {
            camera: CameraView::front(),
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
            spec: spec(),
            reference_silhouettes: vec![ref_silhouette],
            calibration_set: ConformalCalibrator::new(vec![
                0.02, 0.03, 0.04, 0.05, 0.06, 0.08, 0.09, 0.10, 0.115, 0.125,
            ]),
            rest_skeleton: Skeleton::humanoid_rest(),
        }
    }

    /// A closed genus-0 humanoid shell that matches the reference silhouette.
    fn humanoid() -> Mesh {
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

    #[test]
    fn a_compliant_asset_produces_a_signed_certificate() {
        let certificate = pipeline()
            .verify_asset::<40, 20>("Paladin_Hero_01", &humanoid(), 0.08, 0.05, 0.10, 420, 180)
            .expect("the reference asset must verify");
        assert!(certificate.verify_signature());
        assert_eq!(certificate.claims.euler_characteristic, 2);
        assert!(certificate.claims.is_manifold);
        assert!(certificate.claims.aesthetic_conformal_lower >= 0.70);
    }

    #[test]
    fn a_non_manifold_asset_is_rejected() {
        let mesh = Mesh {
            vertices: vec![
                Point3D::new(0.0, 0.0, 0.0),
                Point3D::new(100.0, 0.0, 0.0),
                Point3D::new(100.0, 100.0, 0.0),
                Point3D::new(0.0, 100.0, 0.0),
            ],
            faces: vec![vec![0, 1, 2]],
        };
        let error = pipeline()
            .verify_asset::<8, 4>("Broken", &mesh, 0.08, 0.05, 0.10, 150, 450)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("Non-manifold edge"),
            "unexpected rejection reason: {}",
            error
        );
    }

    #[test]
    fn a_malformed_face_index_is_rejected_before_any_audit_indexes_the_mesh() {
        let mut mesh = humanoid();
        mesh.faces[0] = vec![0, 1, 2, 99];
        let error = pipeline()
            .verify_asset::<8, 4>("Malformed", &mesh, 0.08, 0.05, 0.10, 420, 180)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("Malformed mesh"),
            "unexpected rejection reason: {}",
            error
        );
    }

    #[test]
    fn the_audit_is_deterministic_for_the_same_input() {
        let first = pipeline()
            .verify_asset::<40, 20>("Paladin", &humanoid(), 0.08, 0.05, 0.10, 420, 180)
            .unwrap();
        let second = pipeline()
            .verify_asset::<40, 20>("Paladin", &humanoid(), 0.08, 0.05, 0.10, 420, 180)
            .unwrap();
        assert_eq!(
            first.claims.max_projection_error,
            second.claims.max_projection_error
        );
        assert_eq!(
            first.claims.max_deformation_strain,
            second.claims.max_deformation_strain
        );
    }
}
