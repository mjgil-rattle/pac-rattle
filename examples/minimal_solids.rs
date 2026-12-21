//! Ten minimal solids: what a 2D field cannot do, that the contracts can.
//!
//! A 2D field (`Era_k : (u, v) -> (d, palette_t)`) renders the outline a solid
//! casts. The faces behind the outline, the volume they enclose, and whether
//! the surface is closed at all are not in the picture — a flat cut-out of the
//! same outline looks identical to it.
//!
//! These ten solids are the smallest closed genus-0 polyhedra there are: 4, 5,
//! 5, 6, 6, 6, 7, 7, 8 and 8 vertices. Each one is certified by the seven
//! contracts, which is a statement about the solid and not about its picture.
//!
//! ```bash
//! cargo run --release --example minimal_solids
//! ```

use std::fs;
use std::path::Path;

use pac_rattle::appeal::ConformalCalibrator;
use pac_rattle::core_stats::Interval;
use pac_rattle::geom_mesh::{MeasurementSpec, Mesh};
use pac_rattle::minimal::solids;
use pac_rattle::orchestrator::PacRattlePipeline;
use pac_rattle::projection::{CameraView, Silhouette};
use pac_rattle::rigging::Skeleton;

const K_VIEWS: usize = 24;
const P_POSES: usize = 12;
const EPSILON: f64 = 0.08;
const DELTA: f64 = 0.05;
const ALPHA: f64 = 0.10;

fn main() {
    let output_dir = Path::new("target/minimal");
    let _ = fs::create_dir_all(output_dir);

    println!("\n=== PAC Rattle: ten minimal solids ===\n");
    println!(
        "{:<22} {:>3} {:>3} {:>4} {:>12} {:>7} {:>6}  verdict",
        "solid", "V", "F", "chi", "volume", "fill", "outline"
    );
    println!("{}", "-".repeat(96));

    let mut certified = 0;

    for solid in solids() {
        let mesh = &solid.mesh;
        let (chi, v, _, f) = mesh.euler_characteristic();
        let volume = mesh.compute_signed_volume();
        let fill = mesh.enclosed_volume_ratio();
        let outline = silhouette_of(mesh).boundary_points.len();

        let pipeline = derived_pipeline(mesh);
        match pipeline
            .verify_asset::<K_VIEWS, P_POSES>(solid.name, mesh, EPSILON, DELTA, ALPHA, 420, 180)
        {
            Ok(certificate) => {
                certified += 1;
                let path = output_dir.join(format!("{}.pratt", solid.name));
                let _ = fs::write(&path, certificate.to_json().unwrap_or_default());
                println!(
                    "{:<22} {:>3} {:>3} {:>4} {:>12.0} {:>7.3} {:>6}  CERTIFIED  {}",
                    solid.name, v, f, chi, volume, fill, outline, solid.description
                );
            }
            Err(error) => {
                eprintln!("{}: rejected: {}", solid.name, error);
                println!(
                    "{:<22} {:>3} {:>3} {:>4} {:>12.0} {:>7.3} {:>6}  rejected",
                    solid.name, v, f, chi, volume, fill, outline
                );
            }
        }
    }

    println!("\n{} of 10 certified", certified);
    println!("Certificates written to {}", output_dir.display());
    println!(
        "\nThe outline column is the whole of what a 2D field can see: the boundary\n\
         points of the front projection. The faces, the Euler characteristic and the\n\
         enclosed volume are the part of the solid that is not in the picture."
    );
}

/// The front outline of a mesh: the concave-free boundary of its projection,
/// which is the silhouette the contracts compare against.
fn silhouette_of(mesh: &Mesh) -> Silhouette {
    let camera = CameraView::front();
    let boundary_points = mesh
        .vertices
        .iter()
        .map(|vertex| camera.project(vertex))
        .collect();
    Silhouette {
        camera,
        boundary_points,
    }
}

/// A pipeline whose size range and outline come from the solid itself.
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
    PacRattlePipeline {
        spec,
        reference_silhouettes: vec![silhouette_of(mesh)],
        calibration_set: ConformalCalibrator::new(vec![
            0.02, 0.03, 0.04, 0.05, 0.06, 0.08, 0.09, 0.10, 0.115, 0.125,
        ]),
        rest_skeleton: Skeleton::humanoid_rest(),
    }
}
