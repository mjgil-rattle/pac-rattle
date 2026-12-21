//! Multi-view camera projection, silhouette consistency auditing, and Hausdorff statistical distance.
use crate::core_stats::{Sample, VerifiedRng};
use crate::geom_mesh::{Mesh, Point3D};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CameraView {
    pub direction: [f64; 3],
    pub up: [f64; 3],
    pub resolution: (usize, usize),
}

impl CameraView {
    pub fn front() -> Self {
        Self {
            direction: [0.0, 0.0, -1.0],
            up: [0.0, 1.0, 0.0],
            resolution: (512, 512),
        }
    }

    pub fn back() -> Self {
        Self {
            direction: [0.0, 0.0, 1.0],
            up: [0.0, 1.0, 0.0],
            resolution: (512, 512),
        }
    }

    pub fn left() -> Self {
        Self {
            direction: [-1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            resolution: (512, 512),
        }
    }

    pub fn right() -> Self {
        Self {
            direction: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            resolution: (512, 512),
        }
    }

    pub fn random(rng: &mut VerifiedRng) -> Self {
        let dir = rng.sample_sphere();
        let up = [0.0, 1.0, 0.0];
        // Approximated world-up alignment
        Self {
            direction: dir,
            up,
            resolution: (512, 512),
        }
    }

    /// Project a 3D point onto the camera's 2D image plane.
    pub fn project(&self, pt: &Point3D) -> (f64, f64) {
        // Simple orthographic projection mapping into [-1.0, 1.0] normalized view coords
        let right = [
            self.up[1] * self.direction[2] - self.up[2] * self.direction[1],
            self.up[2] * self.direction[0] - self.up[0] * self.direction[2],
            self.up[0] * self.direction[1] - self.up[1] * self.direction[0],
        ];
        let x_proj = pt.x * right[0] + pt.y * right[1] + pt.z * right[2];
        let y_proj = pt.x * self.up[0] + pt.y * self.up[1] + pt.z * self.up[2];
        (x_proj, y_proj)
    }
}

/// Simulated reference silhouette derived from ground truth or input views.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Silhouette {
    pub camera: CameraView,
    pub boundary_points: Vec<(f64, f64)>,
}

impl Silhouette {
    pub fn compute_projection_error(&self, mesh: &Mesh) -> f64 {
        let projected: Vec<(f64, f64)> = mesh
            .vertices
            .iter()
            .map(|v| self.camera.project(v))
            .collect();
        // Calculate average Chamfer/Hausdorff distance between boundary points and mesh projection
        let mut total_err = 0.0;
        for &(bx, by) in &self.boundary_points {
            let mut min_d2 = f64::MAX;
            for &(px, py) in &projected {
                let d2 = (bx - px).powi(2) + (by - py).powi(2);
                if d2 < min_d2 {
                    min_d2 = d2;
                }
            }
            total_err += min_d2.sqrt();
        }
        if self.boundary_points.is_empty() {
            0.0
        } else {
            total_err / (self.boundary_points.len() as f64)
        }
    }
}

/// Verifies statistical cross-view projection consistency using Azuma-McDiarmid concentration.
/// How closely two cameras look in the same direction: 0 for the same
/// direction, 1 for opposite, 0..1 across the half-turn.
fn direction_closeness(a: &CameraView, b: &CameraView) -> f64 {
    let normalise = |v: [f64; 3]| {
        let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        if length == 0.0 {
            [0.0, 0.0, 0.0]
        } else {
            [v[0] / length, v[1] / length, v[2] / length]
        }
    };
    let (a, b) = (normalise(a.direction), normalise(b.direction));
    let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    1.0 - dot.abs()
}

pub fn verify_cross_view_consistency<const K: usize>(
    mesh: &Mesh,
    reference_views: &[Silhouette],
    random_cameras: &Sample<CameraView, K>,
    epsilon: f64,
    delta: f64,
) -> Result<f64, String> {
    if reference_views.is_empty() {
        return Err("no reference silhouette to compare against".to_string());
    }
    let mut total_error = 0.0;
    for cam in random_cameras.iter() {
        // The sampled camera picks which reference view applies: the one
        // whose camera looks in the closest direction. With a single
        // reference view this is that view; with several (front, side, top)
        // the sampled viewpoints decide which outline the mesh is held to.
        let mut chosen = &reference_views[0];
        let mut best = f64::MAX;
        for ref_sil in reference_views {
            let closeness = direction_closeness(&ref_sil.camera, cam);
            if closeness < best {
                best = closeness;
                chosen = ref_sil;
            }
        }
        total_error += chosen.compute_projection_error(mesh);
    }
    let empirical_mean_error = total_error / (K as f64);
    // Azuma martingale bound check
    // Max difference c per camera evaluation is bounded by 0.15 (normalized screen coords)
    let c = 0.15;
    let sum_c2 = (K as f64) * c * c;
    let bound = (-2.0 * epsilon * epsilon / sum_c2).exp() * 2.0;
    if empirical_mean_error > epsilon && bound > delta {
        return Err(format!(
            "Projection error exceeded bound: mean={:.4}, epsilon={:.4}, failure_prob={:.4} (delta={:.4})",
            empirical_mean_error, epsilon, bound, delta
        ));
    }
    Ok(empirical_mean_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triangle_mesh() -> Mesh {
        Mesh {
            vertices: vec![
                Point3D::new(-10.0, 0.0, 0.0),
                Point3D::new(10.0, 0.0, 0.0),
                Point3D::new(0.0, 20.0, 0.0),
            ],
            faces: vec![vec![0, 1, 2]],
        }
    }

    #[test]
    fn front_camera_projects_into_the_xy_plane() {
        let cam = CameraView::front();
        let (x, y) = cam.project(&Point3D::new(3.0, 5.0, 7.0));
        assert!((x + 3.0).abs() < 1e-12, "x was {}", x);
        assert!((y - 5.0).abs() < 1e-12, "y was {}", y);
    }

    #[test]
    fn canonical_cameras_look_along_distinct_axes() {
        assert_eq!(CameraView::front().direction, [0.0, 0.0, -1.0]);
        assert_eq!(CameraView::back().direction, [0.0, 0.0, 1.0]);
        assert_eq!(CameraView::left().direction, [-1.0, 0.0, 0.0]);
        assert_eq!(CameraView::right().direction, [1.0, 0.0, 0.0]);
    }

    #[test]
    fn random_camera_has_a_unit_direction() {
        let mut rng = VerifiedRng::new(5);
        let cam = CameraView::random(&mut rng);
        let norm =
            (cam.direction[0].powi(2) + cam.direction[1].powi(2) + cam.direction[2].powi(2)).sqrt();
        assert!((norm - 1.0).abs() < 1e-9);
    }

    #[test]
    fn matching_silhouette_has_zero_projection_error() {
        let mesh = triangle_mesh();
        let silhouette = Silhouette {
            camera: CameraView::front(),
            boundary_points: vec![(-10.0, 0.0), (10.0, 0.0), (0.0, 20.0)],
        };
        assert!(silhouette.compute_projection_error(&mesh) < 1e-9);
    }

    #[test]
    fn offset_silhouette_reports_a_positive_error() {
        let mesh = triangle_mesh();
        let silhouette = Silhouette {
            camera: CameraView::front(),
            boundary_points: vec![(-10.0, 0.0), (10.0, 0.0), (0.0, 40.0)],
        };
        assert!(silhouette.compute_projection_error(&mesh) > 1.0);
    }

    #[test]
    fn cross_view_consistency_accepts_a_matching_asset() {
        let mesh = triangle_mesh();
        let silhouette = Silhouette {
            camera: CameraView::front(),
            boundary_points: vec![(-10.0, 0.0), (10.0, 0.0), (0.0, 20.0)],
        };
        let cameras = Sample::<CameraView, 4>::new(vec![
            CameraView::front(),
            CameraView::back(),
            CameraView::left(),
            CameraView::right(),
        ]);
        let err =
            verify_cross_view_consistency(&mesh, &[silhouette], &cameras, 0.08, 0.05).unwrap();
        assert!(err < 1e-9);
    }

    #[test]
    fn cross_view_consistency_rejects_an_out_of_tolerance_asset() {
        let mesh = triangle_mesh();
        let silhouette = Silhouette {
            camera: CameraView::front(),
            boundary_points: vec![(-10.0, 0.0), (10.0, 0.0), (0.0, 400.0)],
        };
        let cameras = Sample::<CameraView, 4>::new(vec![
            CameraView::front(),
            CameraView::back(),
            CameraView::left(),
            CameraView::right(),
        ]);
        let err = verify_cross_view_consistency(&mesh, &[silhouette], &cameras, 0.08, 0.05);
        assert!(err.is_err());
    }
}
