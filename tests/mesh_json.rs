//! Tests for the mesh JSON format the Phase 5 CLI reads and writes.

mod common;

use common::{cube_mesh, humanoid_mesh, open_triangle};
use pac_rattle::geom_mesh::Mesh;

/// Parses a mesh and reports the serde error message.
fn parse_error(payload: &str) -> String {
    serde_json::from_str::<Mesh>(payload)
        .unwrap_err()
        .to_string()
}

#[test]
fn a_mesh_round_trips_through_json_without_loss() {
    let mesh = humanoid_mesh();
    let json = serde_json::to_string_pretty(&mesh).unwrap();
    let parsed: Mesh = serde_json::from_str(&json).unwrap();

    assert_eq!(parsed.vertices.len(), mesh.vertices.len());
    assert_eq!(parsed.faces.len(), mesh.faces.len());
    for (before, after) in mesh.vertices.iter().zip(parsed.vertices.iter()) {
        assert_eq!(before.x, after.x);
        assert_eq!(before.y, after.y);
        assert_eq!(before.z, after.z);
    }
    for (before, after) in mesh.faces.iter().zip(parsed.faces.iter()) {
        assert_eq!(before, after);
    }
}

#[test]
fn a_round_tripped_mesh_keeps_its_topology_and_measurements() {
    let mesh = humanoid_mesh();
    let json = serde_json::to_string(&mesh).unwrap();
    let parsed: Mesh = serde_json::from_str(&json).unwrap();

    assert_eq!(
        parsed.euler_characteristic(),
        mesh.euler_characteristic(),
        "topology changed across the JSON round trip"
    );
    assert!(parsed.is_watertight_manifold());
    assert_eq!(parsed.bounding_box().0, mesh.bounding_box().0);
    assert_eq!(parsed.bounding_box().1, mesh.bounding_box().1);
}

#[test]
fn the_serialized_form_is_readable_and_stable() {
    let json = serde_json::to_string_pretty(&humanoid_mesh()).unwrap();
    assert!(json.contains("\"vertices\""));
    assert!(json.contains("\"faces\""));
    assert!(json.contains("\"x\""));
    assert_eq!(
        json,
        serde_json::to_string_pretty(&humanoid_mesh()).unwrap()
    );
}

#[test]
fn malformed_payloads_are_rejected_with_a_readable_error() {
    for payload in [
        "",
        "not json",
        "{}",
        "[]",
        "{\"vertices\": []}",
        "{\"vertices\": [{\"x\": 0.0, \"y\": 0.0}], \"faces\": []}",
        "{\"vertices\": \"nope\", \"faces\": []}",
        "{\"vertices\": [], \"faces\": \"nope\"}",
        "{\"vertices\": [], \"faces\": [[0, \"nope\"]]}",
    ] {
        let error = parse_error(payload);
        assert!(
            !error.is_empty(),
            "malformed payload {:?} produced an empty error",
            payload
        );
    }
}

#[test]
fn a_dangling_face_index_is_a_semantic_error_rather_than_a_parse_error() {
    // Serde validates the shape of the payload, not the meaning of the face
    // indices. A dangling index parses cleanly and is caught by the mesh
    // helper, which is what the pipeline consults before auditing.
    let payload = "{\"vertices\": [{\"x\": 0.0, \"y\": 0.0, \"z\": 0.0}], \"faces\": [[0, 1]]}";
    let mesh: Mesh = serde_json::from_str(payload).expect("the shape is valid");
    assert_eq!(mesh.invalid_face_index(), Some(1));
}

#[test]
fn a_missing_vertex_coordinate_is_rejected() {
    let error = parse_error("{\"vertices\": [{\"x\": 0.0, \"y\": 0.0}], \"faces\": []}");
    assert!(
        error.contains("missing field") || error.contains("z"),
        "unexpected error: {}",
        error
    );
}

#[test]
fn an_empty_mesh_is_representable_and_has_a_degenerate_box() {
    let mesh = Mesh {
        vertices: Vec::new(),
        faces: Vec::new(),
    };
    let json = serde_json::to_string(&mesh).unwrap();
    let parsed: Mesh = serde_json::from_str(&json).unwrap();
    assert!(parsed.vertices.is_empty());
    assert_eq!(parsed.bounding_box().0, parsed.bounding_box().1);
}

#[test]
fn a_dangling_face_index_is_detected_by_the_mesh_helper() {
    let mut mesh = humanoid_mesh();
    assert_eq!(mesh.invalid_face_index(), None);

    mesh.faces[2] = vec![0, 1, 2, 12];
    assert_eq!(mesh.invalid_face_index(), Some(12));

    let mut mesh = humanoid_mesh();
    mesh.faces[0] = vec![0, 1, 2, 3, 40];
    assert_eq!(mesh.invalid_face_index(), Some(40));
}

#[test]
fn the_generated_sample_shape_matches_the_shared_fixture() {
    // The CLI's `generate-sample` and the test fixtures describe the same shell.
    let json = serde_json::to_string(&humanoid_mesh()).unwrap();
    let parsed: Mesh = serde_json::from_str(&json).unwrap();
    let (chi, v, e, f) = parsed.euler_characteristic();
    assert_eq!((chi, v, e, f), (2, 12, 20, 10));
}

#[test]
fn meshes_with_different_shapes_keep_distinct_measurements() {
    let small = cube_mesh(50.0);
    let large = cube_mesh(500.0);
    let small_box = small.bounding_box();
    let large_box = large.bounding_box();
    assert!((small_box.1.x - small_box.0.x - 50.0).abs() < 1e-9);
    assert!((large_box.1.x - large_box.0.x - 500.0).abs() < 1e-9);
}

#[test]
fn an_open_surface_round_trips_while_remaining_open() {
    let mesh = open_triangle();
    let json = serde_json::to_string(&mesh).unwrap();
    let parsed: Mesh = serde_json::from_str(&json).unwrap();
    assert!(!parsed.is_watertight_manifold());
    assert_eq!(parsed.faces.len(), 1);
}
