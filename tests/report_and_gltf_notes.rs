use pac_rattle::geom_mesh::{Mesh, Point3D};
use pac_rattle::report::{compare_meshes, inspect_mesh};
use std::path::Path;
use std::process::Command;

fn cube(scale: f64, ox: f64) -> Mesh {
    let vertices = vec![
        Point3D::new(ox, 0.0, 0.0),
        Point3D::new(ox + scale, 0.0, 0.0),
        Point3D::new(ox + scale, scale, 0.0),
        Point3D::new(ox, scale, 0.0),
        Point3D::new(ox, 0.0, scale),
        Point3D::new(ox + scale, 0.0, scale),
        Point3D::new(ox + scale, scale, scale),
        Point3D::new(ox, scale, scale),
    ];
    let faces = vec![
        vec![0, 2, 1],
        vec![0, 3, 2],
        vec![4, 5, 6],
        vec![4, 6, 7],
        vec![0, 1, 5],
        vec![0, 5, 4],
        vec![2, 3, 7],
        vec![2, 7, 6],
        vec![0, 4, 7],
        vec![0, 7, 3],
        vec![1, 2, 6],
        vec![1, 6, 5],
    ];
    Mesh { vertices, faces }
}

#[test]
fn report_counts_two_watertight_shells_without_aborting() {
    let a = cube(1.0, 0.0);
    let b = cube(1.0, 5.0);
    let mut vertices = a.vertices.clone();
    vertices.extend(b.vertices.clone());
    let mut faces = a.faces.clone();
    for f in &b.faces {
        faces.push(f.iter().map(|i| i + 8).collect());
    }
    let mesh = Mesh { vertices, faces };
    let rep = inspect_mesh(&mesh);
    assert_eq!(rep.shells, 2);
    assert_eq!(rep.boundary_edges, 0);
    assert_eq!(rep.nonmanifold_edges, 0);
    assert!(rep.watertight);
    assert_eq!(rep.shell_summary.total_shells, 2);
    assert_eq!(rep.shell_summary.watertight_shells, 2);
    assert_eq!(rep.shell_summary.genus_zero_shells, 2);
}

#[test]
fn compare_identical_cubes_has_zero_chamfer_and_full_fill() {
    let a = cube(2.0, 0.0);
    let b = cube(1.0, 10.0); // shifted and scaled identically in normalized space
    let cmp = compare_meshes(&a, &b);
    assert!(
        cmp.chamfer_mean_pct < 0.01,
        "expected ~0, got {}",
        cmp.chamfer_mean_pct
    );
    assert!(
        cmp.hausdorff_max_pct < 0.01,
        "expected ~0, got {}",
        cmp.hausdorff_max_pct
    );
    assert!(cmp.fill_ratio_delta.abs() < 1e-6);
}

#[test]
fn cli_report_and_compare_work_with_json() {
    let bin = env!("CARGO_BIN_EXE_pac-rattle-verify");
    let Ok(sample_glb_path) = std::env::var("PAC_RATTLE_SAMPLE_GLB") else {
        return;
    };
    let sample_glb = Path::new(&sample_glb_path);
    if !sample_glb.exists() {
        return;
    }
    let out = Command::new(bin)
        .args(["report", sample_glb.to_str().unwrap(), "--json"])
        .output()
        .expect("run report");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let val: serde_json::Value = serde_json::from_slice(&out.stdout).expect("valid json");
    assert!(val["shell_summary"]["total_shells"].as_u64().unwrap() > 1);
    let notes = val["import_notes"].as_array().unwrap();
    assert!(
        notes
            .iter()
            .any(|n| n.as_str().unwrap_or("").contains("skin")),
        "expected skin warning note in {:?}",
        notes
    );
}

#[test]
fn report_flags_micro_shells_and_largest_shell_share() {
    // 1 large shell with 204 faces? Build 201 separate tiny? No, duplicate 20 cubes? Wait: simpler, 1 shell with 210 triangles?
    // Even simpler: use one big box subdivided into 20x10? No: put 1 big cube (12 faces) + 1 tiny? 12/(12+12)=50% > 0.5%!
    // So construct 250 faces? Build a simple grid-prism shell with 220 faces + 1 tiny 12-face cube (12/232 = 5.1% -> still >0.5%)
    // Use a 2500-face? Actually build a strip-cylinder of 1200 segments = 2400 faces + 12-face micro cube (12/2412 = 0.497% < 0.5%!)
    let mut vertices = Vec::new();
    let mut faces = Vec::new();
    let segs = 1200usize;
    for i in 0..segs {
        let a = (i as f64 / segs as f64) * std::f64::consts::TAU;
        vertices.push(Point3D::new(a.cos(), 0.0, a.sin()));
        vertices.push(Point3D::new(a.cos(), 1.0, a.sin()));
    }
    for i in 0..segs {
        let j = (i + 1) % segs;
        let b0 = i * 2;
        let t0 = b0 + 1;
        let b1 = j * 2;
        let t1 = b1 + 1;
        faces.push(vec![b0, b1, t1]);
        faces.push(vec![b0, t1, t0]);
    }
    let base_v = vertices.len();
    let micro = cube(0.01, 5.0);
    vertices.extend(micro.vertices);
    for f in micro.faces {
        faces.push(f.into_iter().map(|i| i + base_v).collect());
    }
    let rep = inspect_mesh(&Mesh { vertices, faces });
    assert_eq!(rep.shell_summary.total_shells, 2);
    assert_eq!(rep.shell_summary.micro_shells, 1);
    assert!(rep.shell_summary.largest_shell_face_pct > 99.0);
}

#[test]
fn compare_uses_triangle_surface_distance_and_volumetric_iou() {
    // Same unit cube, except candidate adds a face-center vertex on every face
    // so vertex-only distance is nonzero while true point-to-triangle distance is 0.
    let a = cube(1.0, 0.0);
    let mut b = cube(1.0, 0.0);
    // Replace top face [2,3,7],[2,7,6] with 4 triangles meeting at (0.5, 1.0, 0.5)
    b.vertices.push(Point3D::new(0.5, 1.0, 0.5));
    let c = b.vertices.len() - 1;
    b.faces
        .retain(|f| !(f == &vec![2, 3, 7] || f == &vec![2, 7, 6]));
    b.faces.push(vec![2, 3, c]);
    b.faces.push(vec![3, 7, c]);
    b.faces.push(vec![7, 6, c]);
    b.faces.push(vec![6, 2, c]);

    let cmp = compare_meshes(&a, &b);
    assert!(
        cmp.chamfer_mean_pct < 0.05,
        "expected ~0 triangle distance, got {}",
        cmp.chamfer_mean_pct
    );
    assert!(
        cmp.hausdorff_max_pct < 0.05,
        "expected ~0 max triangle distance, got {}",
        cmp.hausdorff_max_pct
    );
    assert!(
        cmp.volumetric_iou_pct > 95.0,
        "expected ~100% vol IoU, got {}",
        cmp.volumetric_iou_pct
    );
}

#[test]
fn metadata_notes_reports_color0_attribute() {
    // Minimal GLB with POSITION + COLOR_0
    let pos: [f32; 9] = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    let col: [f32; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    let mut bin = Vec::new();
    for v in pos {
        bin.extend_from_slice(&v.to_le_bytes());
    }
    for v in col {
        bin.extend_from_slice(&v.to_le_bytes());
    }
    let json = serde_json::json!({
        "asset": { "version": "2.0" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [{ "mesh": 0 }],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0, "COLOR_0": 1 } }] }],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" },
            { "bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC3" }
        ],
        "bufferViews": [
            { "buffer": 0, "byteOffset": 0, "byteLength": 36 },
            { "buffer": 0, "byteOffset": 36, "byteLength": 36 }
        ],
        "buffers": [{ "byteLength": 72 }]
    });
    let mut jb = serde_json::to_vec(&json).unwrap();
    while !jb.len().is_multiple_of(4) {
        jb.push(b' ');
    }
    let mut glb = Vec::new();
    glb.extend_from_slice(&0x46546C67u32.to_le_bytes());
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&((12 + 8 + jb.len() + 8 + bin.len()) as u32).to_le_bytes());
    glb.extend_from_slice(&(jb.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x4E4F534Au32.to_le_bytes());
    glb.extend_from_slice(&jb);
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x004E4942u32.to_le_bytes());
    glb.extend_from_slice(&bin);

    let (_meshes, notes) = pac_rattle::gltf::load_glb_with_notes(&glb).expect("parse glb");
    assert!(
        notes.iter().any(|n| n.contains("COLOR_0")),
        "expected COLOR_0 note in {:?}",
        notes
    );
}
