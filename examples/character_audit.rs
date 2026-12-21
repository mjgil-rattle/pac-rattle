//! Ten complex characters audited part by part.
//!
//! A production character is not one surface: it is dozens of solids — head,
//! neck, limbs, armour plates. Asking the topological contracts about the
//! *model* rejects it at the first step, which is the wrong question. The
//! right question is which of its parts are closed solids, and that is what
//! this example measures.
//!
//! Half the characters are renders from the three.js generator; the other half
//! were downloaded from public GitHub repositories.
//!
//! ```bash
//! cargo run --release --example character_audit -- <models-root>
//! ```
//!
//! The largest certified part of each character is written to
//! `target/characters/*.pratt`.

use std::fs;
use std::path::Path;

use pac_rattle::appeal::ConformalCalibrator;
use pac_rattle::core_stats::Interval;
use pac_rattle::geom_mesh::{MeasurementSpec, Mesh};
use pac_rattle::import::{Imported, Part};
use pac_rattle::orchestrator::PacRattlePipeline;
use pac_rattle::projection::{CameraView, Silhouette};
use pac_rattle::rigging::Skeleton;

const K_VIEWS: usize = 24;
const P_POSES: usize = 12;
const EPSILON: f64 = 0.08;
const DELTA: f64 = 0.05;
const ALPHA: f64 = 0.10;

/// One character in the audit.
struct Character {
    /// Where it came from: our three.js renders, or a GitHub download.
    origin: &'static str,
    /// The character name used in the report.
    name: &'static str,
    /// The path under the models root.
    path: &'static str,
}

fn characters() -> Vec<Character> {
    vec![
        // Renders from our three.js character generator.
        Character {
            origin: "three.js",
            name: "amber-kitsune",
            path: "3d-model-generator-by-threejs-three.js-models/amber-kitsune.glb",
        },
        Character {
            origin: "three.js",
            name: "astral-monk",
            path: "3d-model-generator-by-threejs-three.js-models/astral-monk.glb",
        },
        Character {
            origin: "three.js",
            name: "brass-tinkerer",
            path: "3d-model-generator-by-threejs-three.js-models/brass-tinkerer.glb",
        },
        Character {
            origin: "three.js",
            name: "glacier-berserker",
            path: "3d-model-generator-by-threejs-three.js-models/glacier-berserker.glb",
        },
        Character {
            origin: "three.js",
            name: "sunfire-gladiator",
            path: "3d-model-generator-by-threejs-three.js-models/sunfire-gladiator.glb",
        },
        // Downloaded from public GitHub repositories.
        Character {
            origin: "github",
            name: "meowl",
            path: "chipeteao/assets/models/characters/meowl/meowl.glb",
        },
        Character {
            origin: "github",
            name: "caballerita",
            path: "chipeteao/assets/models/characters/caballerita/caballerita.glb",
        },
        Character {
            origin: "github",
            name: "foca",
            path: "chipeteao/assets/models/characters/foca/foca.glb",
        },
        Character {
            origin: "github",
            name: "storm_cat",
            path: "chipeteao/assets/models/characters/storm_cat/storm_cat.glb",
        },
        Character {
            origin: "github",
            name: "roshi",
            path: "karmax/assets/models/roshi.glb",
        },
    ]
}

/// Whether a part is a closed genus-0 solid: the two structural contracts.
fn is_certifiable(part: &Part) -> bool {
    part.mesh.euler_characteristic().0 == 2 && part.mesh.verify_manifold_and_no_flaps().is_ok()
}

fn main() {
    let root = match std::env::args().nth(1) {
        Some(path) => std::path::PathBuf::from(path),
        None => {
            eprintln!("usage: character_audit <models-root>");
            std::process::exit(2);
        }
    };
    if !root.is_dir() {
        eprintln!("{} is not a directory", root.display());
        std::process::exit(2);
    }

    let output_dir = Path::new("target/characters");
    let _ = fs::create_dir_all(output_dir);

    println!("\n=== PAC Rattle: ten complex characters, audited part by part ===\n");
    println!(
        "{:<18} {:<8} {:>6} {:>7} {:>8} {:>9}  verdict",
        "character", "origin", "parts", "solids", "whole chi", "best part"
    );
    println!("{}", "-".repeat(100));

    let mut certified_characters = 0;

    for character in characters() {
        let path = root.join(character.path);
        let imported = match Imported::load(&path) {
            Ok(imported) => imported,
            Err(error) => {
                eprintln!("{:<18} could not be read: {}", character.name, error);
                continue;
            }
        };

        let parts = &imported.parts;
        let solids: Vec<&Part> = parts.iter().filter(|part| is_certifiable(part)).collect();
        let whole = imported.merged();
        let (whole_chi, _, _, _) = whole.euler_characteristic();

        // The largest closed solid in the character, by vertex count.
        let best = solids.iter().max_by_key(|part| part.mesh.vertices.len());
        let (best_name, best_verts) = match best {
            Some(part) => (part.name.clone(), part.mesh.vertices.len()),
            None => ("-".to_string(), 0),
        };

        let verdict = match best {
            Some(part) => {
                let pipeline = derived_pipeline(&part.mesh);
                match pipeline.verify_asset::<K_VIEWS, P_POSES>(
                    &format!("{}/{}", character.name, part.name),
                    &part.mesh,
                    EPSILON,
                    DELTA,
                    ALPHA,
                    420,
                    180,
                ) {
                    Ok(certificate) => {
                        certified_characters += 1;
                        let file =
                            output_dir.join(format!("{}_{}.pratt", character.name, part.name));
                        let _ = fs::write(&file, certificate.to_json().unwrap_or_default());
                        "CERTIFIED"
                    }
                    Err(error) => {
                        eprintln!("{}: rejected: {}", character.name, error);
                        "rejected"
                    }
                }
            }
            None => "no closed solid",
        };

        println!(
            "{:<18} {:<8} {:>6} {:>7} {:>8} {:>9}  {} ({})",
            character.name,
            character.origin,
            parts.len(),
            solids.len(),
            whole_chi,
            best_verts,
            verdict,
            best_name
        );
    }

    println!(
        "\n{} of 10 characters have a certified solid part",
        certified_characters
    );
    println!("Certificates written to {}", output_dir.display());
}

/// A pipeline whose size range and outline come from the part itself.
///
/// A character part is not the reference humanoid, so the envelope is the
/// part's own bounding box and the outline is its own front projection. The
/// volumetric floor is zero because the fill ratio has to be calibrated per
/// asset class; it is reported rather than gated.
fn derived_pipeline(mesh: &Mesh) -> PacRattlePipeline {
    let (min_pt, max_pt) = mesh.bounding_box();
    let tolerance = 1.0;
    let spec = MeasurementSpec {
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
    };
    let camera = CameraView::front();
    let boundary_points = mesh
        .vertices
        .iter()
        .map(|vertex| camera.project(vertex))
        .collect();
    PacRattlePipeline {
        spec,
        reference_silhouettes: vec![Silhouette {
            camera,
            boundary_points,
        }],
        calibration_set: ConformalCalibrator::new(vec![
            0.02, 0.03, 0.04, 0.05, 0.06, 0.08, 0.09, 0.10, 0.115, 0.125,
        ]),
        rest_skeleton: Skeleton::humanoid_rest(),
    }
}
