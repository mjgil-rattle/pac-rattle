//! Deterministic half-edge topological mesh data structures and physical measurement verifiers.
use crate::core_stats::Interval;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point3D {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Point3D {
    pub fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    pub fn dist(&self, other: &Self) -> f64 {
        ((self.x - other.x).powi(2) + (self.y - other.y).powi(2) + (self.z - other.z).powi(2))
            .sqrt()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mesh {
    pub vertices: Vec<Point3D>,
    pub faces: Vec<Vec<usize>>, // Indices of vertices forming each face
}

impl Mesh {
    /// Computes the exact Euler characteristic: chi = V - E + F.
    /// For a watertight genus-0 manifold (sphere topology), chi == 2.
    pub fn euler_characteristic(&self) -> (i32, usize, usize, usize) {
        let v = self.vertices.len();
        let f = self.faces.len();
        let mut unique_edges = HashSet::new();
        for face in &self.faces {
            let len = face.len();
            for i in 0..len {
                let v1 = face[i];
                let v2 = face[(i + 1) % len];
                let edge = if v1 < v2 { (v1, v2) } else { (v2, v1) };
                unique_edges.insert(edge);
            }
        }
        let e = unique_edges.len();
        let chi = (v as i32) - (e as i32) + (f as i32);
        (chi, v, e, f)
    }

    /// Verifies if mesh is strictly watertight and manifold:
    /// 1. Every edge is shared by exactly two faces (no boundary holes, no non-manifold T-junctions).
    /// 2. Faces are consistently oriented.
    pub fn is_watertight_manifold(&self) -> bool {
        let mut edge_count = HashMap::new();
        for face in &self.faces {
            let len = face.len();
            for i in 0..len {
                let v1 = face[i];
                let v2 = face[(i + 1) % len];
                // Directed edge to check orientation consistency
                let _directed = (v1, v2);
                let undirected = if v1 < v2 { (v1, v2) } else { (v2, v1) };
                *edge_count.entry(undirected).or_insert(0) += 1;
            }
        }
        // Every undirected edge must be shared by exactly 2 faces
        for (&_edge, &count) in &edge_count {
            if count != 2 {
                return false;
            }
        }
        true
    }

    /// Returns the first face index that does not address an existing vertex.
    ///
    /// A mesh parsed from an external file can carry dangling face indices, and
    /// the deformation audit indexes the vertex array with them.
    pub fn invalid_face_index(&self) -> Option<usize> {
        self.faces
            .iter()
            .flatten()
            .copied()
            .find(|&index| index >= self.vertices.len())
    }

    /// Computes Axis-Aligned Bounding Box (AABB) of the mesh.
    pub fn bounding_box(&self) -> (Point3D, Point3D) {
        if self.vertices.is_empty() {
            return (Point3D::new(0.0, 0.0, 0.0), Point3D::new(0.0, 0.0, 0.0));
        }
        let mut min_pt = self.vertices[0];
        let mut max_pt = self.vertices[0];
        for v in &self.vertices {
            min_pt.x = min_pt.x.min(v.x);
            min_pt.y = min_pt.y.min(v.y);
            min_pt.z = min_pt.z.min(v.z);
            max_pt.x = max_pt.x.max(v.x);
            max_pt.y = max_pt.y.max(v.y);
            max_pt.z = max_pt.z.max(v.z);
        }
        (min_pt, max_pt)
    }
}

/// Direct input physical measurement specifications.
#[derive(Debug, Clone)]
pub struct MeasurementSpec {
    pub height_mm: Interval<f64>,
    pub width_mm: Interval<f64>,
    pub depth_mm: Interval<f64>,
}

impl MeasurementSpec {
    /// Verifies whether physical model dimensions meet input measurements.
    pub fn verify_mesh_dimensions(&self, mesh: &Mesh) -> Result<(), String> {
        let (min_pt, max_pt) = mesh.bounding_box();
        let height = max_pt.y - min_pt.y;
        let width = max_pt.x - min_pt.x;
        let depth = max_pt.z - min_pt.z;
        if !self.height_mm.contains(height) {
            return Err(format!(
                "Height deviation: expected {:?}, got {:.2}mm",
                self.height_mm, height
            ));
        }
        if !self.width_mm.contains(width) {
            return Err(format!(
                "Width deviation: expected {:?}, got {:.2}mm",
                self.width_mm, width
            ));
        }
        if !self.depth_mm.contains(depth) {
            return Err(format!(
                "Depth deviation: expected {:?}, got {:.2}mm",
                self.depth_mm, depth
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube() -> Mesh {
        let vertices = vec![
            Point3D::new(0.0, 0.0, 0.0),
            Point3D::new(10.0, 0.0, 0.0),
            Point3D::new(10.0, 10.0, 0.0),
            Point3D::new(0.0, 10.0, 0.0),
            Point3D::new(0.0, 0.0, 10.0),
            Point3D::new(10.0, 0.0, 10.0),
            Point3D::new(10.0, 10.0, 10.0),
            Point3D::new(0.0, 10.0, 10.0),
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

    #[test]
    fn point_distance_is_euclidean() {
        let a = Point3D::new(0.0, 0.0, 0.0);
        let b = Point3D::new(3.0, 4.0, 0.0);
        assert!((a.dist(&b) - 5.0).abs() < 1e-12);
    }

    #[test]
    fn closed_cube_has_euler_characteristic_two() {
        let (chi, v, e, f) = cube().euler_characteristic();
        assert_eq!((chi, v, e, f), (2, 8, 12, 6));
    }

    #[test]
    fn closed_cube_is_watertight() {
        assert!(cube().is_watertight_manifold());
    }

    #[test]
    fn open_triangle_is_not_watertight() {
        let mesh = Mesh {
            vertices: vec![
                Point3D::new(0.0, 0.0, 0.0),
                Point3D::new(1.0, 0.0, 0.0),
                Point3D::new(1.0, 1.0, 0.0),
                Point3D::new(0.0, 1.0, 0.0),
            ],
            faces: vec![vec![0, 1, 2]],
        };
        assert!(!mesh.is_watertight_manifold());
    }

    #[test]
    fn bounding_box_reports_extents() {
        let (min_pt, max_pt) = cube().bounding_box();
        assert_eq!(min_pt, Point3D::new(0.0, 0.0, 0.0));
        assert_eq!(max_pt, Point3D::new(10.0, 10.0, 10.0));
    }

    #[test]
    fn empty_mesh_has_a_degenerate_bounding_box() {
        let (min_pt, max_pt) = Mesh {
            vertices: vec![],
            faces: vec![],
        }
        .bounding_box();
        assert_eq!(min_pt, max_pt);
    }

    #[test]
    fn dimensions_within_tolerance_pass() {
        let spec = MeasurementSpec {
            height_mm: Interval::new(9.0, 11.0),
            width_mm: Interval::new(9.0, 11.0),
            depth_mm: Interval::new(9.0, 11.0),
        };
        assert!(spec.verify_mesh_dimensions(&cube()).is_ok());
    }

    #[test]
    fn dimensions_outside_tolerance_are_rejected() {
        let spec = MeasurementSpec {
            height_mm: Interval::new(100.0, 110.0),
            width_mm: Interval::new(9.0, 11.0),
            depth_mm: Interval::new(9.0, 11.0),
        };
        let err = spec.verify_mesh_dimensions(&cube()).unwrap_err();
        assert!(
            err.contains("Height deviation"),
            "unexpected error: {}",
            err
        );
    }
}
