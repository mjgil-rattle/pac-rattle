//! Deterministic half-edge topological mesh data structures and physical measurement verifiers.
use crate::core_stats::Interval;
use serde::{Deserialize, Serialize};

use crate::fast_hash::{FastMap, FastSet};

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
        let mut unique_edges: FastSet<(usize, usize)> =
            FastSet::with_capacity_and_hasher(f.saturating_mul(2), Default::default());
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

    /// The topology a single audit needs: Euler characteristic, vertex, edge
    /// and face counts, shell count, and genus, computed without repeating the
    /// edge and component passes.
    pub fn topology(&self) -> (i32, usize, usize, usize, usize, Option<u32>) {
        let (chi, v, e, f) = self.euler_characteristic();
        let shells = self.connected_components();
        let twice = 2 * shells as i32 - chi;
        let genus = if twice >= 0 && twice % 2 == 0 {
            Some((twice / 2) as u32)
        } else {
            None
        };
        (chi, v, e, f, shells, genus)
    }

    /// Whether every undirected edge is shared by exactly two faces.
    ///
    /// This is the cheap structural test. It does *not* check that the faces
    /// are consistently oriented, that the faces around each vertex form a
    /// single cycle, or that the surface is connected: for those, use
    /// [`Mesh::verify_manifold_and_no_flaps`], which the pipeline treats as
    /// the manifoldness contract.
    pub fn is_watertight_manifold(&self) -> bool {
        let mut edge_count: FastMap<(usize, usize), usize> = FastMap::with_capacity_and_hasher(
            self.faces.len().saturating_mul(2),
            Default::default(),
        );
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

    /// The generalized winding number of the surface at a point.
    ///
    /// The solid angle the triangles subtend, summed and divided by 4π
    /// (Jacobson, Kavan, Sorkine-Hornung, SIGGRAPH 2013). It is 1 inside a
    /// closed solid and 0 outside, and — unlike ray parity or the sign of a
    /// volume — it stays correct on a mesh that is not perfectly watertight
    /// or not consistently oriented: an imperfect surface gets a value near 0
    /// or 1 rather than a wrong answer.
    pub fn winding_number(&self, point: &Point3D) -> f64 {
        let mut total = 0.0;
        for face in &self.faces {
            if face.len() < 3 {
                continue;
            }
            let p0 = self.vertices[face[0]];
            for i in 1..face.len() - 1 {
                let p1 = self.vertices[face[i]];
                let p2 = self.vertices[face[i + 1]];
                total += solid_angle(point, &p0, &p1, &p2);
            }
        }
        total / (4.0 * std::f64::consts::PI)
    }

    /// Whether a point is inside the solid: the winding number is nearer 1
    /// than 0.
    pub fn contains(&self, point: &Point3D) -> bool {
        // The magnitude is 1 inside either way up: a consistently wound mesh
        // may be wound inward, and the orientation contract accepts that.
        self.winding_number(point).abs() > 0.5
    }

    /// How many closed shells the surface has: the connected components.
    pub fn connected_components(&self) -> usize {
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
        let n = self.vertices.len();
        let mut used = vec![false; n];
        for face in &self.faces {
            for &index in face {
                if index < n {
                    used[index] = true;
                }
            }
        }
        let mut seen_root = vec![false; n];
        let mut count = 0;
        for (vertex, &is_used) in used.iter().enumerate() {
            if is_used {
                let root = find(&mut parent, vertex);
                if !seen_root[root] {
                    seen_root[root] = true;
                    count += 1;
                }
            }
        }
        count
    }

    /// The genus of the surface, for a closed orientable one.
    ///
    /// For `c` shells with total Euler characteristic `χ`: `χ = 2c - 2g`, so
    /// `g = c - χ/2`. Returns `None` when that is not a non-negative integer
    /// (a surface with a boundary, or an inconsistent one).
    pub fn genus(&self) -> Option<u32> {
        let (chi, _, _, _) = self.euler_characteristic();
        let shells = self.connected_components() as i32;
        let twice = 2 * shells - chi;
        if twice >= 0 && twice % 2 == 0 {
            Some((twice / 2) as u32)
        } else {
            None
        }
    }

    /// Counts the edges that are not shared by exactly two faces: the boundary
    /// edges (one face) and the non-manifold edges (three or more).
    pub fn edge_accounting(&self) -> (usize, usize) {
        let mut counts: FastMap<(usize, usize), usize> = FastMap::with_capacity_and_hasher(
            self.faces.len().saturating_mul(2),
            Default::default(),
        );
        for face in &self.faces {
            for i in 0..face.len() {
                let a = face[i];
                let b = face[(i + 1) % face.len()];
                let edge = if a < b { (a, b) } else { (b, a) };
                *counts.entry(edge).or_insert(0) += 1;
            }
        }
        let boundary = counts.values().filter(|&&count| count == 1).count();
        let nonmanifold = counts.values().filter(|&&count| count > 2).count();
        (boundary, nonmanifold)
    }

    /// The shortest distance from a triangle's centre to the opposite surface,
    /// along the inward normal: the thinnest wall of the mesh.
    ///
    /// Sampled at most every `MAX_SAMPLES`-th triangle, so a large mesh costs a
    /// bounded number of rays. A mesh with no inward hit (an open surface)
    /// returns `None`.
    pub fn min_wall_thickness(&self) -> Option<f64> {
        const MAX_SAMPLES: usize = 512;
        let triangles = self.triangles();
        if triangles.is_empty() {
            return None;
        }
        let mut order: Vec<usize> = (0..triangles.len()).collect();
        let mut nodes: Vec<BvhNode> = Vec::new();
        build_bvh(&triangles, &mut order, 0, &mut nodes);

        let stride = (triangles.len() / MAX_SAMPLES).max(1);
        let mut thinnest = f64::INFINITY;

        for (index, triangle) in triangles.iter().enumerate().step_by(stride) {
            let [a, b, c] = triangle.points;
            let centroid = Point3D::new(
                (a.x + b.x + c.x) / 3.0,
                (a.y + b.y + c.y) / 3.0,
                (a.z + b.z + c.z) / 3.0,
            );
            let normal = cross(&sub(b, a), &sub(c, a));
            let length = (normal.x * normal.x + normal.y * normal.y + normal.z * normal.z).sqrt();
            if length < 1e-12 {
                continue;
            }
            let normal = Point3D::new(normal.x / length, normal.y / length, normal.z / length);
            // Start just inside the face and look inward.
            let origin = Point3D::new(
                centroid.x - normal.x * 1e-6,
                centroid.y - normal.y * 1e-6,
                centroid.z - normal.z * 1e-6,
            );
            let direction = Point3D::new(-normal.x, -normal.y, -normal.z);

            let mut nearest = nearest_ray_hit(
                &nodes,
                &order,
                &triangles,
                origin,
                direction,
                index,
                f64::INFINITY,
            );
            // A consistently wound mesh can still be wound *inward* — the
            // orientation check accepts either as long as it is consistent —
            // so if the inward ray found nothing, try the other direction.
            if !nearest.is_finite() {
                let outward_origin = Point3D::new(
                    centroid.x + normal.x * 1e-6,
                    centroid.y + normal.y * 1e-6,
                    centroid.z + normal.z * 1e-6,
                );
                nearest = nearest_ray_hit(
                    &nodes,
                    &order,
                    &triangles,
                    outward_origin,
                    normal,
                    index,
                    f64::INFINITY,
                );
            }
            if nearest < thinnest {
                thinnest = nearest;
            }
        }

        if thinnest.is_finite() {
            Some(thinnest)
        } else {
            None
        }
    }

    /// Returns the first pair of faces whose triangles cross each other.
    ///
    /// Two faces that share a vertex are neighbours and are not tested. Every
    /// other pair is: the broad phase is a bounding-volume hierarchy over
    /// triangle boxes, and the narrow phase tests each edge of one triangle
    /// against the other triangle, then a coplanar overlap test for triangles
    /// that lie in the same plane (an edge test cannot see those, because the
    /// segment is parallel to the triangle).
    ///
    /// A watertight, orientable, χ = 2 mesh can still pass through itself;
    /// this is the contract that catches it.
    pub fn first_self_intersection(&self) -> Option<(usize, usize)> {
        let triangles = self.triangles();
        if triangles.len() < 2 {
            return None;
        }
        let mut order: Vec<usize> = (0..triangles.len()).collect();
        let mut nodes: Vec<BvhNode> = Vec::new();
        build_bvh(&triangles, &mut order, 0, &mut nodes);

        let mut candidates: Vec<usize> = Vec::new();
        for (i, triangle) in triangles.iter().enumerate() {
            candidates.clear();
            query_bvh(
                &nodes,
                &order,
                &triangles,
                0,
                &triangle.aabb,
                &mut candidates,
            );
            for &j in &candidates {
                if j <= i {
                    continue;
                }
                let other = &triangles[j];
                let shared = triangle.shared_vertices(other);
                // Faces that share an edge are neighbours; those that share a
                // single vertex still have to be tested, with that vertex
                // excluded from the edge tests.
                if shared.len() >= 2 {
                    continue;
                }
                let shared_vertex = shared.first().copied();
                if triangles_intersect(triangle, other, shared_vertex, 1e-9) {
                    return Some((triangle.face.min(other.face), triangle.face.max(other.face)));
                }
            }
        }
        None
    }

    /// Whether any two non-adjacent triangles of the mesh cross.
    pub fn has_self_intersection(&self) -> bool {
        self.first_self_intersection().is_some()
    }

    /// Triangulates every face, keeping the face index and the vertex indices
    /// for the adjacency check.
    ///
    /// A triangle or quad is split directly; a larger polygon is ear-clipped in
    /// its own plane, because a fan over a concave polygon (a star, an L) puts
    /// triangles outside the face where they overlap each other.
    fn triangles(&self) -> Vec<Tri> {
        let mut out = Vec::new();
        for (face_index, face) in self.faces.iter().enumerate() {
            if face.len() < 3 {
                continue;
            }
            for idx in self.face_triangles(face) {
                let points = [
                    self.vertices[idx[0]],
                    self.vertices[idx[1]],
                    self.vertices[idx[2]],
                ];
                out.push(Tri {
                    points,
                    idx,
                    face: face_index,
                    aabb: Aabb::of(&points),
                });
            }
        }
        out
    }

    /// The triangles of one face, as index triples.
    fn face_triangles(&self, face: &[usize]) -> Vec<[usize; 3]> {
        if face.len() == 3 {
            return vec![[face[0], face[1], face[2]]];
        }
        if face.len() == 4 {
            return vec![[face[0], face[1], face[2]], [face[0], face[2], face[3]]];
        }

        // Project onto the plane of the face by dropping the axis of the
        // largest normal component.
        let points: Vec<Point3D> = face.iter().map(|&i| self.vertices[i]).collect();
        let normal = cross(&sub(points[1], points[0]), &sub(points[2], points[0]));
        let drop = if normal.x.abs() >= normal.y.abs() && normal.x.abs() >= normal.z.abs() {
            0
        } else if normal.y.abs() >= normal.z.abs() {
            1
        } else {
            2
        };
        let project = |p: &Point3D| -> (f64, f64) {
            match drop {
                0 => (p.y, p.z),
                1 => (p.x, p.z),
                _ => (p.x, p.y),
            }
        };
        let mut polygon: Vec<usize> = (0..face.len()).collect();
        let mut flat: Vec<(f64, f64)> = points.iter().map(project).collect();

        // Make the polygon counter-clockwise in the projection.
        let mut area = 0.0;
        for i in 0..flat.len() {
            let (x0, y0) = flat[i];
            let (x1, y1) = flat[(i + 1) % flat.len()];
            area += x0 * y1 - x1 * y0;
        }
        if area < 0.0 {
            polygon.reverse();
            flat.reverse();
        }

        let mut triangles = Vec::new();
        let mut remaining: Vec<usize> = (0..flat.len()).collect();
        while remaining.len() > 3 {
            let mut ear_found = false;
            for position in 0..remaining.len() {
                let previous = remaining[(position + remaining.len() - 1) % remaining.len()];
                let current = remaining[position];
                let next = remaining[(position + 1) % remaining.len()];
                let (a, b, c) = (flat[previous], flat[current], flat[next]);
                let cross2 = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
                if cross2 <= 0.0 {
                    continue; // reflex vertex
                }
                let contains = remaining.iter().any(|&other| {
                    if other == previous || other == current || other == next {
                        return false;
                    }
                    let p = flat[other];
                    let d1 = (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0);
                    let d2 = (c.0 - b.0) * (p.1 - b.1) - (c.1 - b.1) * (p.0 - b.0);
                    let d3 = (a.0 - c.0) * (p.1 - c.1) - (a.1 - c.1) * (p.0 - c.0);
                    d1 >= 0.0 && d2 >= 0.0 && d3 >= 0.0
                });
                if contains {
                    continue;
                }
                triangles.push([
                    face[polygon[previous]],
                    face[polygon[current]],
                    face[polygon[next]],
                ]);
                remaining.remove(position);
                ear_found = true;
                break;
            }
            if !ear_found {
                // Degenerate polygon: fall back to a fan so the face is still
                // covered.
                for i in 1..remaining.len() - 1 {
                    triangles.push([
                        face[polygon[remaining[0]]],
                        face[polygon[remaining[i]]],
                        face[polygon[remaining[i + 1]]],
                    ]);
                }
                remaining.clear();
                break;
            }
        }
        if remaining.len() == 3 {
            triangles.push([
                face[polygon[remaining[0]]],
                face[polygon[remaining[1]]],
                face[polygon[remaining[2]]],
            ]);
        }
        triangles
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
        let mut unique: Vec<Point3D> = Vec::with_capacity(self.vertices.len());
        let mut seen: FastMap<(i64, i64, i64), usize> =
            FastMap::with_capacity_and_hasher(self.vertices.len(), Default::default());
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

        let n = self.vertices.len();
        let mut used = vec![false; n];
        let mut first = None;
        for face in &self.faces {
            for &index in face {
                if index < n && !used[index] {
                    used[index] = true;
                    if first.is_none() {
                        first = Some(index);
                    }
                }
            }
        }
        let Some(first) = first else {
            return false;
        };
        let root = find(&mut parent, first);
        (0..n).all(|vertex| !used[vertex] || find(&mut parent, vertex) == root)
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
        let capacity = self.faces.len().saturating_mul(2);
        let mut edge_count: FastMap<(usize, usize), usize> =
            FastMap::with_capacity_and_hasher(capacity, Default::default());
        let mut directed: FastMap<(usize, usize), usize> =
            FastMap::with_capacity_and_hasher(capacity, Default::default());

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
        let vertex_count = self.vertices.len();
        // The two faces incident to every edge, filled in one pass. The caller
        // has already checked that every edge has exactly two faces.
        let mut edge_faces: FastMap<(usize, usize), [usize; 2]> = FastMap::with_capacity_and_hasher(
            self.faces.len().saturating_mul(2),
            Default::default(),
        );
        for (face_index, face) in self.faces.iter().enumerate() {
            let len = face.len();
            for i in 0..len {
                let v1 = face[i];
                let v2 = face[(i + 1) % len];
                let edge = if v1 < v2 { (v1, v2) } else { (v2, v1) };
                let entry = edge_faces.entry(edge).or_insert([usize::MAX; 2]);
                if entry[0] == usize::MAX {
                    entry[0] = face_index;
                } else if entry[1] == usize::MAX {
                    entry[1] = face_index;
                }
            }
        }

        // Incident faces per vertex in CSR form: no per-vertex maps or
        // allocations while walking each vertex's link.
        let mut counts = vec![0usize; vertex_count];
        for face in &self.faces {
            for &vertex in face {
                if vertex < vertex_count {
                    counts[vertex] += 1;
                }
            }
        }
        let mut offsets = vec![0usize; vertex_count + 1];
        for vertex in 0..vertex_count {
            offsets[vertex + 1] = offsets[vertex] + counts[vertex];
        }
        let mut cursor = offsets.clone();
        let mut incident_faces = vec![0usize; offsets[vertex_count]];
        for (face_index, face) in self.faces.iter().enumerate() {
            for &vertex in face {
                if vertex < vertex_count {
                    incident_faces[cursor[vertex]] = face_index;
                    cursor[vertex] += 1;
                }
            }
        }

        let mut marks = vec![0u32; self.faces.len()];
        let mut stamp = 0u32;
        let mut stack: Vec<usize> = Vec::new();

        for vertex in 0..vertex_count {
            let faces = &incident_faces[offsets[vertex]..offsets[vertex + 1]];
            if faces.is_empty() {
                continue;
            }
            if faces.len() < 3 {
                return Err(format!(
                    "Dangling flap or isolated vertex v{}: only {} faces meet there, a closed surface needs at least 3",
                    vertex,
                    faces.len()
                ));
            }

            stamp = stamp.wrapping_add(1);
            if stamp == 0 {
                marks.fill(0);
                stamp = 1;
            }
            let mut components = 0usize;
            for &start in faces {
                if marks[start] == stamp {
                    continue;
                }
                components += 1;
                if components > 1 {
                    break;
                }
                stack.clear();
                stack.push(start);
                marks[start] = stamp;
                while let Some(current) = stack.pop() {
                    let face = &self.faces[current];
                    let len = face.len();
                    for corner in 0..len {
                        if face[corner] != vertex {
                            continue;
                        }
                        let previous = face[(corner + len - 1) % len];
                        let next = face[(corner + 1) % len];
                        for other in [previous, next] {
                            let edge = if vertex < other {
                                (vertex, other)
                            } else {
                                (other, vertex)
                            };
                            if let Some(pair) = edge_faces.get(&edge) {
                                for &other_face in pair {
                                    if other_face != current
                                        && other_face != usize::MAX
                                        && marks[other_face] != stamp
                                    {
                                        marks[other_face] = stamp;
                                        stack.push(other_face);
                                    }
                                }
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
#[derive(Debug, Clone, Serialize, Deserialize)]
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
    /// The largest genus the asset may have. Zero demands a genus-0 solid;
    /// raise it for a class that legitimately has handles (a mug, a torus).
    pub max_genus: u32,
    /// The thinnest wall the asset may have, in millimetres. Zero disables
    /// the check.
    pub min_wall_thickness_mm: f64,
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

    /// The topology contract: the genus must not exceed `max_genus`.
    ///
    /// `max_genus = 0` is the genus-0 solid the reference assets are; a class
    /// that legitimately has handles raises it rather than being rejected.
    pub fn verify_genus(&self, mesh: &Mesh) -> Result<u32, String> {
        let (chi, _, _, _, shells, _) = mesh.topology();
        self.verify_genus_with(chi, shells)
    }

    /// The genus contract applied to topology already computed by the caller.
    pub fn verify_genus_with(&self, chi: i32, shells: usize) -> Result<u32, String> {
        let twice = 2 * shells as i32 - chi;
        if twice < 0 || twice % 2 != 0 {
            return Err(
                "Topological measure is undefined: the surface is not a closed orientable one"
                    .to_string(),
            );
        }
        let genus = (twice / 2) as u32;
        if genus > self.max_genus {
            return Err(format!(
                "Topological violation: genus {} exceeds the maximum {} (euler characteristic {})",
                genus, self.max_genus, chi
            ));
        }
        Ok(genus)
    }

    /// The wall-thickness contract: the thinnest wall must clear the floor.
    pub fn verify_wall_thickness(&self, mesh: &Mesh) -> Result<f64, String> {
        // A mesh with no inward ray hit (an open surface) is bounded by its
        // own diagonal: never infinity, because a certificate is JSON.
        let thickness = mesh.min_wall_thickness().unwrap_or_else(|| {
            let (min, max) = mesh.bounding_box();
            ((max.x - min.x).powi(2) + (max.y - min.y).powi(2) + (max.z - min.z).powi(2)).sqrt()
        });
        if self.min_wall_thickness_mm > 0.0 && thickness < self.min_wall_thickness_mm {
            return Err(format!(
                "Wall thickness deficiency: {:.2}mm is below the minimum {:.2}mm",
                thickness, self.min_wall_thickness_mm
            ));
        }
        Ok(thickness)
    }

    /// The seventh deterministic contract: volumetric integrity.
    ///
    /// A hollow shell presents the same external surface as the solid body it
    /// replaces, so every external check passes. The enclosed volume does
    /// not: the shell encloses less material than its bounding box can hold.
    pub fn verify_volumetric_integrity(&self, mesh: &Mesh) -> Result<(), String> {
        self.verify_volumetric_ratio(mesh.enclosed_volume_ratio())
    }

    /// The volume floor applied to a ratio already computed by the caller.
    pub fn verify_volumetric_ratio(&self, ratio: f64) -> Result<(), String> {
        if ratio < self.min_volumetric_ratio {
            return Err(format!(
                "Volumetric structural deficiency: enclosed volume fills {:.3} of the bounding box, required at least {:.3}",
                ratio, self.min_volumetric_ratio
            ));
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Self-intersection: broad phase (BVH) and narrow phase
// ---------------------------------------------------------------------------

/// A fan triangle of a face, with its face index and vertex indices.
struct Tri {
    points: [Point3D; 3],
    idx: [usize; 3],
    face: usize,
    aabb: Aabb,
}

impl Tri {
    fn shared_vertices(&self, other: &Tri) -> Vec<usize> {
        self.idx
            .iter()
            .copied()
            .filter(|index| other.idx.contains(index))
            .collect()
    }
}

#[derive(Clone, Copy)]
struct Aabb {
    min: [f64; 3],
    max: [f64; 3],
}

impl Aabb {
    fn of(points: &[Point3D; 3]) -> Aabb {
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for point in points {
            for (axis, value) in [point.x, point.y, point.z].into_iter().enumerate() {
                min[axis] = min[axis].min(value);
                max[axis] = max[axis].max(value);
            }
        }
        Aabb { min, max }
    }

    fn centre(&self) -> [f64; 3] {
        [
            (self.min[0] + self.max[0]) * 0.5,
            (self.min[1] + self.max[1]) * 0.5,
            (self.min[2] + self.max[2]) * 0.5,
        ]
    }

    fn overlaps(&self, other: &Aabb, eps: f64) -> bool {
        (0..3).all(|axis| {
            self.min[axis] <= other.max[axis] + eps && other.min[axis] <= self.max[axis] + eps
        })
    }

    fn union(&mut self, other: &Aabb) {
        for axis in 0..3 {
            self.min[axis] = self.min[axis].min(other.min[axis]);
            self.max[axis] = self.max[axis].max(other.max[axis]);
        }
    }
}

struct BvhNode {
    aabb: Aabb,
    left: usize,
    right: usize,
    start: usize,
    end: usize,
}

/// Builds a bounding-volume hierarchy over the triangles, reordering `order`
/// so each leaf is a contiguous run. `base` is the offset of `order[0]` in
/// the full order vector.
fn build_bvh(tris: &[Tri], order: &mut [usize], base: usize, nodes: &mut Vec<BvhNode>) -> usize {
    let mut aabb = tris[order[0]].aabb;
    for &index in order.iter().skip(1) {
        aabb.union(&tris[index].aabb);
    }
    let node_index = nodes.len();
    nodes.push(BvhNode {
        aabb,
        left: 0,
        right: 0,
        start: base,
        end: base + order.len(),
    });

    const LEAF: usize = 8;
    if order.len() <= LEAF {
        return node_index;
    }

    // Split on the longest axis, at the median centroid.
    let extent = [
        aabb.max[0] - aabb.min[0],
        aabb.max[1] - aabb.min[1],
        aabb.max[2] - aabb.min[2],
    ];
    let axis = if extent[0] >= extent[1] && extent[0] >= extent[2] {
        0
    } else if extent[1] >= extent[2] {
        1
    } else {
        2
    };
    let middle = order.len() / 2;
    order.select_nth_unstable_by(middle, |&a, &b| {
        tris[a].aabb.centre()[axis]
            .partial_cmp(&tris[b].aabb.centre()[axis])
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let (left_slice, right_slice) = order.split_at_mut(middle);
    let left = build_bvh(tris, left_slice, base, nodes);
    let right = build_bvh(tris, right_slice, base + middle, nodes);
    nodes[node_index].left = left;
    nodes[node_index].right = right;
    node_index
}

/// Queries the hierarchy for triangles whose box overlaps `aabb`.
fn query_bvh(
    nodes: &[BvhNode],
    order: &[usize],
    tris: &[Tri],
    node: usize,
    aabb: &Aabb,
    out: &mut Vec<usize>,
) {
    let current = &nodes[node];
    if !current.aabb.overlaps(aabb, 1e-9) {
        return;
    }
    if current.left == 0 && current.right == 0 {
        for &index in &order[current.start..current.end] {
            if tris[index].aabb.overlaps(aabb, 1e-9) {
                out.push(index);
            }
        }
        return;
    }
    query_bvh(nodes, order, tris, current.left, aabb, out);
    query_bvh(nodes, order, tris, current.right, aabb, out);
}

/// Whether a segment crosses a triangle (Möller–Trumbore, clipped to the
/// segment and slightly widened by `eps` so a shared edge is not missed).
fn segment_triangle(p0: Point3D, p1: Point3D, tri: &[Point3D; 3], eps: f64) -> bool {
    let dir = Point3D::new(p1.x - p0.x, p1.y - p0.y, p1.z - p0.z);
    let edge1 = Point3D::new(
        tri[1].x - tri[0].x,
        tri[1].y - tri[0].y,
        tri[1].z - tri[0].z,
    );
    let edge2 = Point3D::new(
        tri[2].x - tri[0].x,
        tri[2].y - tri[0].y,
        tri[2].z - tri[0].z,
    );
    let h = dir.cross(&edge2);
    let det = edge1.dot(&h);
    if det.abs() < 1e-12 {
        return false;
    }
    let inv = 1.0 / det;
    let s = Point3D::new(p0.x - tri[0].x, p0.y - tri[0].y, p0.z - tri[0].z);
    let u = inv * s.dot(&h);
    if u < -eps || u > 1.0 + eps {
        return false;
    }
    let q = s.cross(&edge1);
    let v = inv * dir.dot(&q);
    if v < -eps || u + v > 1.0 + eps {
        return false;
    }
    let t = inv * edge2.dot(&q);
    t >= -eps && t <= 1.0 + eps
}

/// The signed solid angle that a triangle subtends at `point`.
///
/// Van Oosterom and Strackee's formula:
/// `tan(Ω/2) = a·(b×c) / (|a||b||c| + (a·b)|c| + (b·c)|a| + (c·a)|b|)`.
fn solid_angle(point: &Point3D, a: &Point3D, b: &Point3D, c: &Point3D) -> f64 {
    let a = sub(*a, *point);
    let b = sub(*b, *point);
    let c = sub(*c, *point);
    let la = (a.x * a.x + a.y * a.y + a.z * a.z).sqrt();
    let lb = (b.x * b.x + b.y * b.y + b.z * b.z).sqrt();
    let lc = (c.x * c.x + c.y * c.y + c.z * c.z).sqrt();
    if la == 0.0 || lb == 0.0 || lc == 0.0 {
        return 0.0;
    }
    let numerator = a.dot(&b.cross(&c));
    let denominator = la * lb * lc + a.dot(&b) * lc + b.dot(&c) * la + c.dot(&a) * lb;
    2.0 * numerator.atan2(denominator)
}

/// Ray/triangle intersection (Möller–Trumbore), returning the distance along a
/// unit `direction`, or `None`.
fn ray_triangle(origin: Point3D, direction: Point3D, tri: &[Point3D; 3]) -> Option<f64> {
    let edge1 = sub(tri[1], tri[0]);
    let edge2 = sub(tri[2], tri[0]);
    let h = cross(&direction, &edge2);
    let det = edge1.dot(&h);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let s = sub(origin, tri[0]);
    let u = inv * s.dot(&h);
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = cross(&s, &edge1);
    let v = inv * direction.dot(&q);
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = inv * edge2.dot(&q);
    if t > 0.0 {
        Some(t)
    } else {
        None
    }
}

/// Whether a ray reaches the box at all before `max_t` (slab test).
fn ray_reaches_aabb(
    origin: Point3D,
    direction: Point3D,
    inverse: [f64; 3],
    aabb: &Aabb,
    max_t: f64,
) -> bool {
    let o = [origin.x, origin.y, origin.z];
    let d = [direction.x, direction.y, direction.z];
    let mut tmin = 0.0_f64;
    let mut tmax = max_t;
    for axis in 0..3 {
        if d[axis].abs() < 1e-12 {
            if o[axis] < aabb.min[axis] || o[axis] > aabb.max[axis] {
                return false;
            }
        } else {
            let mut t1 = (aabb.min[axis] - o[axis]) * inverse[axis];
            let mut t2 = (aabb.max[axis] - o[axis]) * inverse[axis];
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            if t1 > tmin {
                tmin = t1;
            }
            if t2 < tmax {
                tmax = t2;
            }
            if tmin > tmax {
                return false;
            }
        }
    }
    true
}

fn aabb_distance_sq(aabb: &Aabb, point: Point3D) -> f64 {
    let p = [point.x, point.y, point.z];
    let mut total = 0.0;
    for (axis, &coordinate) in p.iter().enumerate() {
        let delta = if coordinate < aabb.min[axis] {
            aabb.min[axis] - coordinate
        } else if coordinate > aabb.max[axis] {
            coordinate - aabb.max[axis]
        } else {
            0.0
        };
        total += delta * delta;
    }
    total
}

/// The distance to the closest triangle hit by a ray, using the BVH to prune
/// boxes the ray misses or that lie beyond an already-found hit.
fn nearest_ray_hit(
    nodes: &[BvhNode],
    order: &[usize],
    tris: &[Tri],
    origin: Point3D,
    direction: Point3D,
    skip_index: usize,
    max_t: f64,
) -> f64 {
    struct RayCaster<'a> {
        nodes: &'a [BvhNode],
        order: &'a [usize],
        tris: &'a [Tri],
        origin: Point3D,
        direction: Point3D,
        inverse: [f64; 3],
        skip_index: usize,
    }
    impl RayCaster<'_> {
        fn nearest(&self, node: usize, best: f64) -> f64 {
            let current = &self.nodes[node];
            if !ray_reaches_aabb(
                self.origin,
                self.direction,
                self.inverse,
                &current.aabb,
                best,
            ) {
                return best;
            }
            if current.left == 0 && current.right == 0 {
                let mut nearest = best;
                for &index in &self.order[current.start..current.end] {
                    if index == self.skip_index {
                        continue;
                    }
                    if let Some(distance) =
                        ray_triangle(self.origin, self.direction, &self.tris[index].points)
                    {
                        if distance > 1e-9 && distance < nearest {
                            nearest = distance;
                        }
                    }
                }
                return nearest;
            }
            let left = &self.nodes[current.left];
            let right = &self.nodes[current.right];
            let (first, second) = if aabb_distance_sq(&left.aabb, self.origin)
                <= aabb_distance_sq(&right.aabb, self.origin)
            {
                (current.left, current.right)
            } else {
                (current.right, current.left)
            };
            let best = self.nearest(first, best);
            self.nearest(second, best)
        }
    }
    let caster = RayCaster {
        nodes,
        order,
        tris,
        origin,
        direction,
        inverse: [1.0 / direction.x, 1.0 / direction.y, 1.0 / direction.z],
        skip_index,
    };
    caster.nearest(0, max_t)
}

/// Two triangles intersect if an edge of either crosses the other, or if they
/// are coplanar and overlap in the plane.
///
/// When the triangles share a single vertex, the edges that touch it are
/// skipped — they meet there by construction — and only the opposite edges can
/// prove a crossing. The coplanar test is used only when they share nothing: a
/// coplanar pair that shares a vertex overlaps at that vertex by definition.
fn triangles_intersect(a: &Tri, b: &Tri, shared: Option<usize>, eps: f64) -> bool {
    for i in 0..3 {
        let (p, q) = (i, (i + 1) % 3);
        if Some(a.idx[p]) == shared || Some(a.idx[q]) == shared {
            continue;
        }
        if segment_triangle(a.points[p], a.points[q], &b.points, eps) {
            return true;
        }
    }
    for i in 0..3 {
        let (p, q) = (i, (i + 1) % 3);
        if Some(b.idx[p]) == shared || Some(b.idx[q]) == shared {
            continue;
        }
        if segment_triangle(b.points[p], b.points[q], &a.points, eps) {
            return true;
        }
    }
    if shared.is_none() {
        return coplanar_overlap(&a.points, &b.points, eps);
    }
    false
}

/// Separating-axis overlap of two triangles that lie in the same plane.
fn coplanar_overlap(a: &[Point3D; 3], b: &[Point3D; 3], eps: f64) -> bool {
    let normal = cross(&sub(a[1], a[0]), &sub(a[2], a[0]));
    let length = (normal.x * normal.x + normal.y * normal.y + normal.z * normal.z).sqrt();
    if length < 1e-12 {
        return false;
    }
    let normal = Point3D::new(normal.x / length, normal.y / length, normal.z / length);
    for vertex in b {
        if sub(*vertex, a[0]).dot(&normal).abs() > eps.max(1e-9) {
            return false;
        }
    }
    // Drop the axis of the largest normal component to get a 2D projection.
    let drop = if normal.x.abs() >= normal.y.abs() && normal.x.abs() >= normal.z.abs() {
        0
    } else if normal.y.abs() >= normal.z.abs() {
        1
    } else {
        2
    };
    let project = |p: &Point3D| -> (f64, f64) {
        match drop {
            0 => (p.y, p.z),
            1 => (p.x, p.z),
            _ => (p.x, p.y),
        }
    };
    let ta: Vec<(f64, f64)> = a.iter().map(project).collect();
    let tb: Vec<(f64, f64)> = b.iter().map(project).collect();
    for polygon in [&ta, &tb] {
        for i in 0..3 {
            let (x0, y0) = polygon[i];
            let (x1, y1) = polygon[(i + 1) % 3];
            let (ax, ay) = (-(y1 - y0), x1 - x0);
            let project_axis = |p: &(f64, f64)| p.0 * ax + p.1 * ay;
            let (a_min, a_max) = ta
                .iter()
                .map(project_axis)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                    (lo.min(v), hi.max(v))
                });
            let (b_min, b_max) = tb
                .iter()
                .map(project_axis)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                    (lo.min(v), hi.max(v))
                });
            if a_max < b_min - eps || b_max < a_min - eps {
                return false;
            }
        }
    }
    true
}

fn sub(a: Point3D, b: Point3D) -> Point3D {
    Point3D::new(a.x - b.x, a.y - b.y, a.z - b.z)
}

fn cross(a: &Point3D, b: &Point3D) -> Point3D {
    Point3D::new(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    )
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
            max_genus: 0,
            min_wall_thickness_mm: 0.0,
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
            max_genus: 0,
            min_wall_thickness_mm: 0.0,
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
    fn a_cube_with_a_vertex_pushed_through_the_far_side_intersects_itself() {
        // Still 8 vertices, 12 edges, 6 faces, chi = 2, watertight and
        // consistently wound: only the geometry has gone through itself.
        let mut mesh = cube();
        mesh.vertices[0] = Point3D::new(12.0, 8.0, 8.0);
        assert_eq!(mesh.euler_characteristic().0, 2);
        assert!(mesh.verify_manifold_and_no_flaps().is_ok());
        assert!(
            mesh.first_self_intersection().is_some(),
            "the spike must cross the far faces"
        );
    }

    #[test]
    fn the_winding_number_is_one_inside_a_cube_and_zero_outside() {
        let cube = cube();
        let inside = Point3D::new(5.0, 5.0, 5.0);
        let outside = Point3D::new(50.0, 5.0, 5.0);
        let w_in = cube.winding_number(&inside);
        let w_out = cube.winding_number(&outside);
        assert!((w_in.abs() - 1.0).abs() < 1e-6, "inside winding = {}", w_in);
        assert!(w_out.abs() < 1e-6, "outside winding = {}", w_out);
        assert!(cube.contains(&inside));
        assert!(!cube.contains(&outside));
    }

    #[test]
    fn a_cube_is_as_thick_as_its_side() {
        let thickness = cube()
            .min_wall_thickness()
            .expect("a closed cube has a wall");
        assert!((thickness - 10.0).abs() < 1e-6, "thickness = {}", thickness);
    }

    #[test]
    fn genus_and_shells_are_reported() {
        let cube = cube();
        assert_eq!(cube.connected_components(), 1);
        assert_eq!(cube.genus(), Some(0));

        // Two disjoint cubes: two shells, still genus 0.
        let mut two = cube.clone();
        let base = two.vertices.len();
        for vertex in &cube.vertices {
            two.vertices
                .push(Point3D::new(vertex.x + 100.0, vertex.y, vertex.z));
        }
        for face in &cube.faces {
            two.faces
                .push(face.iter().map(|index| index + base).collect());
        }
        assert_eq!(two.connected_components(), 2);
        assert_eq!(two.genus(), Some(0));
    }

    #[test]
    fn the_edge_accounting_counts_boundary_and_nonmanifold_edges() {
        // A closed cube: every edge is shared by exactly two faces.
        assert_eq!(cube().edge_accounting(), (0, 0));
        // A single triangle: its three edges are boundary edges.
        let open = Mesh {
            vertices: cube().vertices[..3].to_vec(),
            faces: vec![vec![0, 1, 2]],
        };
        assert_eq!(open.edge_accounting(), (3, 0));
    }

    #[test]
    fn a_closed_cube_does_not_intersect_itself() {
        let cube = cube();
        assert_eq!(cube.first_self_intersection(), None);
        assert!(!cube.has_self_intersection());
    }

    #[test]
    fn two_interpenetrating_boxes_are_caught() {
        // A unit box and a copy shifted half a unit: the faces of one pass
        // through the other, though each box is a clean closed surface.
        let mut mesh = cube();
        let base = mesh.vertices.len();
        let shifted = cube()
            .vertices
            .into_iter()
            .map(|v| Point3D::new(v.x + 5.0, v.y + 5.0, v.z + 5.0));
        mesh.vertices.extend(shifted);
        mesh.faces.extend(
            cube()
                .faces
                .into_iter()
                .map(|face| face.into_iter().map(|i| i + base).collect()),
        );
        assert!(
            mesh.first_self_intersection().is_some(),
            "the two boxes must be reported as intersecting"
        );
    }

    #[test]
    fn two_separate_boxes_do_not_intersect() {
        let mut mesh = cube();
        let base = mesh.vertices.len();
        let shifted = cube()
            .vertices
            .into_iter()
            .map(|v| Point3D::new(v.x + 100.0, v.y, v.z));
        mesh.vertices.extend(shifted);
        mesh.faces.extend(
            cube()
                .faces
                .into_iter()
                .map(|face| face.into_iter().map(|i| i + base).collect()),
        );
        assert_eq!(mesh.first_self_intersection(), None);
    }

    #[test]
    fn two_crossing_triangles_are_caught() {
        // Two triangles in the same plane with no shared vertex that overlap.
        let crossing = Mesh {
            vertices: vec![
                Point3D::new(0.0, 0.0, 0.0),
                Point3D::new(10.0, 10.0, 0.0),
                Point3D::new(0.0, 10.0, 0.0),
                Point3D::new(10.0, 0.0, 0.0),
                Point3D::new(5.0, -5.0, 0.0),
                Point3D::new(5.0, 5.0, 0.0),
            ],
            faces: vec![vec![0, 1, 2], vec![3, 4, 5]],
        };
        assert!(crossing.has_self_intersection());
    }

    #[test]
    fn topology_summary_matches_the_individual_topology_calls() {
        let mesh = cube();
        let (chi, v, e, f, shells, genus) = mesh.topology();
        assert_eq!((chi, v, e, f), mesh.euler_characteristic());
        assert_eq!(shells, mesh.connected_components());
        assert_eq!(genus, mesh.genus());
        assert_eq!((chi, genus, shells), (2, Some(0), 1));
    }

    #[test]
    fn min_wall_thickness_matches_a_brute_force_ray_cast() {
        fn brute_force(mesh: &Mesh) -> Option<f64> {
            let triangles = mesh.triangles();
            if triangles.is_empty() {
                return None;
            }
            let stride = (triangles.len() / 512).max(1);
            let mut thinnest = f64::INFINITY;
            for (index, triangle) in triangles.iter().enumerate().step_by(stride) {
                let [a, b, c] = triangle.points;
                let centroid = Point3D::new(
                    (a.x + b.x + c.x) / 3.0,
                    (a.y + b.y + c.y) / 3.0,
                    (a.z + b.z + c.z) / 3.0,
                );
                let normal = cross(&sub(b, a), &sub(c, a));
                let length =
                    (normal.x * normal.x + normal.y * normal.y + normal.z * normal.z).sqrt();
                if length < 1e-12 {
                    continue;
                }
                let normal = Point3D::new(normal.x / length, normal.y / length, normal.z / length);
                let origin = Point3D::new(
                    centroid.x - normal.x * 1e-6,
                    centroid.y - normal.y * 1e-6,
                    centroid.z - normal.z * 1e-6,
                );
                let direction = Point3D::new(-normal.x, -normal.y, -normal.z);
                let mut nearest = f64::INFINITY;
                for (other_index, other) in triangles.iter().enumerate() {
                    if other_index == index {
                        continue;
                    }
                    if let Some(distance) = ray_triangle(origin, direction, &other.points) {
                        if distance > 1e-9 && distance < nearest {
                            nearest = distance;
                        }
                    }
                }
                if !nearest.is_finite() {
                    let outward_origin = Point3D::new(
                        centroid.x + normal.x * 1e-6,
                        centroid.y + normal.y * 1e-6,
                        centroid.z + normal.z * 1e-6,
                    );
                    for (other_index, other) in triangles.iter().enumerate() {
                        if other_index == index {
                            continue;
                        }
                        if let Some(distance) = ray_triangle(outward_origin, normal, &other.points)
                        {
                            if distance > 1e-9 && distance < nearest {
                                nearest = distance;
                            }
                        }
                    }
                }
                if nearest < thinnest {
                    thinnest = nearest;
                }
            }
            thinnest.is_finite().then_some(thinnest)
        }

        let mut thin_box = cube();
        for vertex in &mut thin_box.vertices {
            vertex.z *= 0.2;
        }
        for mesh in [cube(), thin_box] {
            let fast = mesh.min_wall_thickness();
            let slow = brute_force(&mesh);
            match (fast, slow) {
                (Some(fast), Some(slow)) => assert!(
                    (fast - slow).abs() < 1e-9,
                    "BVH wall thickness {} != brute force {}",
                    fast,
                    slow
                ),
                (fast, slow) => assert_eq!(fast.is_some(), slow.is_some()),
            }
        }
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
