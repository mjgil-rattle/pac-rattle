//! Integration tests for the six-stage PAC Rattle certification pipeline.
//!
//! These drive the public library surface end to end: the pipeline must certify
//! a compliant asset, refuse every class of non-compliant asset with a
//! specific reason, and produce a certificate whose claims and signature hold.

mod common;

use common::{
    cube_mesh, default_spec, humanoid_mesh, noisy_humanoid_mesh, open_triangle, reference_pipeline,
    two_disjoint_boxes,
};
use pac_rattle::crypto_cert::PrattCertificate;

/// The audit parameters the reference pipeline is certified under.
const EPSILON: f64 = 0.08;
const DELTA: f64 = 0.05;
const ALPHA: f64 = 0.10;

fn certify(mesh: &pac_rattle::geom_mesh::Mesh) -> Result<PrattCertificate, String> {
    reference_pipeline()
        .verify_asset::<40, 20>("Paladin_Hero_01", mesh, EPSILON, DELTA, ALPHA, 420, 180)
        .map_err(|error| error.to_string())
}

#[test]
fn a_compliant_asset_is_certified_with_the_expected_claims() {
    let certificate = certify(&humanoid_mesh()).expect("the reference asset must verify");

    assert_eq!(certificate.claims.euler_characteristic, 2);
    assert!(certificate.claims.is_manifold);
    assert!((certificate.claims.height_mm - 1800.0).abs() < 1e-9);
    assert!((certificate.claims.width_mm - 500.0).abs() < 1e-9);
    assert!((certificate.claims.depth_mm - 300.0).abs() < 1e-9);
    assert!(certificate.claims.max_projection_error <= EPSILON);
    assert!(certificate.claims.max_deformation_strain <= EPSILON);
    assert!(certificate.claims.aesthetic_conformal_lower >= 0.70);
    assert!((certificate.claims.bradley_terry_win_prob - 0.70).abs() < 1e-12);
    assert_eq!(certificate.claims.epsilon, EPSILON);
    assert_eq!(certificate.claims.delta, DELTA);
    assert!(certificate.verify_signature());
}

#[test]
fn the_certificate_records_the_evaluator_and_the_asset_name() {
    let certificate = certify(&humanoid_mesh()).unwrap();
    assert_eq!(certificate.metadata.asset_name, "Paladin_Hero_01");
    assert_eq!(certificate.metadata.evaluator_id, "PAC_RATTLE_AN_TT_V2.0");
    assert!(certificate.metadata.hash_sha256.starts_with("SHA256_"));
    assert!(certificate.metadata.timestamp > 0);
}

#[test]
fn a_genus_one_asset_is_rejected_on_its_topology() {
    let error = certify(&two_disjoint_boxes()).unwrap_err();
    assert!(
        error.contains("Topological violation") && error.contains("expected 2"),
        "unexpected rejection reason: {}",
        error
    );
}

#[test]
fn an_open_surface_is_rejected_as_non_manifold() {
    let error = certify(&open_triangle()).unwrap_err();
    assert!(
        error.contains("Non-manifold geometry or open boundary holes detected"),
        "unexpected rejection reason: {}",
        error
    );
}

#[test]
fn an_asset_outside_the_measurement_tolerance_is_rejected() {
    let mut mesh = humanoid_mesh();
    // Stretch the mesh to 2400mm, well outside the 1780..1820mm tolerance.
    for vertex in mesh.vertices.iter_mut() {
        vertex.y *= 2400.0 / 1800.0;
    }

    let error = certify(&mesh).unwrap_err();
    assert!(
        error.contains("Height deviation"),
        "unexpected rejection reason: {}",
        error
    );
}

#[test]
fn a_mesh_with_a_dangling_face_index_is_rejected_without_panicking() {
    let mut mesh = humanoid_mesh();
    mesh.faces[0] = vec![0, 1, 2, 99];

    let error = certify(&mesh).unwrap_err();
    assert!(
        error.contains("Malformed mesh") && error.contains("does not address a vertex"),
        "unexpected rejection reason: {}",
        error
    );
}

#[test]
fn the_claims_are_deterministic_across_repeated_audits() {
    let first = certify(&humanoid_mesh()).unwrap();
    let second = certify(&humanoid_mesh()).unwrap();

    // The timestamp is wall-clock derived, so only the claims are reproducible.
    assert_eq!(
        first.claims.euler_characteristic,
        second.claims.euler_characteristic
    );
    assert_eq!(first.claims.is_manifold, second.claims.is_manifold);
    assert_eq!(first.claims.height_mm, second.claims.height_mm);
    assert_eq!(first.claims.width_mm, second.claims.width_mm);
    assert_eq!(first.claims.depth_mm, second.claims.depth_mm);
    assert_eq!(
        first.claims.max_projection_error,
        second.claims.max_projection_error
    );
    assert_eq!(
        first.claims.max_deformation_strain,
        second.claims.max_deformation_strain
    );
    assert_eq!(
        first.claims.aesthetic_conformal_lower,
        second.claims.aesthetic_conformal_lower
    );
    assert_eq!(
        first.claims.bradley_terry_win_prob,
        second.claims.bradley_terry_win_prob
    );
}

#[test]
fn generator_noise_stays_inside_the_certified_projection_tolerance() {
    let certificate = certify(&noisy_humanoid_mesh()).expect("the noisy asset must verify");
    assert!(certificate.claims.max_projection_error > 0.0);
    assert!(certificate.claims.max_projection_error <= EPSILON);
}

#[test]
fn a_tight_certificate_rejects_a_mesh_outside_the_spec() {
    // The cube is genus-0 and watertight but is nowhere near the humanoid spec.
    let error = certify(&cube_mesh(100.0)).unwrap_err();
    assert!(
        error.contains("Height deviation")
            || error.contains("Width deviation")
            || error.contains("Depth deviation"),
        "unexpected rejection reason: {}",
        error
    );
}

#[test]
fn the_certificate_round_trips_through_its_json_form() {
    let certificate = certify(&humanoid_mesh()).unwrap();
    let json = certificate.to_json().unwrap();
    let parsed: PrattCertificate = serde_json::from_str(&json).unwrap();

    assert_eq!(parsed.metadata.asset_name, certificate.metadata.asset_name);
    assert_eq!(parsed.metadata.timestamp, certificate.metadata.timestamp);
    assert_eq!(parsed.signature, certificate.signature);
    assert!(parsed.verify_signature());
}

#[test]
fn tampering_with_any_claim_breaks_the_signature() {
    let certificate = certify(&humanoid_mesh()).unwrap();

    let mut tampered = certificate.clone();
    tampered.claims.height_mm = 1.0;
    assert!(!tampered.verify_signature());

    let mut tampered = certificate.clone();
    tampered.claims.euler_characteristic = 4;
    assert!(!tampered.verify_signature());

    let mut tampered = certificate.clone();
    tampered.claims.is_manifold = false;
    assert!(!tampered.verify_signature());

    let mut tampered = certificate.clone();
    tampered.claims.max_projection_error = 99.0;
    assert!(!tampered.verify_signature());

    let mut tampered = certificate.clone();
    tampered.claims.max_deformation_strain = 99.0;
    assert!(!tampered.verify_signature());

    let mut tampered = certificate.clone();
    tampered.claims.aesthetic_conformal_lower = 0.0;
    assert!(!tampered.verify_signature());

    let mut tampered = certificate.clone();
    tampered.claims.bradley_terry_win_prob = 1.0;
    assert!(!tampered.verify_signature());

    let mut tampered = certificate.clone();
    tampered.claims.epsilon = 0.5;
    assert!(!tampered.verify_signature());

    let mut tampered = certificate.clone();
    tampered.claims.delta = 0.5;
    assert!(!tampered.verify_signature());

    let mut tampered = certificate.clone();
    tampered.metadata.asset_name = "Someone_Else".to_string();
    assert!(!tampered.verify_signature());

    let mut tampered = certificate.clone();
    tampered.metadata.hash_sha256 = "SHA256_deadbeef".to_string();
    assert!(!tampered.verify_signature());

    let mut tampered = certificate.clone();
    tampered.signature = "ED25519_SIG_0".to_string();
    assert!(!tampered.verify_signature());

    // The original is untouched by the tampering above.
    assert!(certificate.verify_signature());
}

#[test]
fn the_spec_verifier_reports_the_failing_dimension() {
    let spec = default_spec();
    assert!(spec.verify_mesh_dimensions(&humanoid_mesh()).is_ok());

    let mut mesh = humanoid_mesh();
    mesh.vertices[0].x = -400.0;
    let error = spec.verify_mesh_dimensions(&mesh).unwrap_err();
    assert!(
        error.contains("Width deviation"),
        "unexpected error: {}",
        error
    );
}
