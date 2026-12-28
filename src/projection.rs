//! Multi-view camera projection, silhouette consistency auditing, and Hausdorff statistical distance.
use crate::core_stats::{Sample, VerifiedRng};
use crate::fast_hash::FastMap;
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
        self.error_against_projected(&projected)
    }

    /// Average nearest-point distance between the reference outline and a set
    /// of already-projected mesh vertices.
    ///
    /// The nearest-point query is exact; a uniform grid skips the points that
    /// cannot beat the best distance found so far, so a mesh with hundreds of
    /// thousands of vertices does not turn the silhouette test into an
    /// all-pairs scan.
    fn error_against_projected(&self, projected: &[(f64, f64)]) -> f64 {
        if self.boundary_points.is_empty() {
            return 0.0;
        }
        if projected.is_empty() {
            return f64::MAX.sqrt();
        }
        let index = ProjectedIndex::new(projected);
        let mut total_err = 0.0;
        for &(bx, by) in &self.boundary_points {
            total_err += index.nearest_distance(bx, by);
        }
        total_err / (self.boundary_points.len() as f64)
    }
}

/// A uniform grid over projected vertices for exact nearest-neighbour queries.
struct ProjectedIndex<'a> {
    points: &'a [(f64, f64)],
    origin: (f64, f64),
    cell: f64,
    min_ix: i64,
    max_ix: i64,
    min_iy: i64,
    max_iy: i64,
    grid: FastMap<(i64, i64), Vec<usize>>,
}

impl<'a> ProjectedIndex<'a> {
    fn new(points: &'a [(f64, f64)]) -> Self {
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for &(x, y) in points {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        let extent = (max_x - min_x).max(max_y - min_y);
        let cells_per_axis = (points.len() as f64).sqrt().ceil().max(1.0);
        let cell = if extent > 0.0 {
            (extent / cells_per_axis).max(1e-12)
        } else {
            1.0
        };
        let mut grid: FastMap<(i64, i64), Vec<usize>> =
            FastMap::with_capacity_and_hasher(points.len(), Default::default());
        let mut min_ix = i64::MAX;
        let mut max_ix = i64::MIN;
        let mut min_iy = i64::MAX;
        let mut max_iy = i64::MIN;
        for (index, &(x, y)) in points.iter().enumerate() {
            let ix = ((x - min_x) / cell).floor() as i64;
            let iy = ((y - min_y) / cell).floor() as i64;
            min_ix = min_ix.min(ix);
            max_ix = max_ix.max(ix);
            min_iy = min_iy.min(iy);
            max_iy = max_iy.max(iy);
            grid.entry((ix, iy)).or_default().push(index);
        }
        Self {
            points,
            origin: (min_x, min_y),
            cell,
            min_ix,
            max_ix,
            min_iy,
            max_iy,
            grid,
        }
    }

    fn nearest_distance(&self, x: f64, y: f64) -> f64 {
        let cx = ((x - self.origin.0) / self.cell).floor() as i64;
        let cy = ((y - self.origin.1) / self.cell).floor() as i64;
        let max_ring = (self.max_ix - cx)
            .abs()
            .max((cx - self.min_ix).abs())
            .max((self.max_iy - cy).abs())
            .max((cy - self.min_iy).abs())
            + 1;
        let mut best_d2 = f64::MAX;
        let scan_cell = |ix: i64, iy: i64, best_d2: &mut f64| {
            if let Some(list) = self.grid.get(&(ix, iy)) {
                for &index in list {
                    let (px, py) = self.points[index];
                    let d2 = (x - px).powi(2) + (y - py).powi(2);
                    if d2 < *best_d2 {
                        *best_d2 = d2;
                    }
                }
            }
        };
        let mut ring: i64 = 0;
        loop {
            if ring == 0 {
                scan_cell(cx, cy, &mut best_d2);
            } else {
                for dx in -ring..=ring {
                    scan_cell(cx + dx, cy - ring, &mut best_d2);
                    if ring > 0 {
                        scan_cell(cx + dx, cy + ring, &mut best_d2);
                    }
                }
                for dy in (-ring + 1)..ring {
                    scan_cell(cx - ring, cy + dy, &mut best_d2);
                    scan_cell(cx + ring, cy + dy, &mut best_d2);
                }
            }
            // Any cell outside the scanned square is at least `ring * cell`
            // away, so a best hit within that radius cannot be beaten.
            if best_d2 <= (ring as f64 * self.cell).powi(2) || ring >= max_ring {
                return best_d2.sqrt();
            }
            ring += 1;
        }
    }
}

/// The convex outline of a set of projected points, as a reference silhouette.
///
/// A silhouette is the *outline* of a shape: the hull of its projection, not
/// every projected vertex. Using every vertex makes the projection audit
/// quadratic in the vertex count while describing the same outline.
pub fn convex_outline(camera: CameraView, projected: &[(f64, f64)]) -> Silhouette {
    let mut points: Vec<(f64, f64)> = projected.to_vec();
    points.sort_by(|a, b| {
        a.0.partial_cmp(&b.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
    });
    points.dedup();
    if points.len() <= 2 {
        return Silhouette {
            camera,
            boundary_points: points,
        };
    }
    let cross = |o: (f64, f64), a: (f64, f64), b: (f64, f64)| -> f64 {
        (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
    };
    let mut lower: Vec<(f64, f64)> = Vec::with_capacity(points.len());
    for &point in &points {
        while lower.len() >= 2
            && cross(lower[lower.len() - 2], lower[lower.len() - 1], point) <= 0.0
        {
            lower.pop();
        }
        lower.push(point);
    }
    let mut upper: Vec<(f64, f64)> = Vec::with_capacity(points.len());
    for &point in points.iter().rev() {
        while upper.len() >= 2
            && cross(upper[upper.len() - 2], upper[upper.len() - 1], point) <= 0.0
        {
            upper.pop();
        }
        upper.push(point);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    Silhouette {
        camera,
        boundary_points: lower,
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
    // Each reference outline's error is a property of the mesh and the
    // reference camera alone; compute it once per reference view rather than
    // once per sampled camera.
    let mut error_cache: Vec<Option<f64>> = vec![None; reference_views.len()];
    for cam in random_cameras.iter() {
        // The sampled camera picks which reference view applies: the one
        // whose camera looks in the closest direction. With a single
        // reference view this is that view; with several (front, side, top)
        // the sampled viewpoints decide which outline the mesh is held to.
        let mut chosen_index = 0usize;
        let mut best = f64::MAX;
        for (index, ref_sil) in reference_views.iter().enumerate() {
            let closeness = direction_closeness(&ref_sil.camera, cam);
            if closeness < best {
                best = closeness;
                chosen_index = index;
            }
        }
        let error = match error_cache[chosen_index] {
            Some(value) => value,
            None => {
                let value = reference_views[chosen_index].compute_projection_error(mesh);
                error_cache[chosen_index] = Some(value);
                value
            }
        };
        total_error += error;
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
    fn convex_outline_keeps_only_the_hull_corners() {
        let projected = [
            (0.0, 0.0),
            (1.0, 0.0),
            (1.0, 1.0),
            (0.0, 1.0),
            (0.5, 0.5),
            (0.25, 0.75),
        ];
        let silhouette = convex_outline(CameraView::front(), &projected);
        assert_eq!(silhouette.boundary_points.len(), 4);
        for corner in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            assert!(silhouette.boundary_points.contains(&corner));
        }
    }

    #[test]
    fn grid_nearest_distance_matches_the_brute_force_projection_error() {
        // A grid of vertices so the spatial index has multiple cells.
        let mut vertices = Vec::new();
        for x in 0..30 {
            for y in 0..30 {
                vertices.push(Point3D::new(x as f64, y as f64, 0.0));
            }
        }
        let mesh = Mesh {
            vertices,
            faces: vec![],
        };
        let boundary_points = vec![
            (0.0, 0.0),
            (29.0, 29.0),
            (15.5, 2.25),
            (-3.0, 40.0),
            (14.2, 13.7),
        ];
        let silhouette = Silhouette {
            camera: CameraView::front(),
            boundary_points: boundary_points.clone(),
        };
        let projected: Vec<(f64, f64)> = mesh
            .vertices
            .iter()
            .map(|v| silhouette.camera.project(v))
            .collect();
        let mut total = 0.0;
        for &(bx, by) in &boundary_points {
            let mut min_d2 = f64::MAX;
            for &(px, py) in &projected {
                let d2 = (bx - px).powi(2) + (by - py).powi(2);
                if d2 < min_d2 {
                    min_d2 = d2;
                }
            }
            total += min_d2.sqrt();
        }
        let expected = total / boundary_points.len() as f64;
        let actual = silhouette.compute_projection_error(&mesh);
        assert!(
            (actual - expected).abs() < 1e-12,
            "grid error {} != brute force {}",
            actual,
            expected
        );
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
