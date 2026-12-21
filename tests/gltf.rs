//! Tests for the glTF binary reader.
//!
//! The corpus this reader has to cope with is real production glTF, so the
//! tests build small binaries rather than mocking the reader's internals.

use pac_rattle::gltf::{load_glb, GlbDocument, Mat4};

/// Builds a glTF binary with one quad, an optional node transform, and
/// optional extra JSON members.
fn build_glb(
    json_extra: &str,
    positions: &[[f32; 3]],
    indices: &[u16],
    node_extra: &str,
) -> Vec<u8> {
    // The binary chunk: positions as floats, then indices as unsigned shorts.
    let mut binary = Vec::new();
    for position in positions {
        for value in position {
            binary.extend_from_slice(&value.to_le_bytes());
        }
    }
    let index_offset = binary.len();
    for index in indices {
        binary.extend_from_slice(&index.to_le_bytes());
    }

    let json = format!(
        r#"{{
  "asset": {{"version": "2.0"}},
  "scene": 0,
  "scenes": [{{"nodes": [0]}}],
  "nodes": [{{"mesh": 0{}}}],
  "meshes": [{{"primitives": [{{"attributes": {{"POSITION": 0}}, "indices": 1, "mode": 4}}]}}],
  "accessors": [
    {{"bufferView": 0, "byteOffset": 0, "componentType": 5126, "type": "VEC3", "count": {}}},
    {{"bufferView": 1, "byteOffset": 0, "componentType": 5123, "type": "SCALAR", "count": {}}}
  ],
  "bufferViews": [
    {{"buffer": 0, "byteOffset": 0, "byteLength": {}}},
    {{"buffer": 0, "byteOffset": {}, "byteLength": {}}}
  ],
  "buffers": [{{"byteLength": {}}}]
{}}}"#,
        node_extra,
        positions.len(),
        indices.len(),
        positions.len() * 12,
        index_offset,
        indices.len() * 2,
        binary.len(),
        json_extra,
    );

    build_container(&json, &binary)
}

/// Assembles a glTF binary container from a JSON document and a binary chunk.
fn build_container(json: &str, binary: &[u8]) -> Vec<u8> {
    let mut json_bytes = json.as_bytes().to_vec();
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }
    let mut binary_bytes = binary.to_vec();
    while !binary_bytes.len().is_multiple_of(4) {
        binary_bytes.push(0);
    }

    let mut out = Vec::new();
    let total = 12 + 8 + json_bytes.len() + 8 + binary_bytes.len();
    out.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(binary_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    out.extend_from_slice(&binary_bytes);
    out
}

/// A quad in the z = 0 plane.
fn quad() -> (Vec<[f32; 3]>, Vec<u16>) {
    (
        vec![
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
        ],
        vec![0, 1, 2, 0, 2, 3],
    )
}

#[test]
fn a_quad_is_read_with_its_geometry_intact() {
    let (positions, indices) = quad();
    let bytes = build_glb("", &positions, &indices, "");
    let parts = load_glb(&bytes).expect("the binary must parse");

    assert_eq!(parts.len(), 1);
    let mesh = &parts[0].mesh;
    assert_eq!(mesh.vertices.len(), 4);
    assert_eq!(mesh.faces.len(), 2);
    assert_eq!(mesh.vertices[2].x, 10.0);
    assert_eq!(mesh.vertices[3].y, 10.0);
    assert_eq!(mesh.faces[0], vec![0, 1, 2]);
    assert_eq!(mesh.faces[1], vec![0, 2, 3]);
}

#[test]
fn the_node_transform_is_applied_to_the_positions() {
    let (positions, indices) = quad();
    let bytes = build_glb(
        "",
        &positions,
        &indices,
        r#", "translation": [100.0, 0.0, 5.0]"#,
    );
    let parts = load_glb(&bytes).unwrap();

    assert_eq!(parts[0].mesh.vertices[0].x, 100.0);
    assert_eq!(parts[0].mesh.vertices[0].z, 5.0);
    assert_eq!(parts[0].mesh.vertices[2].x, 110.0);
}

#[test]
fn a_scale_transform_is_applied_to_the_positions() {
    let (positions, indices) = quad();
    let bytes = build_glb("", &positions, &indices, r#", "scale": [2.0, 2.0, 2.0]"#);
    let parts = load_glb(&bytes).unwrap();

    assert_eq!(parts[0].mesh.vertices[2].x, 20.0);
    assert_eq!(parts[0].mesh.vertices[2].y, 20.0);
}

#[test]
fn a_file_that_is_not_a_glb_binary_is_rejected() {
    let error = load_glb(b"{\"asset\":{\"version\":\"2.0\"}}").unwrap_err();
    assert!(
        error.contains("magic number"),
        "unexpected error: {}",
        error
    );
}

#[test]
fn a_truncated_file_is_rejected() {
    let (positions, indices) = quad();
    let bytes = build_glb("", &positions, &indices, "");
    let error = load_glb(&bytes[..16]).unwrap_err();
    assert!(error.contains("too short"), "unexpected error: {}", error);
}

#[test]
fn a_draco_compressed_primitive_is_reported_by_name() {
    let (positions, indices) = quad();
    let extra = r#","extensions": {"KHR_draco_mesh_compression": {}}"#;
    // Inject the extension into the primitive.
    let json = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0}}],
"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1,"mode":4{}}}]}}],
"accessors":[{{"bufferView":0,"componentType":5126,"type":"VEC3","count":{}}},
{{"bufferView":1,"componentType":5123,"type":"SCALAR","count":{}}}],
"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":{}}},{{"buffer":0,"byteOffset":{},"byteLength":{}}}],
"buffers":[{{"byteLength":{}}}]}}"#,
        extra,
        positions.len(),
        indices.len(),
        positions.len() * 12,
        positions.len() * 12,
        indices.len() * 2,
        positions.len() * 12 + indices.len() * 2,
    );
    let mut binary = Vec::new();
    for position in &positions {
        for value in position {
            binary.extend_from_slice(&value.to_le_bytes());
        }
    }
    for index in &indices {
        binary.extend_from_slice(&index.to_le_bytes());
    }
    let mut json_bytes = json.into_bytes();
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }
    let mut binary_bytes = binary;
    while !binary_bytes.len().is_multiple_of(4) {
        binary_bytes.push(0);
    }
    let mut out = Vec::new();
    let total = 12 + 8 + json_bytes.len() + 8 + binary_bytes.len();
    out.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(binary_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    out.extend_from_slice(&binary_bytes);

    let error = load_glb(&out).unwrap_err();
    assert!(error.contains("Draco"), "unexpected error: {}", error);
}

#[test]
fn the_identity_transform_leaves_points_alone() {
    let identity = Mat4::identity();
    let point = pac_rattle::geom_mesh::Point3D::new(1.0, 2.0, 3.0);
    let moved = identity.transform_point(&point);
    assert_eq!((moved.x, moved.y, moved.z), (1.0, 2.0, 3.0));
}

#[test]
fn a_composed_transform_applies_the_parent_before_the_child() {
    let parent = Mat4::from_node(&serde_json::json!({ "translation": [10.0, 0.0, 0.0] }));
    let child = Mat4::from_node(&serde_json::json!({ "translation": [0.0, 5.0, 0.0] }));
    let world = parent.multiply(&child);
    let moved = world.transform_point(&pac_rattle::geom_mesh::Point3D::new(0.0, 0.0, 0.0));
    assert_eq!((moved.x, moved.y), (10.0, 5.0));
}

#[test]
fn a_document_without_nodes_is_reported() {
    let document = GlbDocument::parse(&build_container(
        r#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[]}]}"#,
        &[],
    ))
    .expect("the container itself parses");
    let error = document.scene_meshes().unwrap_err();
    assert!(error.contains("no nodes"), "unexpected error: {}", error);
}
