//! End-to-end tests for the `pac-rattle-verify` command line tool.
//!
//! These drive the real binary as a subprocess so that argument parsing, file
//! I/O, exit codes, and the signed certificate round trip are all covered.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

mod common;

use pac_rattle::crypto_cert::{PrattCertificate, VerificationClaims};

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

/// A mutation applied to a certificate's claims.
type ClaimMutation = Box<dyn Fn(&mut VerificationClaims)>;

/// The claims of a healthy certificate, used to build forged test certificates.
fn healthy_claims() -> VerificationClaims {
    VerificationClaims {
        euler_characteristic: 2,
        is_manifold: true,
        height_mm: 1800.0,
        width_mm: 500.0,
        depth_mm: 300.0,
        max_projection_error: 0.0,
        max_deformation_strain: 0.0427,
        aesthetic_conformal_lower: 0.74,
        bradley_terry_win_prob: 0.70,
        epsilon: 0.08,
        delta: 0.05,
        volumetric_ratio: 0.47,
        peak_strain_ceiling: 0.12,
        min_volumetric_ratio: 0.40,
        genus: 0,
        shells: 1,
        boundary_edges: 0,
        nonmanifold_edges: 0,
        min_wall_thickness_mm: 300.0,
    }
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
fn the_help_flags_all_print_the_same_usage() {
    for flag in ["help", "-h", "--help"] {
        let output = run_cli(&[flag]);
        assert!(output.status.success(), "{} should succeed", flag);
        assert!(String::from_utf8_lossy(&output.stdout).contains("Usage:"));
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
fn running_with_no_arguments_fails_with_usage() {
    let output = run_cli(&[]);
    assert!(!output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Usage:"), "stdout was: {}", stdout);
}

#[test]
fn every_command_reports_its_missing_arguments() {
    for (command, expected) in [
        ("inspect", "inspect <file.pratt>"),
        ("verify", "verify <file.pratt>"),
        ("audit", "audit <mesh> <out.pratt>"),
        ("generate-sample", "generate-sample <mesh.json>"),
    ] {
        let output = run_cli(&[command]);
        assert!(!output.status.success(), "{} should fail", command);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains(expected),
            "{} usage was missing '{}': {}",
            command,
            expected,
            stderr
        );
    }
}

#[test]
fn a_gltf_binary_is_audited_end_to_end() {
    let dir = scratch_dir("gltf");
    let model_path = dir.join("box.glb");
    let cert_path = dir.join("box.pratt");
    fs::write(&model_path, common::box_glb()).unwrap();

    let output = run_cli(&[
        "audit",
        model_path.to_str().unwrap(),
        cert_path.to_str().unwrap(),
    ]);
    assert!(
        output.status.success(),
        "the audit failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(cert_path.is_file(), "the certificate must be written");

    // The certificate must name the asset after the file it came from.
    let content = fs::read_to_string(&cert_path).unwrap();
    let cert: pac_rattle::crypto_cert::PrattCertificate = serde_json::from_str(&content).unwrap();
    assert_eq!(cert.metadata.asset_name, "box");
    assert!(cert.verify_signature());
    assert_eq!(cert.claims.euler_characteristic, 2);
    assert!(cert.claims.is_manifold);

    // And it must pass the verification the CLI performs.
    let output = run_cli(&["verify", cert_path.to_str().unwrap()]);
    assert!(
        output.status.success(),
        "verify failed: {}",
        String::from_utf8_lossy(&output.stdout)
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_mcp_server_audits_and_verifies_over_stdio() {
    use std::io::Write;
    use std::process::Stdio;

    let dir = scratch_dir("mcp");
    let mesh_path = dir.join("sample.json");
    let cert_path = dir.join("sample.pratt");
    // The CLI writes a sample mesh we can audit.
    let sample = Command::new(env!("CARGO_BIN_EXE_pac-rattle-verify"))
        .args(["generate-sample", mesh_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(sample.status.success());

    let mut child = Command::new(env!("CARGO_BIN_EXE_pac-rattle-mcp"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the pac-rattle-mcp binary must be executable");

    {
        let stdin = child.stdin.as_mut().unwrap();
        let requests = [
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#.to_string(),
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#.to_string(),
            format!(
                r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"pac_rattle_audit","arguments":{{"mesh_path":"{}","out_path":"{}"}}}}}}"#,
                mesh_path.display(),
                cert_path.display()
            ),
            format!(
                r#"{{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{{"name":"pac_rattle_verify","arguments":{{"cert_path":"{}"}}}}}}"#,
                cert_path.display()
            ),
            format!(
                r#"{{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{{"name":"pac_rattle_inspect","arguments":{{"cert_path":"{}"}}}}}}"#,
                cert_path.display()
            ),
        ];
        for request in requests {
            writeln!(stdin, "{}", request).unwrap();
        }
        stdin.flush().unwrap();
    }

    let output = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    // Every line of stdout is a JSON-RPC message: the pipeline's narration
    // must not leak into the protocol channel.
    let mut messages = Vec::new();
    for line in stdout.lines() {
        let message: serde_json::Value = serde_json::from_str(line).unwrap_or_else(|error| {
            panic!(
                "bad json-rpc line {:?}: {}",
                &line[..line.len().min(80)],
                error
            )
        });
        messages.push(message);
    }
    assert!(
        messages.len() >= 4,
        "expected four responses, got {}",
        messages.len()
    );
    assert_eq!(messages[0]["result"]["protocolVersion"], "2024-11-05");
    let tools: Vec<&str> = messages[1]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert!(tools.contains(&"pac_rattle_audit"));
    // Every tool advertises what each argument means.
    for tool in messages[1]["result"]["tools"].as_array().unwrap() {
        let properties = tool["inputSchema"]["properties"].as_object().unwrap();
        for (name, schema) in properties {
            assert!(
                schema["description"]
                    .as_str()
                    .is_some_and(|d| !d.is_empty()),
                "{} parameter {} has no description",
                tool["name"],
                name
            );
        }
    }
    let audit = messages[2]["result"]["content"][0]["text"]
        .as_str()
        .unwrap();
    assert!(audit.contains("CERTIFIED"), "audit said: {}", audit);
    let audit_structured = &messages[2]["result"]["structuredContent"];
    assert_eq!(audit_structured["certified"], true);
    assert_eq!(audit_structured["signature_valid"], true);
    assert_eq!(audit_structured["claims"]["euler_characteristic"], 2);
    assert_eq!(audit_structured["claims"]["genus"], 0);
    let verify = messages[3]["result"]["content"][0]["text"]
        .as_str()
        .unwrap();
    assert!(verify.starts_with("VALID"), "verify said: {}", verify);
    let verify_structured = &messages[3]["result"]["structuredContent"];
    assert_eq!(verify_structured["valid"], true);
    assert_eq!(verify_structured["signature_valid"], true);
    assert_eq!(verify_structured["claims_valid"], true);
    let inspect = messages[4]["result"]["content"][0]["text"]
        .as_str()
        .unwrap();
    let inspected: serde_json::Value = serde_json::from_str(inspect).unwrap();
    assert_eq!(inspected["euler_characteristic"], 2);
    assert_eq!(
        messages[4]["result"]["structuredContent"]["claims"]["euler_characteristic"],
        2
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_mcp_server_reports_parse_errors_and_ignores_notifications() {
    use std::io::Write;
    use std::process::Stdio;

    let mut child = Command::new(env!("CARGO_BIN_EXE_pac-rattle-mcp"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the pac-rattle-mcp binary must be executable");

    {
        let stdin = child.stdin.as_mut().unwrap();
        let requests = [
            "{ this is not json".to_string(),
            r#"{"jsonrpc":"2.0","method":"notifications/initialized","params":{}}"#.to_string(),
            r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#.to_string(),
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"pac_rattle_verify","arguments":{"cert_path":"/nonexistent/pac-rattle/missing.pratt"}}}"#.to_string(),
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"pac_rattle_nope","arguments":{}}}"#.to_string(),
        ];
        for request in requests {
            writeln!(stdin, "{}", request).unwrap();
        }
        stdin.flush().unwrap();
    }

    let output = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let messages: Vec<serde_json::Value> = stdout
        .lines()
        .map(|line| serde_json::from_str(line).expect("every line must be JSON-RPC"))
        .collect();
    assert_eq!(
        messages.len(),
        4,
        "notifications must not get a reply: {}",
        stdout
    );
    assert_eq!(messages[0]["error"]["code"], -32700);
    assert_eq!(messages[1]["id"], 1);
    assert!(messages[1].get("result").is_some());
    assert_eq!(messages[2]["result"]["isError"], true);
    assert_eq!(messages[2]["result"]["structuredContent"]["ok"], false);
    assert!(messages[2]["result"]["structuredContent"]["error"]
        .as_str()
        .is_some_and(|error| error.contains("No such file")));
    assert_eq!(messages[3]["result"]["isError"], true);
    assert!(messages[3]["result"]["structuredContent"]["error"]
        .as_str()
        .unwrap()
        .contains("unknown tool pac_rattle_nope"));
}

#[test]
fn a_missing_input_file_is_reported() {
    for command in ["inspect", "verify"] {
        let output = run_cli(&[command, "/nonexistent/pac-rattle/missing.pratt"]);
        assert!(!output.status.success(), "{} should fail", command);
        assert!(!String::from_utf8_lossy(&output.stderr).is_empty());
    }
}

#[test]
fn a_malformed_certificate_is_reported_rather_than_accepted() {
    let dir = scratch_dir("malformed");
    let path = dir.join("broken.pratt");
    fs::write(&path, "{ this is not a certificate").unwrap();

    let output = run_cli(&["verify", path.to_str().unwrap()]);
    assert!(!output.status.success());
    assert!(!String::from_utf8_lossy(&output.stderr).is_empty());

    let output = run_cli(&["inspect", path.to_str().unwrap()]);
    assert!(!output.status.success());

    let _ = fs::remove_dir_all(&dir);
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
fn the_generated_sample_is_byte_for_byte_reproducible() {
    let dir = scratch_dir("reproducible");
    let first = dir.join("first.json");
    let second = dir.join("second.json");
    assert!(run_cli(&["generate-sample", first.to_str().unwrap()])
        .status
        .success());
    assert!(run_cli(&["generate-sample", second.to_str().unwrap()])
        .status
        .success());
    assert_eq!(
        fs::read_to_string(&first).unwrap(),
        fs::read_to_string(&second).unwrap()
    );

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
fn the_whole_certification_loop_runs_from_the_command_line() {
    let dir = scratch_dir("loop");
    let mesh_path = dir.join("paladin_mesh.json");
    let cert_path = dir.join("paladin.pratt");

    for (args, label) in [
        (
            vec!["generate-sample", mesh_path.to_str().unwrap()],
            "generate-sample",
        ),
        (
            vec![
                "audit",
                mesh_path.to_str().unwrap(),
                cert_path.to_str().unwrap(),
            ],
            "audit",
        ),
        (vec!["inspect", cert_path.to_str().unwrap()], "inspect"),
        (vec!["verify", cert_path.to_str().unwrap()], "verify"),
    ] {
        let output = run_cli(&args);
        assert!(
            output.status.success(),
            "{} failed: {}",
            label,
            String::from_utf8_lossy(&output.stderr)
        );
    }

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
    assert!(stdout.contains("epsilon limit"));
    assert!(stdout.contains("delta confidence"));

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
fn verify_rejects_each_violated_claim_even_with_a_valid_signature() {
    // These certificates are signed by the library itself, so the signature
    // check passes and the claim checks are what must fail.
    let dir = scratch_dir("claims");
    let cert_path = dir.join("forged.pratt");

    let cases: Vec<(&str, ClaimMutation, &str)> = vec![
        (
            "topology",
            Box::new(|claims: &mut VerificationClaims| claims.euler_characteristic = 4),
            "Non-genus-0 topology",
        ),
        (
            "manifold",
            Box::new(|claims: &mut VerificationClaims| claims.is_manifold = false),
            "non-manifold",
        ),
        (
            "projection",
            Box::new(|claims: &mut VerificationClaims| claims.max_projection_error = 0.5),
            "Projection error",
        ),
        (
            "deformation",
            Box::new(|claims: &mut VerificationClaims| claims.max_deformation_strain = 0.5),
            "Deformation strain",
        ),
        (
            "aesthetic",
            Box::new(|claims: &mut VerificationClaims| claims.aesthetic_conformal_lower = 0.1),
            "Aesthetic conformal lower bound",
        ),
        (
            "epsilon-downgrade",
            Box::new(|claims: &mut VerificationClaims| claims.epsilon = 0.5),
            "Certificate epsilon",
        ),
        (
            "delta-downgrade",
            Box::new(|claims: &mut VerificationClaims| claims.delta = 0.5),
            "Certificate delta",
        ),
        (
            "volumetric-floor",
            Box::new(|claims: &mut VerificationClaims| claims.volumetric_ratio = 0.1),
            "Volumetric fill ratio",
        ),
    ];

    for (label, mutate, expected) in cases {
        let mut claims = healthy_claims();
        mutate(&mut claims);
        let certificate = PrattCertificate::generate(
            &pac_rattle::crypto_cert::IssuerKey::development(),
            "Forged_Asset",
            "SHA256_1",
            "SHA256_spec",
            claims,
        );
        assert!(
            certificate.verify_signature(),
            "{} must be properly signed",
            label
        );
        fs::write(&cert_path, certificate.to_json().unwrap()).unwrap();

        let output = run_cli(&["verify", cert_path.to_str().unwrap()]);
        assert!(
            !output.status.success(),
            "the {} claim must fail verification",
            label
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            stdout.contains(expected),
            "the {} failure was not reported: {}",
            label,
            stdout
        );
        assert!(
            stdout.contains("VERIFICATION FAILED"),
            "the {} failure was not summarised: {}",
            label,
            stdout
        );
    }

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
        !cert_path.exists(),
        "no certificate may be written for a rejected asset"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn audit_rejects_a_mesh_with_a_dangling_face_index_without_panicking() {
    let dir = scratch_dir("dangling");
    let mesh_path = dir.join("dangling.json");
    let cert_path = dir.join("dangling.pratt");

    let mesh = r#"{
      "vertices": [
        {"x": -250.0, "y": 0.0, "z": -150.0},
        {"x": 250.0, "y": 0.0, "z": -150.0},
        {"x": 250.0, "y": 0.0, "z": 150.0},
        {"x": -250.0, "y": 0.0, "z": 150.0}
      ],
      "faces": [[0, 1, 2, 99]]
    }"#;
    fs::write(&mesh_path, mesh).unwrap();

    let output = run_cli(&[
        "audit",
        mesh_path.to_str().unwrap(),
        cert_path.to_str().unwrap(),
    ]);
    assert!(
        !output.status.success(),
        "a malformed mesh must not be certified"
    );
    assert!(
        !cert_path.exists(),
        "no certificate may be written for a malformed asset"
    );
    // A panic would have produced a non-JSON backtrace on stderr.
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !stderr.contains("panicked"),
        "the CLI panicked instead of reporting the error: {}",
        stderr
    );
    assert!(
        stderr.contains("Audit failed"),
        "the CLI did not report the failure: {}",
        stderr
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn audit_reports_a_malformed_mesh_file() {
    let dir = scratch_dir("garbage");
    let mesh_path = dir.join("garbage.json");
    let cert_path = dir.join("garbage.pratt");
    fs::write(&mesh_path, "not a mesh").unwrap();

    let output = run_cli(&[
        "audit",
        mesh_path.to_str().unwrap(),
        cert_path.to_str().unwrap(),
    ]);
    assert!(!output.status.success());
    assert!(!cert_path.exists());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn audit_reports_a_missing_mesh_file() {
    let dir = scratch_dir("absent");
    let cert_path = dir.join("absent.pratt");

    let output = run_cli(&[
        "audit",
        "/nonexistent/pac-rattle/missing.json",
        cert_path.to_str().unwrap(),
    ]);
    assert!(!output.status.success());
    assert!(!cert_path.exists());

    let _ = fs::remove_dir_all(&dir);
}
