//! Non-fatal mesh diagnostics, per-shell topology breakdown, and 3D mesh comparison.

use crate::geom_mesh::{Mesh, Point3D};
use serde::Serialize;
use std::collections::{HashMap, VecDeque};

#[derive(Debug, Clone, Serialize)]
pub struct ShellSummary {
    pub total_shells: usize,
    pub watertight_shells: usize,
    pub open_shells: usize,
    pub nonmanifold_shells: usize,
    pub genus_zero_shells: usize,
    pub largest_shell_faces: usize,
    pub largest_shell_face_pct: f64,
    pub micro_shells: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct MeshReport {
    pub vertices: usize,
    pub faces: usize,
    pub euler_chi: i32,
    pub shells: usize,
    pub boundary_edges: usize,
    pub nonmanifold_edges: usize,
    pub watertight: bool,
    pub manifold_ok: bool,
    pub manifold_error: Option<String>,
    pub self_intersection: Option<(usize, usize)>,
    pub volumetric_ratio: f64,
    pub bbox_min: [f64; 3],
    pub bbox_max: [f64; 3],
    pub dimensions: [f64; 3],
    pub shell_summary: ShellSummary,
}

#[derive(Debug, Clone, Serialize)]
pub struct ComparisonReport {
    pub ref_vertices: usize,
    pub ref_faces: usize,
    pub cand_vertices: usize,
    pub cand_faces: usize,
    pub chamfer_mean_pct: f64,
    pub precision_mean_pct: f64,
    pub recall_mean_pct: f64,
    pub hausdorff_p95_pct: f64,
    pub hausdorff_max_pct: f64,
    pub fill_ratio_ref: f64,
    pub fill_ratio_cand: f64,
    pub fill_ratio_delta: f64,
    pub volumetric_iou_pct: f64,
}

/// Split a mesh into face-connected components (shells) sharing vertex indices.
pub fn split_shells(mesh: &Mesh) -> Vec<Mesh> {
    let fcount = mesh.faces.len();
    if fcount == 0 {
        return Vec::new();
    }
    let mut vert_to_faces: HashMap<usize, Vec<usize>> = HashMap::new();
    for (fi, face) in mesh.faces.iter().enumerate() {
        for &v in face {
            vert_to_faces.entry(v).or_default().push(fi);
        }
    }

    let mut visited = vec![false; fcount];
    let mut out = Vec::new();
    let mut queue = VecDeque::new();

    for start in 0..fcount {
        if visited[start] {
            continue;
        }
        visited[start] = true;
        queue.push_back(start);
        let mut comp_faces = Vec::new();
        while let Some(fi) = queue.pop_front() {
            comp_faces.push(fi);
            for &v in &mesh.faces[fi] {
                if let Some(neighbors) = vert_to_faces.get(&v) {
                    for &nf in neighbors {
                        if !visited[nf] {
                            visited[nf] = true;
                            queue.push_back(nf);
                        }
                    }
                }
            }
        }
        let mut remap: HashMap<usize, usize> = HashMap::new();
        let mut vertices = Vec::new();
        let mut faces = Vec::with_capacity(comp_faces.len());
        for fi in comp_faces {
            let mut new_face = Vec::with_capacity(mesh.faces[fi].len());
            for &old_v in &mesh.faces[fi] {
                let next_v = *remap.entry(old_v).or_insert_with(|| {
                    let idx = vertices.len();
                    vertices.push(mesh.vertices[old_v]);
                    idx
                });
                new_face.push(next_v);
            }
            faces.push(new_face);
        }
        out.push(Mesh { vertices, faces });
    }
    out
}

/// Produce a full non-fatal diagnostic report (never aborts on genus != 0 or open shells).
pub fn inspect_mesh(mesh: &Mesh) -> MeshReport {
    let (euler_chi, vertices, _edges, faces) = mesh.euler_characteristic();
    let shells = mesh.connected_components();
    let (boundary_edges, nonmanifold_edges) = mesh.edge_accounting();
    let watertight = boundary_edges == 0 && nonmanifold_edges == 0;
    let manifold_check = mesh.verify_manifold_and_no_flaps();
    let self_intersection = if faces <= 40_000 {
        mesh.first_self_intersection()
    } else {
        None
    };
    let volumetric_ratio = mesh.enclosed_volume_ratio();
    let (min_pt, max_pt) = mesh.bounding_box();
    let dimensions = [
        max_pt.x - min_pt.x,
        max_pt.y - min_pt.y,
        max_pt.z - min_pt.z,
    ];

    let comp_meshes = split_shells(mesh);
    let mut watertight_shells = 0usize;
    let mut open_shells = 0usize;
    let mut nonmanifold_shells = 0usize;
    let mut genus_zero_shells = 0usize;
    let mut largest_shell_faces = 0usize;
    let mut micro_shells = 0usize;
    let micro_thresh = (faces as f64) * 0.005;

    for shell in &comp_meshes {
        let sf = shell.faces.len();
        largest_shell_faces = largest_shell_faces.max(sf);
        if faces > 0 && (sf as f64) < micro_thresh {
            micro_shells += 1;
        }
        let (b, nm) = shell.edge_accounting();
        if nm > 0 {
            nonmanifold_shells += 1;
        }
        if b == 0 && nm == 0 {
            watertight_shells += 1;
            let (s_chi, _, _, _) = shell.euler_characteristic();
            if s_chi == 2 && shell.verify_manifold_and_no_flaps().is_ok() {
                genus_zero_shells += 1;
            }
        } else if b > 0 {
            open_shells += 1;
        }
    }

    MeshReport {
        vertices,
        faces,
        euler_chi,
        shells,
        boundary_edges,
        nonmanifold_edges,
        watertight,
        manifold_ok: manifold_check.is_ok(),
        manifold_error: manifold_check.err(),
        self_intersection,
        volumetric_ratio,
        bbox_min: [min_pt.x, min_pt.y, min_pt.z],
        bbox_max: [max_pt.x, max_pt.y, max_pt.z],
        dimensions,
        shell_summary: ShellSummary {
            total_shells: comp_meshes.len(),
            watertight_shells,
            open_shells,
            nonmanifold_shells,
            genus_zero_shells,
            largest_shell_faces,
            largest_shell_face_pct: if faces > 0 {
                (largest_shell_faces as f64 / faces as f64) * 100.0
            } else {
                0.0
            },
            micro_shells,
        },
    }
}

fn normalized_sample_points(mesh: &Mesh, target: usize) -> Vec<Point3D> {
    if mesh.vertices.is_empty() {
        return Vec::new();
    }
    let (min_pt, max_pt) = mesh.bounding_box();
    let cx = 0.5 * (min_pt.x + max_pt.x);
    let cy = 0.5 * (min_pt.y + max_pt.y);
    let cz = 0.5 * (min_pt.z + max_pt.z);
    let max_dim = (max_pt.x - min_pt.x)
        .max(max_pt.y - min_pt.y)
        .max(max_pt.z - min_pt.z)
        .max(1e-9);
    let step = (mesh.vertices.len() / target.max(1)).max(1);
    mesh.vertices
        .iter()
        .step_by(step)
        .map(|p| {
            Point3D::new(
                (p.x - cx) / max_dim,
                (p.y - cy) / max_dim,
                (p.z - cz) / max_dim,
            )
        })
        .collect()
}

fn normalized_tris(mesh: &Mesh) -> Vec<[Point3D; 3]> {
    if mesh.vertices.is_empty() || mesh.faces.is_empty() {
        return Vec::new();
    }
    let (min_pt, max_pt) = mesh.bounding_box();
    let cx = 0.5 * (min_pt.x + max_pt.x);
    let cy = 0.5 * (min_pt.y + max_pt.y);
    let cz = 0.5 * (min_pt.z + max_pt.z);
    let max_dim = (max_pt.x - min_pt.x)
        .max(max_pt.y - min_pt.y)
        .max(max_pt.z - min_pt.z)
        .max(1e-9);
    let norm = |p: Point3D| {
        Point3D::new(
            (p.x - cx) / max_dim,
            (p.y - cy) / max_dim,
            (p.z - cz) / max_dim,
        )
    };
    let mut tris = Vec::with_capacity(mesh.faces.len());
    for f in &mesh.faces {
        if f.len() < 3 {
            continue;
        }
        let a = norm(mesh.vertices[f[0]]);
        for i in 1..(f.len() - 1) {
            tris.push([a, norm(mesh.vertices[f[i]]), norm(mesh.vertices[f[i + 1]])]);
        }
    }
    tris
}

/// Exact squared distance from point `p` to triangle `[a, b, c]` (Ericson, Real-Time Collision Detection).
fn point_to_tri_dist_sq(p: Point3D, tri: &[Point3D; 3]) -> f64 {
    let (a, b, c) = (tri[0], tri[1], tri[2]);
    let ab = (b.x - a.x, b.y - a.y, b.z - a.z);
    let ac = (c.x - a.x, c.y - a.y, c.z - a.z);
    let ap = (p.x - a.x, p.y - a.y, p.z - a.z);
    let dot = |u: (f64, f64, f64), v: (f64, f64, f64)| u.0 * v.0 + u.1 * v.1 + u.2 * v.2;
    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return dot(ap, ap);
    }
    let bp = (p.x - b.x, p.y - b.y, p.z - b.z);
    let d3 = dot(ab, bp);
    let d4 = dot(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return dot(bp, bp);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        let q = (
            a.x + v * ab.0 - p.x,
            a.y + v * ab.1 - p.y,
            a.z + v * ab.2 - p.z,
        );
        return dot(q, q);
    }
    let cp = (p.x - c.x, p.y - c.y, p.z - c.z);
    let d5 = dot(ab, cp);
    let d6 = dot(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return dot(cp, cp);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        let q = (
            a.x + w * ac.0 - p.x,
            a.y + w * ac.1 - p.y,
            a.z + w * ac.2 - p.z,
        );
        return dot(q, q);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        let q = (
            b.x + w * (c.x - b.x) - p.x,
            b.y + w * (c.y - b.y) - p.y,
            b.z + w * (c.z - b.z) - p.z,
        );
        return dot(q, q);
    }
    let denom = 1.0 / (va + vb + vc).max(1e-18);
    let v = vb * denom;
    let w = vc * denom;
    let q = (
        a.x + ab.0 * v + ac.0 * w - p.x,
        a.y + ab.1 * v + ac.1 * w - p.y,
        a.z + ab.2 * v + ac.2 * w - p.z,
    );
    dot(q, q)
}

fn one_way_surface_dists(src_pts: &[Point3D], dst_tris: &[[Point3D; 3]]) -> (f64, f64, f64) {
    if src_pts.is_empty() || dst_tris.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    let mut dists = Vec::with_capacity(src_pts.len());
    let mut sum = 0.0;
    let mut max_d = 0.0f64;
    for &p in src_pts {
        let mut best = f64::MAX;
        for tri in dst_tris {
            let d2 = point_to_tri_dist_sq(p, tri);
            if d2 < best {
                best = d2;
            }
        }
        let dist = best.sqrt();
        sum += dist;
        max_d = max_d.max(dist);
        dists.push(dist);
    }
    dists.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let p95 = dists[((dists.len() as f64) * 0.95).floor() as usize % dists.len()];
    (sum / src_pts.len() as f64, p95, max_d)
}

/// Fast X-axis scanline parity voxelizer inside [-0.55, 0.55]^3.
fn voxelize_parity(tris: &[[Point3D; 3]], res: usize) -> Vec<bool> {
    let mut occ = vec![false; res * res * res];
    let lo = -0.55f64;
    let span = 1.10f64;
    let step = span / res as f64;
    let mut hits: Vec<f64> = Vec::new();
    for iy in 0..res {
        let py = lo + (iy as f64 + 0.5) * step;
        for iz in 0..res {
            let pz = lo + (iz as f64 + 0.5) * step;
            hits.clear();
            for tri in tris {
                let (a, b, c) = (tri[0], tri[1], tri[2]);
                let min_y = a.y.min(b.y).min(c.y);
                let max_y = a.y.max(b.y).max(c.y);
                if py < min_y || py > max_y {
                    continue;
                }
                let min_z = a.z.min(b.z).min(c.z);
                let max_z = a.z.max(b.z).max(c.z);
                if pz < min_z || pz > max_z {
                    continue;
                }
                // 2D barycentric in YZ plane
                let v0y = c.y - a.y;
                let v0z = c.z - a.z;
                let v1y = b.y - a.y;
                let v1z = b.z - a.z;
                let v2y = py - a.y;
                let v2z = pz - a.z;
                let denom = v0y * v1z - v1y * v0z;
                if denom.abs() < 1e-12 {
                    continue;
                }
                let inv = 1.0 / denom;
                let u = (v2y * v1z - v1y * v2z) * inv;
                let v = (v0y * v2z - v2y * v0z) * inv;
                if u >= 0.0 && v >= 0.0 && u + v <= 1.0 {
                    hits.push(a.x + u * (c.x - a.x) + v * (b.x - a.x));
                }
            }
            if hits.len() < 2 {
                continue;
            }
            hits.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let row = (iy * res + iz) * res;
            for pair in hits.chunks_exact(2) {
                let x0 = (((pair[0] - lo) / step).ceil() as isize).max(0) as usize;
                let x1 = (((pair[1] - lo) / step).floor() as isize).min((res - 1) as isize);
                if x1 >= x0 as isize {
                    for ix in x0..=(x1 as usize) {
                        occ[row + ix] = true;
                    }
                }
            }
        }
    }
    occ
}

fn volumetric_iou_pct(ref_tris: &[[Point3D; 3]], cand_tris: &[[Point3D; 3]]) -> f64 {
    let res = 24usize;
    let a = voxelize_parity(ref_tris, res);
    let b = voxelize_parity(cand_tris, res);
    let mut inter = 0usize;
    let mut union = 0usize;
    for i in 0..a.len() {
        if a[i] && b[i] {
            inter += 1;
        }
        if a[i] || b[i] {
            union += 1;
        }
    }
    if union == 0 {
        0.0
    } else {
        (inter as f64 / union as f64) * 100.0
    }
}

/// Compare two meshes in unit-height origin-centered space (% of model max dimension).
pub fn compare_meshes(reference: &Mesh, candidate: &Mesh) -> ComparisonReport {
    let ref_pts = normalized_sample_points(reference, 1500);
    let cand_pts = normalized_sample_points(candidate, 1500);
    let ref_tris = normalized_tris(reference);
    let cand_tris = normalized_tris(candidate);
    let (prec, p95_a, max_a) = one_way_surface_dists(&cand_pts, &ref_tris);
    let (rec, p95_b, max_b) = one_way_surface_dists(&ref_pts, &cand_tris);
    let fill_ref = reference.enclosed_volume_ratio();
    let fill_cand = candidate.enclosed_volume_ratio();
    let v_iou = volumetric_iou_pct(&ref_tris, &cand_tris);
    ComparisonReport {
        ref_vertices: reference.vertices.len(),
        ref_faces: reference.faces.len(),
        cand_vertices: candidate.vertices.len(),
        cand_faces: candidate.faces.len(),
        chamfer_mean_pct: 0.5 * (prec + rec) * 100.0,
        precision_mean_pct: prec * 100.0,
        recall_mean_pct: rec * 100.0,
        hausdorff_p95_pct: p95_a.max(p95_b) * 100.0,
        hausdorff_max_pct: max_a.max(max_b) * 100.0,
        fill_ratio_ref: fill_ref,
        fill_ratio_cand: fill_cand,
        fill_ratio_delta: fill_cand - fill_ref,
        volumetric_iou_pct: v_iou,
    }
}
