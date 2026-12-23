use pac_rattle::gltf::{load_glb_with_notes, GlbDocument};
use serde_json::json;

fn build_glb(gltf: &serde_json::Value, bin: &[u8]) -> Vec<u8> {
    let mut jb = serde_json::to_vec(gltf).unwrap();
    while !jb.len().is_multiple_of(4) {
        jb.push(b' ');
    }
    let mut bb = bin.to_vec();
    while !bb.len().is_multiple_of(4) {
        bb.push(0);
    }
    let total = 12 + 8 + jb.len() + 8 + bb.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(jb.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&jb);
    out.extend_from_slice(&(bb.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bb);
    out
}

#[test]
fn linear_blend_skinning_moves_vertex_by_joint_transform() {
    // One triangle at (0,0,0), (1,0,0), (0,1,0) bound 100% to joint 0 (node 1),
    // which is translated by (+10, 0, 0) while its IBM is identity.
    // The mesh node (node 0) itself sits at (+99, 0, 0), which MUST be ignored per glTF 2.0 spec.
    let mut bin = Vec::new();
    let pos_off = bin.len();
    for v in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        bin.extend_from_slice(&v.to_le_bytes());
    }
    let jnt_off = bin.len();
    // 3 vertices * 4 u16 = 24 bytes (all bound to joint 0)
    for _ in 0..12 {
        bin.extend_from_slice(&0u16.to_le_bytes());
    }
    let wgt_off = bin.len();
    for _ in 0..3 {
        for w in [1.0f32, 0.0, 0.0, 0.0] {
            bin.extend_from_slice(&w.to_le_bytes());
        }
    }
    let ibm_off = bin.len();
    let ident: [f32; 16] = [
        1.0, 0.0, 0.0, 0.0, //
        0.0, 1.0, 0.0, 0.0, //
        0.0, 0.0, 1.0, 0.0, //
        0.0, 0.0, 0.0, 1.0,
    ];
    for f in ident {
        bin.extend_from_slice(&f.to_le_bytes());
    }

    let gltf = json!({
        "asset": { "version": "2.0" },
        "scene": 0,
        "scenes": [{ "nodes": [0, 1] }],
        "nodes": [
            { "name": "SkinnedMesh", "mesh": 0, "skin": 0, "translation": [99.0, 0.0, 0.0] },
            { "name": "Bone0", "translation": [10.0, 2.0, 0.0] }
        ],
        "skins": [{ "joints": [1], "inverseBindMatrices": 3 }],
        "meshes": [{
            "primitives": [{
                "attributes": { "POSITION": 0, "JOINTS_0": 1, "WEIGHTS_0": 2 }
            }]
        }],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" },
            { "bufferView": 1, "componentType": 5123, "count": 3, "type": "VEC4" },
            { "bufferView": 2, "componentType": 5126, "count": 3, "type": "VEC4" },
            { "bufferView": 3, "componentType": 5126, "count": 1, "type": "MAT4" }
        ],
        "bufferViews": [
            { "buffer": 0, "byteOffset": pos_off, "byteLength": 36 },
            { "buffer": 0, "byteOffset": jnt_off, "byteLength": 24 },
            { "buffer": 0, "byteOffset": wgt_off, "byteLength": 48 },
            { "buffer": 0, "byteOffset": ibm_off, "byteLength": 64 }
        ],
        "buffers": [{ "byteLength": bin.len() }]
    });

    let bytes = build_glb(&gltf, &bin);
    let (meshes, notes) = load_glb_with_notes(&bytes).expect("load skinned glb");
    assert_eq!(meshes.len(), 1);
    let p0 = meshes[0].mesh.vertices[0];
    assert!(
        (p0.x - 10.0).abs() < 1e-5 && (p0.y - 2.0).abs() < 1e-5 && p0.z.abs() < 1e-5,
        "expected vertex at (10,2,0), got ({},{},{})",
        p0.x,
        p0.y,
        p0.z
    );
    assert!(
        notes.iter().any(|n| n.contains("skinning applied")),
        "unexpected notes: {notes:?}"
    );
}

#[test]
fn g_root_auto_leveling_inverts_root_quat_onto_parent() {
    let mut bin = Vec::new();
    for v in [0.0f32, 1.0, 0.0, 1.0, 1.0, 0.0, 0.0, 2.0, 0.0] {
        bin.extend_from_slice(&v.to_le_bytes());
    }
    let s = std::f32::consts::FRAC_1_SQRT_2;
    // Parent Armature rotated +90 deg around X and shifted by (5,6,7);
    // child G_root rotated -90 deg around X. Leveling sets Armature quat = inv(G_root.quat) = +90 deg X
    // and zeroes Armature translation.
    let gltf = json!({
        "asset": { "version": "2.0" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [
            { "name": "Armature", "children": [1, 2], "translation": [5.0, 6.0, 7.0], "rotation": [0.0, 0.0, 0.0, 1.0] },
            { "name": "G_root", "rotation": [-s, 0.0, 0.0, s] },
            { "name": "Body", "mesh": 0 }
        ],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 } }] }],
        "accessors": [{ "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" }],
        "bufferViews": [{ "buffer": 0, "byteOffset": 0, "byteLength": 36 }],
        "buffers": [{ "byteLength": bin.len() }]
    });

    let bytes = build_glb(&gltf, &bin);
    let doc = GlbDocument::parse(&bytes).expect("parse glb");
    let meshes = doc.scene_meshes_leveled().expect("leveled meshes");
    let p0 = meshes[0].mesh.vertices[0];
    // (0, 1, 0) rotated +90 deg around X -> (0, 0, 1), translation zeroed.
    assert!(
        p0.x.abs() < 1e-4 && p0.y.abs() < 1e-4 && (p0.z - 1.0).abs() < 1e-4,
        "expected leveled vertex at (0,0,1), got ({},{},{})",
        p0.x,
        p0.y,
        p0.z
    );
}
