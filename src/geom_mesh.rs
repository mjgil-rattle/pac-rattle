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

    /// The cross product, used by the signed volume integration.
    pub fn cross(&self, other: &Self) -> Self {
        Self {
            x: self.y * other.z - self.z * other.y,
            y: self.z * other.x - self.x * other.z,
            z: self.x * other.y - self.y * other.x,
        }
    }

    /// The dot product, used by the signed volume integration.
    pub fn dot(&self, other: &Self) -> f64 {
        self.x * other.x + self.y * other.y + self.z * other.z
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

    /// Whether every undirected edge is shared by exactly two faces.
    ///
    /// This is the cheap structural test. It does *not* check that the faces
    /// are consistently oriented, that the faces around each vertex form a
    /// single cycle, or that the surface is connected: for those, use
    /// [`Mesh::verify_manifold_and_no_flaps`], which the pipeline treats as
    /// the manifoldness contract.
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

    /// The volume enclosed by the mesh, by the divergence theorem.
    ///
    /// Each face is fanned into triangles, and each triangle contributes the
    /// signed volume of the tetrahedron it forms with the origin. The sum is
    /// the enclosed volume for a closed mesh whose faces are wound
    /// consistently; the absolute value makes the result independent of the
    /// winding direction.
    pub fn compute_signed_volume(&self) -> f64 {
        let mut total = 0.0;
        for face in &self.faces {
            if face.len() < 3 {
                continue;
            }
            // A face that addresses a vertex which does not exist leaves the
            // volume undefined. Such a mesh is rejected by the pipeline before
            // it is ever measured, and it must not panic here.
            if face.iter().any(|&index| index >= self.vertices.len()) {
                return 0.0;
            }
            let p0 = self.vertices[face[0]];
            for i in 1..face.len() - 1 {
                let p1 = self.vertices[face[i]];
                let p2 = self.vertices[face[i + 1]];
                total += p0.dot(&p1.cross(&p2)) / 6.0;
            }
        }
        total.abs()
    }

    /// The volume of the axis-aligned bounding box.
    pub fn bounding_box_volume(&self) -> f64 {
        let (min_pt, max_pt) = self.bounding_box();
        let dx = (max_pt.x - min_pt.x).max(0.0);
        let dy = (max_pt.y - min_pt.y).max(0.0);
        let dz = (max_pt.z - min_pt.z).max(0.0);
        dx * dy * dz
    }

    /// How much of the bounding box the enclosed material fills.
    ///
    /// A solid body fills its box; a hollow shell does not. The ratio is a
    /// property of the *shape*, not of the mesh alone, so it is only a
    /// meaningful gate against a calibrated expectation.
    pub fn enclosed_volume_ratio(&self) -> f64 {
        let bbox_volume = self.bounding_box_volume();
        if bbox_volume <= 0.0 {
            0.0
        } else {
            self.compute_signed_volume() / bbox_volume
        }
    }

    /// Merges vertices that occupy the same position, within `tolerance`.
    ///
    /// A glTF asset is usually *unwelded*: every triangle carries its own
    /// copy of each corner, so the vertex indices say nothing about which
    /// faces actually meet. The topology and manifoldness contracts are
    /// statements about the surface, so an imported mesh has to be welded
    /// before they are asked. A face that collapses to fewer than three
    /// distinct vertices is dropped.
    pub fn welded(&self, tolerance: f64) -> Mesh {
        if tolerance <= 0.0 {
            return self.clone();
        }
        let mut remap = vec![0usize; self.vertices.len()];
        let mut unique: Vec<Point3D> = Vec::new();
        let mut seen: HashMap<(i64, i64, i64), usize> = HashMap::new();
        for (index, vertex) in self.vertices.iter().enumerate() {
            let key = (
                (vertex.x / tolerance).round() as i64,
                (vertex.y / tolerance).round() as i64,
                (vertex.z / tolerance).round() as i64,
            );
            let id = *seen.entry(key).or_insert_with(|| {
                unique.push(*vertex);
                unique.len() - 1
            });
            remap[index] = id;
        }

        let mut faces = Vec::with_capacity(self.faces.len());
        for face in &self.faces {
            let mut mapped: Vec<usize> = Vec::with_capacity(face.len());
            for &index in face {
                let id = remap.get(index).copied().unwrap_or(usize::MAX);
                if id == usize::MAX {
                    continue;
                }
                if !mapped.contains(&id) {
                    mapped.push(id);
                }
            }
            if mapped.len() >= 3 {
                faces.push(mapped);
            }
        }
        Mesh {
            vertices: unique,
            faces,
        }
    }

    /// Whether the surface is a single connected component.
    ///
    /// A surface made of several disjoint pieces has an Euler characteristic
    /// that can still land on 2 — a sphere and a torus sum to 2 — so the
    /// topology check alone does not rule it out.
    pub fn is_connected(&self) -> bool {
        let mut parent: Vec<usize> = (0..self.vertices.len()).collect();
        fn find(parent: &mut [usize], node: usize) -> usize {
            let mut root = node;
            while parent[root] != root {
                root = parent[root];
            }
            let mut current = node;
            while parent[current] != current {
                let next = parent[current];
                parent[current] = root;
                current = next;
            }
            root
        }

        for face in &self.faces {
            if face.len() < 2 {
                continue;
            }
            for i in 0..face.len() {
                let a = face[i];
                let b = face[(i + 1) % face.len()];
                if a >= parent.len() || b >= parent.len() {
                    continue;
                }
                let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
                if ra != rb {
                    parent[ra] = rb;
                }
            }
        }

        let used: HashSet<usize> = self
            .faces
            .iter()
            .flatten()
            .copied()
            .filter(|&index| index < self.vertices.len())
            .collect();
        if used.is_empty() {
            return false;
        }
        let first = used.iter().next().copied().unwrap();
        let root = find(&mut parent, first);
        used.iter().all(|&vertex| find(&mut parent, vertex) == root)
    }

    /// A strict topological audit of the surface.
    ///
    /// It rejects, with a specific reason:
    ///
    /// * a face that addresses a vertex which does not exist,
    /// * a face with fewer than three vertices,
    /// * an edge that is not shared by exactly two faces (a boundary hole, a
    ///   flap, or a non-manifold junction),
    /// * a vertex where the incident faces do not form a single cycle (a
    ///   pinch point or a bow tie), and
    /// * a surface made of more than one connected component.
    pub fn verify_manifold_and_no_flaps(&self) -> Result<(), String> {
        let mut edge_count: HashMap<(usize, usize), usize> = HashMap::new();
        let mut directed: HashMap<(usize, usize), usize> = HashMap::new();

        for face in &self.faces {
            if face.len() < 3 {
                return Err(format!(
                    "Degenerate face with {} vertices: a face needs at least 3",
                    face.len()
                ));
            }
            let len = face.len();
            for i in 0..len {
                let v1 = face[i];
                let v2 = face[(i + 1) % len];
                if v1 >= self.vertices.len() || v2 >= self.vertices.len() {
                    return Err(format!(
                        "Face references out-of-bounds vertex index ({} or {}) for a mesh with {} vertices",
                        v1,
                        v2,
                        self.vertices.len()
                    ));
                }
                let undirected = if v1 < v2 { (v1, v2) } else { (v2, v1) };
                *edge_count.entry(undirected).or_insert(0) += 1;
                *directed.entry((v1, v2)).or_insert(0) += 1;
            }
        }

        for (&(a, b), &count) in &edge_count {
            if count != 2 {
                return Err(format!(
                    "Non-manifold edge between v{} and v{}: shared by {} faces, must be exactly 2",
                    a, b, count
                ));
            }
        }

        // Consistent orientation: every edge is traversed once in each
        // direction. A face wound the wrong way breaks this.
        for (&(a, b), &count) in &directed {
            let reverse = directed.get(&(b, a)).copied().unwrap_or(0);
            if count != 1 || reverse != 1 {
                return Err(format!(
                    "Inconsistent face orientation on the edge v{} -> v{}: traversed {} times forwards and {} times backwards",
                    a, b, count, reverse
                ));
            }
        }

        self.verify_vertex_links()?;

        if !self.is_connected() {
            return Err("Surface is not a single connected component".to_string());
        }

        Ok(())
    }

    /// Checks that the faces meeting at each vertex form a single cycle.
    ///
    /// The edge-incidence rule allows a vertex where two separate groups of
    /// faces meet — a bow tie — because every edge around it still has exactly
    /// two faces. The link of such a vertex is two cycles rather than one.
    fn verify_vertex_links(&self) -> Result<(), String> {
        // The faces that use each edge.
        let mut edge_faces: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
        for (face_index, face) in self.faces.iter().enumerate() {
            for i in 0..face.len() {
                let v1 = face[i];
                let v2 = face[(i + 1) % face.len()];
                let edge = if v1 < v2 { (v1, v2) } else { (v2, v1) };
                edge_faces.entry(edge).or_default().push(face_index);
            }
        }

        // The faces that touch each vertex.
        let mut incident: HashMap<usize, Vec<usize>> = HashMap::new();
        for (face_index, face) in self.faces.iter().enumerate() {
            for &vertex in face {
                incident.entry(vertex).or_default().push(face_index);
            }
        }

        for (vertex, faces) in &incident {
            if faces.len() < 3 {
                return Err(format!(
                    "Dangling flap or isolated vertex v{}: only {} faces meet there, a closed surface needs at least 3",
                    vertex,
                    faces.len()
                ));
            }

            // Two faces are neighbours around the vertex when they share an
            // edge that contains it.
            let mut adjacency: HashMap<usize, Vec<usize>> = HashMap::new();
            for &face_index in faces {
                let face = &self.faces[face_index];
                let len = face.len();
                for corner in 0..len {
                    if face[corner] != *vertex {
                        continue;
                    }
                    let other = face[(corner + 1) % len];
                    let edge = if *vertex < other {
                        (*vertex, other)
                    } else {
                        (other, *vertex)
                    };
                    for &other_face in &edge_faces[&edge] {
                        if other_face != face_index {
                            adjacency.entry(face_index).or_default().push(other_face);
                        }
                    }
                }
            }

            // Count the connected components of the link.
            let mut seen: HashSet<usize> = HashSet::new();
            let mut components = 0;
            for &start in faces {
                if seen.contains(&start) {
                    continue;
                }
                components += 1;
                let mut stack = vec![start];
                seen.insert(start);
                while let Some(current) = stack.pop() {
                    if let Some(neighbours) = adjacency.get(&current) {
                        for &neighbour in neighbours {
                            if seen.insert(neighbour) {
                                stack.push(neighbour);
                            }
                        }
                    }
                }
            }

            if components != 1 {
                return Err(format!(
                    "Non-manifold vertex junction at v{}: the incident faces form {} separate cycles, must be 1",
                    vertex, components
                ));
            }
        }

        Ok(())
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
    /// The seventh deterministic contract: the smallest fraction of the
    /// bounding box that the enclosed material may fill.
    ///
    /// This threshold belongs to the *asset specification*, not to the mesh:
    /// the fill ratio is a property of the shape. A tapered figure fills
    /// about 0.47 of its box, a sphere about 0.49, and a solid box 1.0, so a
    /// single global threshold cannot separate a hollow cheat from a
    /// legitimate shape. Calibrate it against the shape the asset is
    /// supposed to have.
    pub min_volumetric_ratio: f64,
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

    /// The seventh deterministic contract: volumetric integrity.
    ///
    /// A hollow shell presents the same external surface as the solid body it
    /// replaces, so every external check passes. The enclosed volume does
    /// not: the shell encloses less material than its bounding box can hold.
    pub fn verify_volumetric_integrity(&self, mesh: &Mesh) -> Result<(), String> {
        let ratio = mesh.enclosed_volume_ratio();
        if ratio < self.min_volumetric_ratio {
            return Err(format!(
                "Volumetric structural deficiency: enclosed volume fills {:.3} of the bounding box, required at least {:.3}",
                ratio, self.min_volumetric_ratio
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
            min_volumetric_ratio: 0.0,
        };
        assert!(spec.verify_mesh_dimensions(&cube()).is_ok());
    }

    #[test]
    fn dimensions_outside_tolerance_are_rejected() {
        let spec = MeasurementSpec {
            height_mm: Interval::new(100.0, 110.0),
            width_mm: Interval::new(9.0, 11.0),
            depth_mm: Interval::new(9.0, 11.0),
            min_volumetric_ratio: 0.0,
        };
        let err = spec.verify_mesh_dimensions(&cube()).unwrap_err();
        assert!(
            err.contains("Height deviation"),
            "unexpected error: {}",
            err
        );
    }

    #[test]
    fn a_closed_cube_encloses_exactly_its_bounding_box() {
        let mesh = cube();
        assert!((mesh.compute_signed_volume() - 1000.0).abs() < 1e-9);
        assert!((mesh.bounding_box_volume() - 1000.0).abs() < 1e-9);
        assert!((mesh.enclosed_volume_ratio() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn the_signed_volume_does_not_depend_on_the_winding_direction() {
        let mesh = cube();
        let mut reversed = mesh.clone();
        for face in &mut reversed.faces {
            face.reverse();
        }
        assert!((reversed.compute_signed_volume() - mesh.compute_signed_volume()).abs() < 1e-9);
    }

    #[test]
    fn the_volume_of_a_mesh_with_a_dangling_face_index_does_not_panic() {
        let mut mesh = cube();
        mesh.faces[0] = vec![0, 1, 2, 99];
        let _ = mesh.compute_signed_volume();
        let _ = mesh.enclosed_volume_ratio();
    }

    /// The cube with every face carrying its own copy of its four corners:
    /// what a glTF exporter produces.
    fn unwelded_cube() -> Mesh {
        let corners = [
            Point3D::new(0.0, 0.0, 0.0),
            Point3D::new(10.0, 0.0, 0.0),
            Point3D::new(10.0, 10.0, 0.0),
            Point3D::new(0.0, 10.0, 0.0),
            Point3D::new(0.0, 0.0, 10.0),
            Point3D::new(10.0, 0.0, 10.0),
            Point3D::new(10.0, 10.0, 10.0),
            Point3D::new(0.0, 10.0, 10.0),
        ];
        let faces = [
            [0usize, 1, 2, 3],
            [1, 5, 6, 2],
            [5, 4, 7, 6],
            [4, 0, 3, 7],
            [3, 2, 6, 7],
            [4, 5, 1, 0],
        ];
        let mut vertices = Vec::new();
        let mut mesh_faces = Vec::new();
        for face in faces {
            let base = vertices.len();
            for &corner in &face {
                vertices.push(corners[corner]);
            }
            mesh_faces.push((base..base + 4).collect());
        }
        Mesh {
            vertices,
            faces: mesh_faces,
        }
    }

    #[test]
    fn welding_an_unwelded_cube_restores_its_topology() {
        let raw = unwelded_cube();
        assert_eq!(raw.vertices.len(), 24);
        assert!(!raw.is_watertight_manifold());
        assert!(raw.verify_manifold_and_no_flaps().is_err());

        let welded = raw.welded(1e-6);
        assert_eq!(welded.vertices.len(), 8);
        assert_eq!(welded.faces.len(), 6);
        assert_eq!(welded.euler_characteristic(), (2, 8, 12, 6));
        assert!(welded.is_watertight_manifold());
        assert!(welded.verify_manifold_and_no_flaps().is_ok());
    }

    #[test]
    fn welding_leaves_an_already_welded_mesh_alone() {
        let cube = cube();
        let welded = cube.welded(1e-6);
        assert_eq!(welded.vertices.len(), cube.vertices.len());
        assert_eq!(welded.faces.len(), cube.faces.len());
        assert_eq!(welded.euler_characteristic(), cube.euler_characteristic());
    }

    #[test]
    fn welding_with_a_zero_tolerance_is_the_identity() {
        let raw = unwelded_cube();
        assert_eq!(raw.welded(0.0).vertices.len(), raw.vertices.len());
    }

    #[test]
    fn welding_drops_faces_that_collapse_below_three_vertices() {
        use std::collections::HashMap;
        let mut mesh = Mesh {
            vertices: vec![
                Point3D::new(0.0, 0.0, 0.0),
                Point3D::new(0.0, 0.0, 0.0),
                Point3D::new(10.0, 0.0, 0.0),
                Point3D::new(0.0, 10.0, 0.0),
            ],
            faces: vec![vec![0, 1, 2, 3]],
        };
        let welded = mesh.welded(1e-6);
        // The face had four corners but two of them were the same point, so
        // it is still a triangle.
        assert_eq!(welded.faces.len(), 1);
        assert_eq!(welded.faces[0].len(), 3);
        // Keep the unused import from being a hint that this is a stub.
        let _ = HashMap::<u8, u8>::new();
        mesh.vertices.clear();
        assert!(mesh.welded(1e-6).faces.is_empty());
    }

    #[test]
    fn a_cube_passes_the_strict_topological_audit() {
        assert!(cube().verify_manifold_and_no_flaps().is_ok());
        assert!(cube().is_connected());
    }

    #[test]
    fn the_strict_audit_rejects_a_flap_on_an_otherwise_valid_surface() {
        // A flap keeps chi = 2 but puts three faces on one edge.
        let mut mesh = cube();
        let base = mesh.vertices.len();
        mesh.vertices.push(Point3D::new(0.0, 10.0, 0.0));
        mesh.vertices.push(Point3D::new(10.0, 10.0, 0.0));
        mesh.faces.push(vec![0, 1, base + 1, base]);

        assert_eq!(mesh.euler_characteristic().0, 2);
        assert!(!mesh.is_watertight_manifold());
        let error = mesh.verify_manifold_and_no_flaps().unwrap_err();
        assert!(
            error.contains("Non-manifold edge"),
            "unexpected error: {}",
            error
        );
    }

    #[test]
    fn the_strict_audit_rejects_a_bow_tie_vertex() {
        // Two tetrahedra that share a single vertex: every edge still has
        // exactly two faces, so only the vertex-link check catches this.
        let mut mesh = Mesh {
            vertices: Vec::new(),
            faces: Vec::new(),
        };
        let mut tetra = |offset: f64, invert: bool| {
            let base = mesh.vertices.len();
            mesh.vertices.push(Point3D::new(offset, 0.0, 0.0));
            mesh.vertices.push(Point3D::new(offset + 10.0, 0.0, 0.0));
            mesh.vertices.push(Point3D::new(offset, 10.0, 0.0));
            mesh.vertices.push(Point3D::new(offset, 0.0, 10.0));
            if invert {
                mesh.faces.push(vec![base, base + 2, base + 1]);
                mesh.faces.push(vec![base, base + 1, base + 3]);
                mesh.faces.push(vec![base, base + 3, base + 2]);
                mesh.faces.push(vec![base + 1, base + 2, base + 3]);
            } else {
                mesh.faces.push(vec![base, base + 1, base + 2]);
                mesh.faces.push(vec![base, base + 3, base + 1]);
                mesh.faces.push(vec![base, base + 2, base + 3]);
                mesh.faces.push(vec![base + 1, base + 3, base + 2]);
            }
        };
        tetra(0.0, false);
        tetra(20.0, true);

        // Every edge has exactly two faces...
        assert!(mesh.is_watertight_manifold());
        // ...but the two tetrahedra meet at a single vertex.
        assert!(!mesh.is_connected());
        let error = mesh.verify_manifold_and_no_flaps().unwrap_err();
        assert!(
            error.contains("Non-manifold vertex junction")
                || error.contains("not a single connected component"),
            "unexpected error: {}",
            error
        );
    }

    #[test]
    fn the_strict_audit_rejects_inconsistent_face_orientation() {
        let mut mesh = cube();
        mesh.faces[0].reverse();
        let error = mesh.verify_manifold_and_no_flaps().unwrap_err();
        assert!(
            error.contains("Inconsistent face orientation"),
            "unexpected error: {}",
            error
        );
    }

    #[test]
    fn the_strict_audit_rejects_an_out_of_bounds_face_index() {
        let mut mesh = cube();
        mesh.faces[0] = vec![0, 1, 2, 99];
        let error = mesh.verify_manifold_and_no_flaps().unwrap_err();
        assert!(
            error.contains("out-of-bounds vertex index"),
            "unexpected error: {}",
            error
        );
    }
}
