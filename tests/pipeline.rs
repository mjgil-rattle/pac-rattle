//! Integration tests for the six-stage PAC Rattle certification pipeline.
//!
//! These drive the public library surface end to end: the pipeline must certify
//! a compliant asset, refuse every class of non-compliant asset with a
//! specific reason, and produce a certificate whose claims and signature hold.

mod common;

use common::{
    cube_mesh, default_spec, hollow_open_cube, humanoid_mesh, noisy_humanoid_mesh, open_triangle,
    reference_pipeline, solid_box, two_disjoint_boxes,
};
use pac_rattle::core_stats::Interval;
use pac_rattle::crypto_cert::PrattCertificate;
use pac_rattle::geom_mesh::{MeasurementSpec, Mesh, Point3D};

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
    assert_eq!(certificate.metadata.evaluator_id, "PAC_RATTLE_AN_TT_V6.0");
    assert!(certificate.metadata.hash_sha256.starts_with("SHA256_"));
    assert_eq!(certificate.metadata.hash_sha256.len(), 7 + 64);
    assert!(certificate.metadata.timestamp > 0);
}

#[test]
fn the_certificate_hash_names_the_geometry_not_the_topology_counts() {
    // The noisy humanoid has the same vertex edge and face counts as the
    // reference one, so a hash of the counts would collide.
    let reference = certify(&humanoid_mesh()).unwrap();
    let noisy = certify(&noisy_humanoid_mesh()).unwrap();
    assert_eq!(
        reference.claims.euler_characteristic,
        noisy.claims.euler_characteristic
    );
    assert_ne!(
        reference.metadata.hash_sha256, noisy.metadata.hash_sha256,
        "two different meshes must not share a hash"
    );

    // And the same mesh always hashes the same way.
    let again = certify(&humanoid_mesh()).unwrap();
    assert_eq!(reference.metadata.hash_sha256, again.metadata.hash_sha256);
}

#[test]
fn the_certificate_carries_the_floor_it_was_certified_against() {
    let certificate = certify(&humanoid_mesh()).unwrap();
    assert_eq!(certificate.claims.min_volumetric_ratio, 0.40);
    assert!(certificate.claims.volumetric_ratio >= certificate.claims.min_volumetric_ratio);
}

/// A closed torus: genus 1, one shell.
fn torus(major: f64, minor: f64, rings: usize, sides: usize) -> Mesh {
    let mut vertices = Vec::new();
    for ring in 0..rings {
        let u = 2.0 * std::f64::consts::PI * ring as f64 / rings as f64;
        for side in 0..sides {
            let v = 2.0 * std::f64::consts::PI * side as f64 / sides as f64;
            let radius = major + minor * v.cos();
            vertices.push(Point3D::new(
                radius * u.cos(),
                minor * v.sin(),
                radius * u.sin(),
            ));
        }
    }
    let mut faces = Vec::new();
    for ring in 0..rings {
        for side in 0..sides {
            let a = ring * sides + side;
            let b = ((ring + 1) % rings) * sides + side;
            let c = ((ring + 1) % rings) * sides + (side + 1) % sides;
            let d = ring * sides + (side + 1) % sides;
            faces.push(vec![a, b, c, d]);
        }
    }
    Mesh { vertices, faces }
}

#[test]
fn a_genus_one_asset_is_rejected_on_its_topology() {
    // A torus: one shell, genus 1. The reference specification demands genus 0.
    let mesh = torus(300.0, 100.0, 24, 12);
    assert_eq!(mesh.genus(), Some(1));
    let error = certify(&mesh).unwrap_err();
    assert!(
        error.contains("Topological violation") && error.contains("genus 1"),
        "unexpected rejection reason: {}",
        error
    );
}

#[test]
fn a_spec_that_allows_a_genus_one_asset_accepts_the_torus() {
    // Raising the genus bound in the specification admits the same shape.
    let mut spec = default_spec();
    spec.max_genus = 1;
    spec.height_mm = Interval::new(0.0, 1000.0);
    spec.width_mm = Interval::new(0.0, 1000.0);
    spec.depth_mm = Interval::new(0.0, 1000.0);
    spec.min_volumetric_ratio = 0.0;
    let mut pipeline = reference_pipeline();
    pipeline.spec = spec;
    let mesh = torus(300.0, 100.0, 24, 12);
    // The torus needs its own front outline, not the humanoid's.
    let camera = pac_rattle::projection::CameraView::front();
    pipeline.reference_silhouettes = vec![pac_rattle::projection::Silhouette {
        camera: camera.clone(),
        boundary_points: mesh.vertices.iter().map(|v| camera.project(v)).collect(),
    }];
    let certificate = pipeline
        .verify_asset::<8, 4>("Torus", &mesh, 0.08, 0.05, 0.10, 420, 180)
        .expect("a torus should certify under a genus-1 specification");
    assert_eq!(certificate.claims.genus, 1);
    assert_eq!(certificate.claims.shells, 1);
}

#[test]
fn two_disjoint_boxes_are_rejected_as_two_shells() {
    let error = certify(&two_disjoint_boxes()).unwrap_err();
    assert!(
        error.contains("not a single connected component"),
        "unexpected rejection reason: {}",
        error
    );
}

#[test]
fn an_open_surface_is_rejected_as_non_manifold() {
    let error = certify(&open_triangle()).unwrap_err();
    assert!(
        error.contains("Non-manifold edge"),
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

/// A UV sphere, for the shape comparison.
fn uv_sphere(meridians: usize, bands: usize) -> pac_rattle::geom_mesh::Mesh {
    use pac_rattle::geom_mesh::Mesh;
    let radius = 250.0f64;
    let mut vertices = Vec::with_capacity(meridians * (bands - 1) + 2);
    for band in 1..bands {
        let phi = std::f64::consts::PI * band as f64 / bands as f64;
        let (sin_phi, cos_phi) = phi.sin_cos();
        for m in 0..meridians {
            let theta = 2.0 * std::f64::consts::PI * m as f64 / meridians as f64;
            vertices.push(Point3D::new(
                radius * sin_phi * theta.cos(),
                radius * cos_phi,
                radius * sin_phi * theta.sin(),
            ));
        }
    }
    let north = vertices.len();
    vertices.push(Point3D::new(0.0, radius, 0.0));
    let south = vertices.len();
    vertices.push(Point3D::new(0.0, -radius, 0.0));
    let ring = |band: usize, m: usize| band * meridians + (m % meridians);
    let mut faces = Vec::new();
    for m in 0..meridians {
        faces.push(vec![north, ring(0, m), ring(0, m + 1)]);
    }
    for band in 0..bands - 2 {
        for m in 0..meridians {
            faces.push(vec![
                ring(band, m),
                ring(band + 1, m),
                ring(band + 1, m + 1),
                ring(band, m + 1),
            ]);
        }
    }
    for m in 0..meridians {
        faces.push(vec![south, ring(bands - 2, m + 1), ring(bands - 2, m)]);
    }
    Mesh { vertices, faces }
}

#[test]
fn the_volumetric_contract_separates_a_hollow_body_from_a_solid_one() {
    // Both bodies are genus-0, watertight and dimensionally compliant, so
    // only the seventh contract tells them apart.
    let solid = solid_box();
    let hollow = hollow_open_cube();

    assert!(solid.verify_manifold_and_no_flaps().is_ok());
    assert!(hollow.verify_manifold_and_no_flaps().is_ok());
    assert_eq!(solid.euler_characteristic().0, 2);
    assert_eq!(hollow.euler_characteristic().0, 2);

    assert!(
        hollow.enclosed_volume_ratio() < solid.enclosed_volume_ratio(),
        "the hollow body must fill less of its box"
    );

    // A box-class specification: a solid box fills all of its bounding box.
    let box_spec = MeasurementSpec {
        height_mm: Interval::new(400.0, 600.0),
        width_mm: Interval::new(400.0, 600.0),
        depth_mm: Interval::new(400.0, 600.0),
        min_volumetric_ratio: 0.95,
        max_genus: 0,
        min_wall_thickness_mm: 0.0,
    };
    assert!(box_spec.verify_volumetric_integrity(&solid).is_ok());
    let error = box_spec.verify_volumetric_integrity(&hollow).unwrap_err();
    assert!(
        error.contains("Volumetric structural deficiency"),
        "unexpected error: {}",
        error
    );
}

#[test]
fn the_fill_ratio_is_a_property_of_the_shape_not_of_the_mesh() {
    // A tapered figure fills about 0.47 of its box and a sphere about 0.49,
    // while a hollow box fills 0.70. No single threshold separates a hollow
    // cheat from a legitimate shape, which is why the floor belongs to the
    // asset specification rather than to the library.
    let humanoid = humanoid_mesh();
    let sphere = uv_sphere(16, 8);
    let hollow = hollow_open_cube();
    let solid = solid_box();

    assert!(humanoid.enclosed_volume_ratio() < 0.50);
    assert!(sphere.enclosed_volume_ratio() < 0.55);
    assert!(hollow.enclosed_volume_ratio() > humanoid.enclosed_volume_ratio());
    assert!((solid.enclosed_volume_ratio() - 1.0).abs() < 1e-12);
}

#[test]
fn the_reference_humanoid_still_certifies_under_the_seventh_contract() {
    let certificate = certify(&humanoid_mesh()).expect("the reference asset must verify");
    assert!(certificate.claims.volumetric_ratio > 0.40);
    assert!(certificate.claims.peak_strain_ceiling > certificate.claims.epsilon);
}

#[test]
fn a_flap_is_rejected_even_though_its_euler_characteristic_is_two() {
    let mut mesh = solid_box();
    let base = mesh.vertices.len();
    mesh.vertices.push(Point3D::new(0.0, 100.0, 0.0));
    mesh.vertices.push(Point3D::new(100.0, 100.0, 0.0));
    mesh.faces.push(vec![4, 5, base + 1, base]);

    assert_eq!(mesh.euler_characteristic().0, 2);
    let error = certify(&mesh).unwrap_err();
    assert!(
        error.contains("Non-manifold edge"),
        "unexpected rejection reason: {}",
        error
    );
}

#[test]
fn a_self_intersecting_asset_is_rejected() {
    // A cube with one vertex pushed through the far side: still watertight,
    // consistently wound and chi = 2, so only the self-intersection contract
    // can catch it.
    let mut mesh = solid_box();
    mesh.vertices[0] = Point3D::new(300.0, 200.0, 200.0);
    assert_eq!(mesh.euler_characteristic().0, 2);
    assert!(mesh.verify_manifold_and_no_flaps().is_ok());

    let error = certify(&mesh).unwrap_err();
    assert!(
        error.contains("Self-intersection"),
        "unexpected rejection reason: {}",
        error
    );
}

#[test]
fn a_wall_thickness_floor_rejects_a_thin_walled_asset() {
    // The hollow block's walls are 100mm; a 150mm floor must reject it, and
    // the solid block (500mm) must pass the same floor.
    let mut spec = default_spec();
    spec.height_mm = Interval::new(0.0, 2000.0);
    spec.width_mm = Interval::new(0.0, 2000.0);
    spec.depth_mm = Interval::new(0.0, 2000.0);
    spec.min_volumetric_ratio = 0.0;
    spec.min_wall_thickness_mm = 150.0;

    let hollow = hollow_open_cube();
    let error = spec.verify_wall_thickness(&hollow).unwrap_err();
    assert!(
        error.contains("Wall thickness deficiency"),
        "unexpected rejection reason: {}",
        error
    );

    let solid = solid_box();
    assert!(spec.verify_wall_thickness(&solid).is_ok());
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
