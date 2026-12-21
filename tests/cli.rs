//! End-to-end tests for the `pac-rattle-verify` command line tool.
//!
//! These drive the real binary as a subprocess so that argument parsing, file
//! I/O, exit codes, and the signed certificate round trip are all covered.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Creates a unique scratch directory for one test.
fn scratch_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pac-rattle-verify-tests-{}", name));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("scratch directory must be creatable");
    dir
}

/// Runs the CLI binary with the given arguments.
fn run_cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_pac-rattle-verify"))
        .args(args)
        .output()
        .expect("the pac-rattle-verify binary must be executable")
}

#[test]
fn help_lists_every_command() {
    let output = run_cli(&["help"]);
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    for expected in ["inspect", "verify", "audit", "generate-sample"] {
        assert!(
            stdout.contains(expected),
            "help output is missing '{}': {}",
            expected,
            stdout
        );
    }
}

#[test]
fn an_unknown_command_fails_with_usage() {
    let output = run_cli(&["frobnicate"]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Unknown command"), "stderr was: {}", stderr);
}

#[test]
fn generate_sample_writes_a_loadable_mesh() {
    let dir = scratch_dir("generate-sample");
    let mesh_path = dir.join("sample_humanoid.json");
    let output = run_cli(&["generate-sample", mesh_path.to_str().unwrap()]);
    assert!(
        output.status.success(),
        "stderr was: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let content = fs::read_to_string(&mesh_path).expect("the sample mesh must be written");
    let mesh: pac_rattle::geom_mesh::Mesh =
        serde_json::from_str(&content).expect("the sample mesh must be valid JSON");
    assert_eq!(mesh.vertices.len(), 12);
    assert_eq!(mesh.faces.len(), 10);
    assert_eq!(mesh.euler_characteristic().0, 2);
    assert!(mesh.is_watertight_manifold());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn audit_signs_a_certificate_that_verifies() {
    let dir = scratch_dir("audit");
    let mesh_path = dir.join("sample_humanoid.json");
    let cert_path = dir.join("paladin.pratt");

    let output = run_cli(&["generate-sample", mesh_path.to_str().unwrap()]);
    assert!(output.status.success());

    let output = run_cli(&[
        "audit",
        mesh_path.to_str().unwrap(),
        cert_path.to_str().unwrap(),
    ]);
    assert!(
        output.status.success(),
        "audit failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(cert_path.is_file(), "the certificate must be written");

    // The certificate must carry the asset name derived from the mesh file stem.
    let content = fs::read_to_string(&cert_path).unwrap();
    let cert: pac_rattle::crypto_cert::PrattCertificate = serde_json::from_str(&content).unwrap();
    assert_eq!(cert.metadata.asset_name, "sample_humanoid");
    assert!(cert.verify_signature());
    assert_eq!(cert.claims.euler_characteristic, 2);
    assert!(cert.claims.is_manifold);

    // A freshly issued certificate must satisfy every PAC claim.
    let output = run_cli(&["verify", cert_path.to_str().unwrap()]);
    assert!(
        output.status.success(),
        "verify failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("VERIFICATION SUCCESS"),
        "verify stdout was: {}",
        stdout
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn inspect_reports_the_certificate_claims() {
    let dir = scratch_dir("inspect");
    let mesh_path = dir.join("sample_humanoid.json");
    let cert_path = dir.join("paladin.pratt");

    assert!(run_cli(&["generate-sample", mesh_path.to_str().unwrap()])
        .status
        .success());
    assert!(run_cli(&[
        "audit",
        mesh_path.to_str().unwrap(),
        cert_path.to_str().unwrap(),
    ])
    .status
    .success());

    let output = run_cli(&["inspect", cert_path.to_str().unwrap()]);
    assert!(
        output.status.success(),
        "inspect failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("PAC RATTLE CERTIFICATE INSPECTOR"));
    assert!(stdout.contains("sample_humanoid"));
    assert!(stdout.contains("Euler Characteristic"));
    assert!(stdout.contains("500.0mm x 1800.0mm x 300.0mm"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn verify_rejects_a_tampered_certificate() {
    let dir = scratch_dir("tamper");
    let mesh_path = dir.join("sample_humanoid.json");
    let cert_path = dir.join("paladin.pratt");

    assert!(run_cli(&["generate-sample", mesh_path.to_str().unwrap()])
        .status
        .success());
    assert!(run_cli(&[
        "audit",
        mesh_path.to_str().unwrap(),
        cert_path.to_str().unwrap(),
    ])
    .status
    .success());

    // Tamper with a claim so the signature no longer matches the payload.
    let content = fs::read_to_string(&cert_path).unwrap();
    let mut cert: pac_rattle::crypto_cert::PrattCertificate =
        serde_json::from_str(&content).unwrap();
    cert.claims.height_mm = 1.0;
    fs::write(&cert_path, serde_json::to_string_pretty(&cert).unwrap()).unwrap();

    let output = run_cli(&["verify", cert_path.to_str().unwrap()]);
    assert!(
        !output.status.success(),
        "a tampered certificate must not verify"
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("INVALID or TAMPERED"),
        "verify stdout was: {}",
        stdout
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn audit_rejects_a_mesh_that_violates_the_contract() {
    let dir = scratch_dir("rejects");
    let mesh_path = dir.join("broken.json");
    let cert_path = dir.join("broken.pratt");

    // A single open triangle is neither watertight nor genus-0.
    let broken = r#"{
      "vertices": [
        {"x": 0.0, "y": 0.0, "z": 0.0},
        {"x": 100.0, "y": 0.0, "z": 0.0},
        {"x": 100.0, "y": 100.0, "z": 0.0},
        {"x": 0.0, "y": 100.0, "z": 0.0}
      ],
      "faces": [[0, 1, 2]]
    }"#;
    fs::write(&mesh_path, broken).unwrap();

    let output = run_cli(&[
        "audit",
        mesh_path.to_str().unwrap(),
        cert_path.to_str().unwrap(),
    ]);
    assert!(
        !output.status.success(),
        "a defective mesh must not be certified"
    );
    assert!(
        !Path::new(&cert_path).exists(),
        "no certificate may be written for a rejected asset"
    );

    let _ = fs::remove_dir_all(&dir);
}
