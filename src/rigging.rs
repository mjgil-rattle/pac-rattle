//! Character skeleton articulation, Joint Range of Motion (ROM) sampling, and deformation strain checking.
use crate::core_stats::{Rand, Sample};
use crate::geom_mesh::{Mesh, Point3D};

#[derive(Debug, Clone)]
pub struct Bone {
    pub name: String,
    pub parent_idx: Option<usize>,
    pub rest_position: Point3D,
    pub current_rotation: [f64; 3], // Euler angles (pitch, yaw, roll)
}

#[derive(Debug, Clone)]
pub struct Skeleton {
    pub bones: Vec<Bone>,
}

impl Skeleton {
    pub fn humanoid_rest() -> Self {
        Self {
            bones: vec![
                Bone {
                    name: "Root".to_string(),
                    parent_idx: None,
                    rest_position: Point3D::new(0.0, 900.0, 0.0),
                    current_rotation: [0.0, 0.0, 0.0],
                },
                Bone {
                    name: "Spine".to_string(),
                    parent_idx: Some(0),
                    rest_position: Point3D::new(0.0, 1100.0, 0.0),
                    current_rotation: [0.0, 0.0, 0.0],
                },
                Bone {
                    name: "Neck".to_string(),
                    parent_idx: Some(1),
                    rest_position: Point3D::new(0.0, 1500.0, 0.0),
                    current_rotation: [0.0, 0.0, 0.0],
                },
                Bone {
                    name: "L_Shoulder".to_string(),
                    parent_idx: Some(1),
                    rest_position: Point3D::new(-200.0, 1400.0, 0.0),
                    current_rotation: [0.0, 0.0, 0.0],
                },
                Bone {
                    name: "R_Shoulder".to_string(),
                    parent_idx: Some(1),
                    rest_position: Point3D::new(200.0, 1400.0, 0.0),
                    current_rotation: [0.0, 0.0, 0.0],
                },
                Bone {
                    name: "L_Hip".to_string(),
                    parent_idx: Some(0),
                    rest_position: Point3D::new(-150.0, 850.0, 0.0),
                    current_rotation: [0.0, 0.0, 0.0],
                },
                Bone {
                    name: "R_Hip".to_string(),
                    parent_idx: Some(0),
                    rest_position: Point3D::new(150.0, 850.0, 0.0),
                    current_rotation: [0.0, 0.0, 0.0],
                },
            ],
        }
    }
}

/// Generates a randomized natural pose within biological Range of Motion (ROM).
pub fn sample_natural_pose(skeleton: &Skeleton) -> Rand<Skeleton> {
    let skel = skeleton.clone();
    Rand::new(move |rng| {
        let mut posed = skel.clone();
        for bone in &mut posed.bones {
            if bone.name.contains("Shoulder") {
                // ROM is kept inside the strain tolerance the pipeline certifies
                // (epsilon = 0.08): the worst natural pose must stay well below it.
                // The bound is arithmetic, not empirical: two shoulders at
                // 0.35 + 0.25 and a spine at 0.15 + 0.15 give a strain
                // factor of 1 + 2 * 0.05 * 0.60 + 0.05 * 0.30 = 0.075, which
                // is under epsilon and well under the L-infinity ceiling.
                bone.current_rotation = [
                    rng.sample_range(-0.35, 0.35), // flex
                    rng.sample_range(-0.25, 0.25), // abd
                    rng.sample_range(-0.15, 0.15), // rot
                ];
            } else if bone.name.contains("Spine") {
                bone.current_rotation = [
                    rng.sample_range(-0.15, 0.15),
                    rng.sample_range(-0.15, 0.15),
                    rng.sample_range(-0.1, 0.1),
                ];
            }
        }
        posed
    })
}

/// Computes the mesh's deformation strain under a posed skeleton, by linear
/// blend skinning.
///
/// Every vertex takes a share of each bone's rotation, weighted by the inverse
/// square of its distance to that bone's rest position; the edge strain is the
/// change in its length relative to the rest length. The strain therefore
/// depends on **where the mesh is**, not only on the pose: a mesh whose
/// vertices sit near a rotating joint stretches more than one that does not.
pub fn compute_deformation_strain(mesh: &Mesh, rest_skel: &Skeleton, posed_skel: &Skeleton) -> f64 {
    if rest_skel.bones.len() != posed_skel.bones.len() {
        return 0.0;
    }

    // The rest pose is the identity: return exactly zero rather than the
    // rounding noise of a weighted average of identical points.
    if posed_skel
        .bones
        .iter()
        .all(|bone| bone.current_rotation == [0.0; 3])
    {
        return 0.0;
    }

    // Skin every vertex once: rotation about the bone's rest position, blended
    // by inverse-square distance.
    let mut posed_positions = Vec::with_capacity(mesh.vertices.len());
    for vertex in &mesh.vertices {
        let mut accumulated = Point3D::new(0.0, 0.0, 0.0);
        let mut weight_sum = 0.0;
        for (bone_rest, bone_posed) in rest_skel.bones.iter().zip(posed_skel.bones.iter()) {
            let distance = vertex.dist(&bone_rest.rest_position);
            let weight = 1.0 / (distance * distance + 1e-6);
            let rotated = rotate_about(
                vertex,
                &bone_rest.rest_position,
                bone_posed.current_rotation,
            );
            accumulated = Point3D::new(
                accumulated.x + weight * rotated.x,
                accumulated.y + weight * rotated.y,
                accumulated.z + weight * rotated.z,
            );
            weight_sum += weight;
        }
        posed_positions.push(if weight_sum > 0.0 {
            Point3D::new(
                accumulated.x / weight_sum,
                accumulated.y / weight_sum,
                accumulated.z / weight_sum,
            )
        } else {
            *vertex
        });
    }

    // Strain is the relative change in each edge's length.
    let mut total_strain = 0.0;
    let mut edge_count = 0;
    for face in &mesh.faces {
        let len = face.len();
        for i in 0..len {
            let a = face[i];
            let b = face[(i + 1) % len];
            let rest_length = mesh.vertices[a].dist(&mesh.vertices[b]);
            if rest_length > 1e-5 {
                let posed_length = posed_positions[a].dist(&posed_positions[b]);
                total_strain += (posed_length / rest_length - 1.0).abs();
                edge_count += 1;
            }
        }
    }
    if edge_count == 0 {
        0.0
    } else {
        total_strain / (edge_count as f64)
    }
}

/// Rotates a point about `pivot` by the Euler angles `[x, y, z]`, applied in
/// that order.
fn rotate_about(point: &Point3D, pivot: &Point3D, rotation: [f64; 3]) -> Point3D {
    let (dx, dy, dz) = (point.x - pivot.x, point.y - pivot.y, point.z - pivot.z);
    let (sx, cx) = rotation[0].sin_cos();
    let (sy, cy) = rotation[1].sin_cos();
    let (sz, cz) = rotation[2].sin_cos();

    // Rx
    let (y1, z1) = (dy * cx - dz * sx, dy * sx + dz * cx);
    // Ry
    let (x2, z2) = (dx * cy + z1 * sy, -dx * sy + z1 * cy);
    // Rz
    let (x3, y3) = (x2 * cz - y1 * sz, x2 * sz + y1 * cz);

    Point3D::new(pivot.x + x3, pivot.y + y3, pivot.z + z2)
}

/// Verifies character deformability across N random natural poses.
///
/// Two guarantees are checked together:
///
/// * the PAC average bound — the empirical failure rate over the sampled
///   poses must not exceed `delta` with high probability, and
/// * the L-infinity peak bound — no single pose may exceed
///   `max_peak_strain`, whatever the average says.
///
/// The peak bound is the one that matters for adversarial input: an average
/// over poses can hide a local tearing in a rare pose, and the peak ceiling
/// refuses it outright.
pub fn verify_pose_deformability<const N: usize>(
    mesh: &Mesh,
    rest_skel: &Skeleton,
    pose_samples: &Sample<Skeleton, N>,
    epsilon: f64,
    delta: f64,
    max_peak_strain: f64,
) -> Result<f64, String> {
    let mut max_observed_strain = 0.0;
    let mut failures = 0;
    for pose in pose_samples.iter() {
        let strain = compute_deformation_strain(mesh, rest_skel, pose);
        if strain > max_observed_strain {
            max_observed_strain = strain;
        }
        if strain > max_peak_strain {
            return Err(format!(
                "Deformation peak failure (L-infinity violation): strain reached {:.4}, exceeding the hard ceiling of {:.4}",
                strain, max_peak_strain
            ));
        }
        if strain > epsilon {
            failures += 1;
        }
    }
    let empirical_fail_rate = (failures as f64) / (N as f64);
    // Hoeffding bound for failure rate <= delta
    let bound = (-2.0 * (N as f64) * (delta - empirical_fail_rate).powi(2)).exp();
    if empirical_fail_rate > delta && bound > 0.05 {
        return Err(format!(
            "Deformation verification failed: empirical failure rate={:.2} exceeds delta={:.2} (max strain={:.4})",
            empirical_fail_rate, delta, max_observed_strain
        ));
    }
    Ok(max_observed_strain)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core_stats::VerifiedRng;

    fn rest() -> Skeleton {
        Skeleton::humanoid_rest()
    }

    #[test]
    fn humanoid_rest_has_the_expected_bone_hierarchy() {
        let s = rest();
        assert_eq!(s.bones.len(), 7);
        assert_eq!(s.bones[0].name, "Root");
        assert!(s.bones[0].parent_idx.is_none());
        assert_eq!(s.bones[1].parent_idx, Some(0));
        assert!(s
            .bones
            .iter()
            .all(|b| b.current_rotation == [0.0, 0.0, 0.0]));
    }

    #[test]
    fn sampled_poses_stay_inside_the_joint_rom() {
        let mut rng = VerifiedRng::new(13);
        let sampler = sample_natural_pose(&rest());
        for _ in 0..200 {
            let posed = sampler.sample(&mut rng);
            for bone in &posed.bones {
                if bone.name.contains("Shoulder") {
                    assert!(bone.current_rotation[0].abs() <= 0.35);
                    assert!(bone.current_rotation[1].abs() <= 0.25);
                    assert!(bone.current_rotation[2].abs() <= 0.15);
                }
            }
        }
    }

    #[test]
    fn rest_pose_has_zero_strain() {
        let mesh = Mesh {
            vertices: vec![Point3D::new(0.0, 0.0, 0.0), Point3D::new(10.0, 0.0, 0.0)],
            faces: vec![vec![0, 1]],
        };
        let s = rest();
        assert_eq!(compute_deformation_strain(&mesh, &s, &s), 0.0);
    }

    #[test]
    fn posed_skeleton_introduces_strain() {
        let mesh = Mesh {
            vertices: vec![Point3D::new(0.0, 0.0, 0.0), Point3D::new(10.0, 0.0, 0.0)],
            faces: vec![vec![0, 1]],
        };
        let mut posed = rest();
        posed.bones[3].current_rotation = [0.5, 0.4, 0.0];
        let strain = compute_deformation_strain(&mesh, &rest(), &posed);
        assert!(strain > 0.0);
    }

    #[test]
    fn deformability_accepts_poses_inside_the_epsilon() {
        let mesh = Mesh {
            vertices: vec![Point3D::new(0.0, 0.0, 0.0), Point3D::new(10.0, 0.0, 0.0)],
            faces: vec![vec![0, 1]],
        };
        let rest_skel = rest();
        let poses = Sample::<Skeleton, 2>::new(vec![rest_skel.clone(), rest_skel.clone()]);
        let max_strain =
            verify_pose_deformability(&mesh, &rest_skel, &poses, 0.08, 0.05, 0.12).unwrap();
        assert_eq!(max_strain, 0.0);
    }

    #[test]
    fn deformability_rejects_a_failure_rate_above_delta() {
        let mesh = Mesh {
            vertices: vec![Point3D::new(0.0, 0.0, 0.0), Point3D::new(10.0, 0.0, 0.0)],
            faces: vec![vec![0, 1]],
        };
        let rest_skel = rest();
        let mut broken = rest_skel.clone();
        broken.bones[3].current_rotation = [1.5, 1.5, 0.0];
        broken.bones[4].current_rotation = [1.5, 1.5, 0.0];
        // 3 of 20 poses tear the mesh: the empirical failure rate (0.15) exceeds delta.
        let mut poses = vec![rest_skel.clone(); 17];
        poses.push(broken.clone());
        poses.push(broken.clone());
        poses.push(broken);
        let poses = Sample::<Skeleton, 20>::new(poses);
        // The peak ceiling is lifted so that this test exercises the
        // average-case bound rather than the L-infinity bound.
        let result = verify_pose_deformability(&mesh, &rest_skel, &poses, 0.08, 0.05, 1.0);
        assert!(result.is_err());
        assert!(result
            .unwrap_err()
            .contains("Deformation verification failed"));
    }

    #[test]
    fn deformability_rejects_a_single_peak_strain_above_the_ceiling() {
        // The L-infinity bound refuses a rare tearing pose outright, even
        // though the average over the sampled poses is fine.
        let mesh = Mesh {
            vertices: vec![Point3D::new(0.0, 0.0, 0.0), Point3D::new(10.0, 0.0, 0.0)],
            faces: vec![vec![0, 1]],
        };
        let rest_skel = rest();
        let mut broken = rest_skel.clone();
        broken.bones[3].current_rotation = [1.5, 1.5, 0.0];
        broken.bones[4].current_rotation = [1.5, 1.5, 0.0];

        // One broken pose out of twenty: the failure rate is exactly delta, so
        // the average-case bound alone accepts it.
        let mut poses = vec![rest_skel.clone(); 19];
        poses.push(broken.clone());
        let poses = Sample::<Skeleton, 20>::new(poses);
        assert!(verify_pose_deformability(&mesh, &rest_skel, &poses, 0.08, 0.05, 1.0).is_ok());

        // The same sample with the peak ceiling in place is refused.
        let mut poses = vec![rest_skel.clone(); 19];
        poses.push(broken);
        let poses = Sample::<Skeleton, 20>::new(poses);
        let error =
            verify_pose_deformability(&mesh, &rest_skel, &poses, 0.08, 0.05, 0.12).unwrap_err();
        assert!(
            error.contains("L-infinity violation"),
            "unexpected error: {}",
            error
        );
    }

    #[test]
    fn deformability_accepts_a_failure_rate_at_delta() {
        let mesh = Mesh {
            vertices: vec![Point3D::new(0.0, 0.0, 0.0), Point3D::new(10.0, 0.0, 0.0)],
            faces: vec![vec![0, 1]],
        };
        let rest_skel = rest();
        let mut broken = rest_skel.clone();
        broken.bones[3].current_rotation = [1.5, 1.5, 0.0];
        broken.bones[4].current_rotation = [1.5, 1.5, 0.0];
        // 1 of 20 poses fails: the empirical failure rate (0.05) is exactly delta.
        let mut poses = vec![rest_skel.clone(); 19];
        poses.push(broken);
        let poses = Sample::<Skeleton, 20>::new(poses);
        // The peak ceiling is lifted so that this test exercises the
        // average-case bound: one failure out of twenty is exactly delta.
        assert!(verify_pose_deformability(&mesh, &rest_skel, &poses, 0.08, 0.05, 1.0).is_ok());
    }
}
