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
//! Every tool returns a short human-readable text block and the same facts as
//! `structuredContent` so an agent can read them without parsing prose.
//!
//! ```bash
//! cargo build --release --bin pac-rattle-mcp
//! ```

use std::io::{self, BufRead, Write};
use std::path::Path;
use std::time::SystemTime;

use pac_rattle::appeal::ConformalCalibrator;
use pac_rattle::core_stats::Interval;
use pac_rattle::crypto_cert::PrattCertificate;
use pac_rattle::geom_mesh::{MeasurementSpec, Mesh};
use pac_rattle::import::Imported;
use pac_rattle::orchestrator::PacRattlePipeline;
use pac_rattle::projection::CameraView;
use pac_rattle::rigging::Skeleton;
use pac_rattle::spec::Spec;
use serde_json::{json, Value};

const K_VIEWS: usize = 24;
const P_POSES: usize = 12;
const EPSILON: f64 = 0.08;
const DELTA: f64 = 0.05;
const ALPHA: f64 = 0.10;
const CACHE_CAPACITY: usize = 4;

type ToolResult = Result<(String, Value), String>;

fn main() {
    // stdout is the protocol channel: the pipeline must not narrate on it.
    pac_rattle::orchestrator::set_quiet(true);
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let mut cache = AuditCache::new(CACHE_CAPACITY);

    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let request = match serde_json::from_str::<Value>(line) {
            Ok(request) => request,
            Err(error) => {
                let response = json!({
                    "jsonrpc": "2.0", "id": Value::Null,
                    "error": {"code": -32700, "message": format!("parse error: {}", error)}
                });
                let _ = writeln!(out, "{}", response);
                let _ = out.flush();
                continue;
            }
        };
        // A message with no `id` is a notification: act on the ones that need
        // it, never reply to any of them.
        let Some(id) = request.get("id").cloned() else {
            continue;
        };
        let method = request.get("method").and_then(Value::as_str).unwrap_or("");

        let response = match method {
            "initialize" => Some(json!({
                "jsonrpc": "2.0", "id": id,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "serverInfo": {"name": "pac-rattle", "version": "0.1.0"},
                    "capabilities": {"tools": {}},
                    "instructions": "Call pac_rattle_audit to certify a mesh, pac_rattle_verify to re-check a .pratt certificate, and pac_rattle_inspect to read its claims. Every tool also returns machine-readable structuredContent."
                }
            })),
            "ping" => Some(json!({"jsonrpc": "2.0", "id": id, "result": {}})),
            "tools/list" => Some(json!({
                "jsonrpc": "2.0", "id": id,
                "result": {"tools": tool_definitions()}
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
                let outcome = match name {
                    "pac_rattle_audit" => tool_audit(&arguments, &mut cache),
                    "pac_rattle_verify" => tool_verify(&arguments),
                    "pac_rattle_inspect" => tool_inspect(&arguments),
                    other => Err(format!("unknown tool {}", other)),
                };
                Some(match outcome {
                    Ok((text, structured)) => json!({
                        "jsonrpc": "2.0", "id": id,
                        "result": {
                            "content": [{"type": "text", "text": text}],
                            "structuredContent": structured
                        }
                    }),
                    Err(error) => json!({
                        "jsonrpc": "2.0", "id": id,
                        "result": {
                            "content": [{"type": "text", "text": error}],
                            "isError": true,
                            "structuredContent": {"ok": false, "error": error}
                        }
                    }),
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

fn tool_definitions() -> Value {
    json!([
        {
            "name": "pac_rattle_audit",
            "description": "Run the nine PAC Rattle contracts over a mesh (glTF .glb, OBJ, STL or mesh JSON) and return the signed certificate summary. Pass out_path to write the .pratt certificate, and spec_path to audit against a saved specification instead of the mesh-derived one.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "mesh_path": {
                        "type": "string",
                        "description": "Path to the mesh to audit (.glb, .obj, .stl or mesh JSON)."
                    },
                    "out_path": {
                        "type": "string",
                        "description": "Optional path where the signed .pratt certificate is written."
                    },
                    "spec_path": {
                        "type": "string",
                        "description": "Optional saved specification JSON; when omitted the envelope and front outline are derived from the mesh."
                    }
                },
                "required": ["mesh_path"]
            }
        },
        {
            "name": "pac_rattle_verify",
            "description": "Verify a .pratt certificate's signature and re-check that its claims satisfy the published policy.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "cert_path": {
                        "type": "string",
                        "description": "Path to the .pratt certificate to verify."
                    }
                },
                "required": ["cert_path"]
            }
        },
        {
            "name": "pac_rattle_inspect",
            "description": "Read the claims of a .pratt certificate as pretty-printed JSON.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "cert_path": {
                        "type": "string",
                        "description": "Path to the .pratt certificate to inspect."
                    }
                },
                "required": ["cert_path"]
            }
        }
    ])
}

/// Imported meshes and their derived pipelines, keyed by path, size and
/// modification time. A long-lived MCP server often re-audits the same asset;
/// the import, weld and hull work is the bulk of a large audit's latency.
struct AuditCache {
    entries: Vec<CachedMesh>,
    capacity: usize,
}

struct CachedMesh {
    key: MeshKey,
    mesh: Mesh,
    derived: Option<PacRattlePipeline>,
}

#[derive(PartialEq, Eq)]
struct MeshKey {
    path: String,
    len: u64,
    modified: Option<SystemTime>,
}

impl AuditCache {
    fn new(capacity: usize) -> Self {
        Self {
            entries: Vec::new(),
            capacity: capacity.max(1),
        }
    }

    /// Returns the cache slot for `mesh_path`, importing the mesh on a miss
    /// and promoting hits to the front (most recently used first).
    fn load(&mut self, mesh_path: &str) -> Result<usize, String> {
        let metadata = std::fs::metadata(mesh_path).map_err(|error| error.to_string())?;
        let key = MeshKey {
            path: mesh_path.to_string(),
            len: metadata.len(),
            modified: metadata.modified().ok(),
        };
        if let Some(position) = self.entries.iter().position(|entry| entry.key == key) {
            let entry = self.entries.remove(position);
            self.entries.insert(0, entry);
            return Ok(0);
        }
        let imported = Imported::load(Path::new(mesh_path))?;
        let mesh = imported.merged();
        self.entries.insert(
            0,
            CachedMesh {
                key,
                mesh,
                derived: None,
            },
        );
        self.entries.truncate(self.capacity);
        Ok(0)
    }
}

fn tool_audit(arguments: &Value, cache: &mut AuditCache) -> ToolResult {
    let mesh_path = arguments
        .get("mesh_path")
        .and_then(Value::as_str)
        .ok_or("mesh_path is required")?;
    let out_path = arguments.get("out_path").and_then(Value::as_str);
    let spec_path = arguments.get("spec_path").and_then(Value::as_str);

    let index = cache.load(mesh_path)?;
    let certificate = if let Some(path) = spec_path {
        let spec = Spec::load(Path::new(path))?;
        let pipeline = PacRattlePipeline {
            spec: spec.measurement,
            reference_silhouettes: spec.silhouettes,
            calibration_set: calibration_set(),
            rest_skeleton: Skeleton::humanoid_rest(),
        };
        let mesh = &cache.entries[index].mesh;
        pipeline
            .verify_asset::<K_VIEWS, P_POSES>("mcp-asset", mesh, EPSILON, DELTA, ALPHA, 420, 180)
            .map_err(|error| error.to_string())?
    } else {
        if cache.entries[index].derived.is_none() {
            let pipeline = derived_pipeline(&cache.entries[index].mesh);
            cache.entries[index].derived = Some(pipeline);
        }
        let entry = &cache.entries[index];
        entry
            .derived
            .as_ref()
            .unwrap()
            .verify_asset::<K_VIEWS, P_POSES>(
                "mcp-asset",
                &entry.mesh,
                EPSILON,
                DELTA,
                ALPHA,
                420,
                180,
            )
            .map_err(|error| error.to_string())?
    };

    if let Some(out_path) = out_path {
        std::fs::write(out_path, certificate.to_json().map_err(|e| e.to_string())?)
            .map_err(|error| error.to_string())?;
    }

    let c = &certificate.claims;
    let signature_valid = certificate.verify_signature();
    let text = format!(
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
        if signature_valid { "valid" } else { "INVALID" }
    );
    let structured = json!({
        "ok": true,
        "tool": "pac_rattle_audit",
        "certified": true,
        "asset_name": certificate.metadata.asset_name,
        "mesh_sha256": certificate.metadata.hash_sha256,
        "spec_sha256": certificate.metadata.spec_hash,
        "certificate_path": out_path,
        "signature_valid": signature_valid,
        "claims": serde_json::to_value(c).unwrap_or(Value::Null),
    });
    Ok((text, structured))
}

fn tool_verify(arguments: &Value) -> ToolResult {
    let cert_path = arguments
        .get("cert_path")
        .and_then(Value::as_str)
        .ok_or("cert_path is required")?;
    let text = std::fs::read_to_string(cert_path).map_err(|error| error.to_string())?;
    let certificate: PrattCertificate =
        serde_json::from_str(&text).map_err(|error| error.to_string())?;
    let signature_valid = certificate.verify_signature();
    let claims_result = pac_rattle::crypto_cert::validate_claims(&certificate.claims);
    let claims_valid = claims_result.is_ok();
    let (text, reason) = match (signature_valid, &claims_result) {
        (true, Ok(())) => (
            "VALID (signature valid, claims satisfy policy)".to_string(),
            Value::Null,
        ),
        (false, _) => (
            "INVALID (signature invalid)".to_string(),
            json!("signature invalid"),
        ),
        (true, Err(reason)) => (
            format!("INVALID (signature valid, rejected: {})", reason),
            json!(reason),
        ),
    };
    let structured = json!({
        "ok": true,
        "tool": "pac_rattle_verify",
        "valid": signature_valid && claims_valid,
        "signature_valid": signature_valid,
        "claims_valid": claims_valid,
        "reason": reason,
    });
    Ok((text, structured))
}

fn tool_inspect(arguments: &Value) -> ToolResult {
    let cert_path = arguments
        .get("cert_path")
        .and_then(Value::as_str)
        .ok_or("cert_path is required")?;
    let text = std::fs::read_to_string(cert_path).map_err(|error| error.to_string())?;
    let certificate: PrattCertificate =
        serde_json::from_str(&text).map_err(|error| error.to_string())?;
    let pretty =
        serde_json::to_string_pretty(&certificate.claims).map_err(|error| error.to_string())?;
    let claims = serde_json::to_value(&certificate.claims).unwrap_or(Value::Null);
    let structured = json!({
        "ok": true,
        "tool": "pac_rattle_inspect",
        "claims": claims,
    });
    Ok((pretty, structured))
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
        reference_silhouettes: vec![pac_rattle::projection::convex_outline(
            camera.clone(),
            &mesh
                .vertices
                .iter()
                .map(|vertex| camera.project(vertex))
                .collect::<Vec<_>>(),
        )],
        calibration_set: calibration_set(),
        rest_skeleton: Skeleton::humanoid_rest(),
    }
}
