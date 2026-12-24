//! An MCP server for PAC Rattle: audit, verify and inspect over stdio.
//!
//! Speaks JSON-RPC 2.0, one JSON message per line, the way MCP's stdio
//! transport does. Three tools:
//!
//! * `pac_rattle_audit` — run the nine contracts over a mesh and return the
//!   certificate summary (and optionally write the `.pratt` file).
//! * `pac_rattle_verify` — verify a `.pratt` certificate.
//! * `pac_rattle_inspect` — read a certificate's claims.
//!
//! ```bash
//! cargo build --release --bin pac-rattle-mcp
//! ```

use std::io::{self, BufRead, Write};
use std::path::Path;

use pac_rattle::appeal::ConformalCalibrator;
use pac_rattle::core_stats::Interval;
use pac_rattle::crypto_cert::PrattCertificate;
use pac_rattle::geom_mesh::{MeasurementSpec, Mesh};
use pac_rattle::import::Imported;
use pac_rattle::orchestrator::PacRattlePipeline;
use pac_rattle::projection::{CameraView, Silhouette};
use pac_rattle::rigging::Skeleton;
use pac_rattle::spec::Spec;
use serde_json::{json, Value};

const K_VIEWS: usize = 24;
const P_POSES: usize = 12;
const EPSILON: f64 = 0.08;
const DELTA: f64 = 0.05;
const ALPHA: f64 = 0.10;

fn main() {
    // stdout is the protocol channel: the pipeline must not narrate on it.
    pac_rattle::orchestrator::set_quiet(true);
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();

    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(request) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let id = request.get("id").cloned().unwrap_or(Value::Null);
        let method = request.get("method").and_then(Value::as_str).unwrap_or("");

        let response = match method {
            "initialize" => Some(json!({
                "jsonrpc": "2.0", "id": id,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "serverInfo": {"name": "pac-rattle", "version": "0.1.0"},
                    "capabilities": {"tools": {}}
                }
            })),
            "notifications/initialized" => None,
            "ping" => Some(json!({"jsonrpc": "2.0", "id": id, "result": {}})),
            "tools/list" => Some(json!({
                "jsonrpc": "2.0", "id": id,
                "result": {"tools": [
                    {"name": "pac_rattle_audit", "description": "Run the nine PAC Rattle contracts over a mesh and return the certificate summary.",
                     "inputSchema": {"type": "object", "properties": {
                        "mesh_path": {"type": "string"},
                        "out_path": {"type": "string"},
                        "spec_path": {"type": "string"}},
                      "required": ["mesh_path"]}},
                    {"name": "pac_rattle_verify", "description": "Verify a .pratt certificate's signature and claims.",
                     "inputSchema": {"type": "object", "properties": {"cert_path": {"type": "string"}}, "required": ["cert_path"]}},
                    {"name": "pac_rattle_inspect", "description": "Read the claims of a .pratt certificate.",
                     "inputSchema": {"type": "object", "properties": {"cert_path": {"type": "string"}}, "required": ["cert_path"]}}
                ]}
            })),
            "tools/call" => {
                let name = request
                    .pointer("/params/name")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let arguments = request
                    .pointer("/params/arguments")
                    .cloned()
                    .unwrap_or(json!({}));
                let text = match name {
                    "pac_rattle_audit" => tool_audit(&arguments),
                    "pac_rattle_verify" => tool_verify(&arguments),
                    "pac_rattle_inspect" => tool_inspect(&arguments),
                    other => Err(format!("unknown tool {}", other)),
                };
                Some(match text {
                    Ok(text) => json!({"jsonrpc": "2.0", "id": id,
                        "result": {"content": [{"type": "text", "text": text}]}}),
                    Err(error) => json!({"jsonrpc": "2.0", "id": id,
                        "result": {"content": [{"type": "text", "text": error}], "isError": true}}),
                })
            }
            _ => Some(json!({"jsonrpc": "2.0", "id": id,
                "error": {"code": -32601, "message": format!("unknown method {}", method)}})),
        };

        if let Some(response) = response {
            let _ = writeln!(out, "{}", response);
            let _ = out.flush();
        }
    }
}

fn tool_audit(arguments: &Value) -> Result<String, String> {
    let mesh_path = arguments
        .get("mesh_path")
        .and_then(Value::as_str)
        .ok_or("mesh_path is required")?;
    let imported = Imported::load(Path::new(mesh_path))?;
    let mesh = imported.merged();

    let pipeline = match arguments.get("spec_path").and_then(Value::as_str) {
        Some(path) => {
            let spec = Spec::load(Path::new(path))?;
            PacRattlePipeline {
                spec: spec.measurement,
                reference_silhouettes: spec.silhouettes,
                calibration_set: calibration_set(),
                rest_skeleton: Skeleton::humanoid_rest(),
            }
        }
        None => derived_pipeline(&mesh),
    };

    let certificate = pipeline
        .verify_asset::<K_VIEWS, P_POSES>("mcp-asset", &mesh, EPSILON, DELTA, ALPHA, 420, 180)
        .map_err(|error| error.to_string())?;

    if let Some(out_path) = arguments.get("out_path").and_then(Value::as_str) {
        std::fs::write(out_path, certificate.to_json().map_err(|e| e.to_string())?)
            .map_err(|error| error.to_string())?;
    }

    let c = &certificate.claims;
    Ok(format!(
        "CERTIFIED {}\ngeometry {}\nspec {}\ngenus {} shells {} boundary_edges {} nonmanifold_edges {}\nfill {:.3} >= {:.3}\nwall {:.2}mm\nstrain {:.4} (ceiling {:.4})\nsignature {}... ({})",
        certificate.metadata.asset_name,
        certificate.metadata.hash_sha256,
        certificate.metadata.spec_hash,
        c.genus,
        c.shells,
        c.boundary_edges,
        c.nonmanifold_edges,
        c.volumetric_ratio,
        c.min_volumetric_ratio,
        c.min_wall_thickness_mm,
        c.max_deformation_strain,
        c.peak_strain_ceiling,
        &certificate.signature[..16],
        if certificate.verify_signature() { "valid" } else { "INVALID" }
    ))
}

fn tool_verify(arguments: &Value) -> Result<String, String> {
    let cert_path = arguments
        .get("cert_path")
        .and_then(Value::as_str)
        .ok_or("cert_path is required")?;
    let text = std::fs::read_to_string(cert_path).map_err(|error| error.to_string())?;
    let certificate: PrattCertificate =
        serde_json::from_str(&text).map_err(|error| error.to_string())?;
    let signature_valid = certificate.verify_signature();
    let claims_result = pac_rattle::crypto_cert::validate_claims(&certificate.claims);
    Ok(match (signature_valid, claims_result) {
        (true, Ok(())) => "VALID (signature valid, claims satisfy policy)".to_string(),
        (false, _) => "INVALID (signature invalid)".to_string(),
        (true, Err(reason)) => format!("INVALID (signature valid, rejected: {})", reason),
    })
}

fn tool_inspect(arguments: &Value) -> Result<String, String> {
    let cert_path = arguments
        .get("cert_path")
        .and_then(Value::as_str)
        .ok_or("cert_path is required")?;
    let text = std::fs::read_to_string(cert_path).map_err(|error| error.to_string())?;
    let certificate: PrattCertificate =
        serde_json::from_str(&text).map_err(|error| error.to_string())?;
    serde_json::to_string_pretty(&certificate.claims).map_err(|error| error.to_string())
}

fn calibration_set() -> ConformalCalibrator {
    ConformalCalibrator::new(vec![
        0.02, 0.03, 0.04, 0.05, 0.06, 0.08, 0.09, 0.10, 0.115, 0.125,
    ])
}

/// A pipeline whose envelope and outline come from the mesh itself.
fn derived_pipeline(mesh: &Mesh) -> PacRattlePipeline {
    let (min_pt, max_pt) = mesh.bounding_box();
    let tolerance = 1.0;
    let camera = CameraView::front();
    PacRattlePipeline {
        spec: MeasurementSpec {
            height_mm: Interval::new(
                max_pt.y - min_pt.y - tolerance,
                max_pt.y - min_pt.y + tolerance,
            ),
            width_mm: Interval::new(
                max_pt.x - min_pt.x - tolerance,
                max_pt.x - min_pt.x + tolerance,
            ),
            depth_mm: Interval::new(
                max_pt.z - min_pt.z - tolerance,
                max_pt.z - min_pt.z + tolerance,
            ),
            min_volumetric_ratio: 0.0,
            max_genus: 0,
            min_wall_thickness_mm: 0.0,
        },
        reference_silhouettes: vec![Silhouette {
            camera: camera.clone(),
            boundary_points: mesh.vertices.iter().map(|v| camera.project(v)).collect(),
        }],
        calibration_set: calibration_set(),
        rest_skeleton: Skeleton::humanoid_rest(),
    }
}
