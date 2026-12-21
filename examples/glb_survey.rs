//! Surveys real glTF binary assets against the PAC Rattle contracts.
//!
//! ```bash
//! cargo run --release --example glb_survey -- <directory> [limit]
//! ```
//!
//! The assets are production game and character models, not generated
//! primitives, so the interesting question is not "do they pass" but "which
//! contract does each one meet, and which does it miss". Every structure is
//! measured against a specification derived from itself, so the report is
//! about topology rather than about size.

use std::fs;
use std::path::{Path, PathBuf};

use pac_rattle::geom_mesh::Mesh;

/// A summary of one audited asset.
#[derive(Clone)]
struct Row {
    name: String,
    vertices: usize,
    triangles: usize,
    parts: usize,
    chi: i32,
    watertight: bool,
    connected: bool,
    fill: f64,
    /// How many of the asset's own parts are watertight on their own.
    solid_parts: usize,
    /// How many of the asset's own parts are genus-0 on their own.
    genus_zero_parts: usize,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let root = match args.get(1) {
        Some(path) => PathBuf::from(path),
        None => {
            eprintln!("usage: glb_survey <directory> [limit]");
            std::process::exit(2);
        }
    };
    let limit: usize = args
        .get(2)
        .and_then(|v| v.parse().ok())
        .unwrap_or(usize::MAX);

    let mut files = Vec::new();
    collect_glb(&root, &mut files);
    files.sort();
    files.truncate(limit);

    println!("\n=== PAC Rattle survey of real glTF binary assets ===\n");
    println!("scanned {} files under {}", files.len(), root.display());

    let mut rows = Vec::new();
    let mut failures = Vec::new();

    for path in &files {
        match audit(path) {
            Ok(row) => rows.push(row),
            Err(error) => failures.push((path.clone(), error)),
        }
    }

    if !failures.is_empty() {
        println!("\n{} files could not be read:", failures.len());
        let mut reasons: Vec<(&str, usize)> = Vec::new();
        for (_, error) in &failures {
            let reason = if error.contains("Draco") {
                "Draco compression"
            } else if error.contains("meshopt") {
                "meshopt compression"
            } else {
                "other"
            };
            match reasons.iter_mut().find(|(name, _)| *name == reason) {
                Some((_, count)) => *count += 1,
                None => reasons.push((reason, 1)),
            }
        }
        reasons.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        for (reason, count) in &reasons {
            println!("  {reason:<20} {count}");
        }
        for (path, error) in failures.iter().take(3) {
            println!("  e.g. {}: {}", display_name(path), error);
        }
    }

    if rows.is_empty() {
        println!("\nno readable assets");
        return;
    }

    let watertight = rows.iter().filter(|row| row.watertight).count();
    let genus_zero = rows
        .iter()
        .filter(|row| row.chi == 2 && row.watertight)
        .count();
    let connected = rows.iter().filter(|row| row.connected).count();
    let single_part = rows.iter().filter(|row| row.parts == 1).count();
    let average_fill: f64 = rows.iter().map(|row| row.fill).sum::<f64>() / rows.len() as f64;

    let total_parts: usize = rows.iter().map(|row| row.parts).sum();
    let solid_parts: usize = rows.iter().map(|row| row.solid_parts).sum();
    let genus_zero_parts: usize = rows.iter().map(|row| row.genus_zero_parts).sum();

    println!("\n--- topology, per asset ---");
    println!("  readable assets                : {}", rows.len());
    println!("  watertight (every edge shared) : {}", watertight);
    println!("  genus-0 and watertight         : {genus_zero}");
    println!("  single connected component     : {connected}");
    println!("  one primitive per file         : {single_part}");
    println!("  average volumetric fill ratio  : {average_fill:.3}");

    println!("\n--- topology, per part ---");
    println!("  parts in the corpus            : {total_parts}");
    println!("  parts watertight on their own  : {solid_parts}");
    println!("  parts genus-0 on their own     : {genus_zero_parts}");

    let certified: Vec<&Row> = rows
        .iter()
        .filter(|row| row.chi == 2 && row.watertight)
        .collect();
    println!("\n--- assets the contracts would certify outright ---");
    if certified.is_empty() {
        println!("  none");
    }
    for row in &certified {
        println!(
            "  {} ({} verts, {} tris, fill {:.3})",
            row.name, row.vertices, row.triangles, row.fill
        );
    }

    let mut sorted = rows.clone();
    sorted.sort_by(|a, b| {
        b.fill
            .partial_cmp(&a.fill)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    println!("\n--- the ten most solid assets ---");
    println!(
        "{:<44} {:>6} {:>7} {:>5} {:>5} {:>7} {:>6}",
        "asset", "verts", "tris", "parts", "chi", "watertd", "fill"
    );
    for row in sorted.iter().take(10) {
        println!(
            "{:<44} {:>6} {:>7} {:>5} {:>5} {:>7} {:>6.3}",
            row.name,
            row.vertices,
            row.triangles,
            row.parts,
            row.chi,
            if row.watertight { "yes" } else { "no" },
            row.fill
        );
    }

    let mut hollow_first = sorted.clone();
    hollow_first.sort_by(|a, b| {
        a.fill
            .partial_cmp(&b.fill)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    println!("\n--- the ten least solid assets ---");
    for row in hollow_first.iter().take(10) {
        println!(
            "{:<44} {:>6} {:>7} {:>5} {:>5} {:>7} {:>6.3}",
            row.name,
            row.vertices,
            row.triangles,
            row.parts,
            row.chi,
            if row.watertight { "yes" } else { "no" },
            row.fill
        );
    }
}

/// Reads one asset and measures it.
fn audit(path: &Path) -> Result<Row, String> {
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    let parts = pac_rattle::gltf::load_glb(&bytes)?;

    // Merge every primitive into one mesh: the parts of a model are one
    // asset, and the connectivity contract is what says whether they are.
    let mut vertices = Vec::new();
    let mut faces = Vec::new();
    for part in &parts {
        let offset = vertices.len();
        vertices.extend(part.mesh.vertices.iter().copied());
        for face in &part.mesh.faces {
            faces.push(face.iter().map(|index| index + offset).collect());
        }
    }
    let mesh = Mesh { vertices, faces };

    let (chi, _, _, _) = mesh.euler_characteristic();
    let solid_parts = parts
        .iter()
        .filter(|part| part.mesh.is_watertight_manifold())
        .count();
    let genus_zero_parts = parts
        .iter()
        .filter(|part| {
            part.mesh.euler_characteristic().0 == 2 && part.mesh.is_watertight_manifold()
        })
        .count();
    Ok(Row {
        name: display_name(path),
        vertices: mesh.vertices.len(),
        triangles: mesh.faces.len(),
        parts: parts.len(),
        chi,
        watertight: mesh.is_watertight_manifold(),
        connected: mesh.is_connected(),
        fill: mesh.enclosed_volume_ratio(),
        solid_parts,
        genus_zero_parts,
    })
}

/// Finds every .glb file under a directory.
fn collect_glb(directory: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_glb(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("glb") {
            out.push(path);
        }
    }
}

/// A short, readable name for a path.
fn display_name(path: &Path) -> String {
    let root = Path::new(".");
    path.strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string()
}
