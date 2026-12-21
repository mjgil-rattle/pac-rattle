//! Ten assets generated from scratch and certified by the seven contracts.
//!
//! The design in `docs/scope.md` is that PAC Rattle's strength is the
//! *contract plus generator* pair: a generator written against the contracts,
//! and a certificate that says exactly what was proven. This example is that
//! pair, ten times over.
//!
//! Each design in `pac_rattle::generate` builds its geometry from a handful of
//! numbers and declares the size range, the fill floor and the front outline
//! it is drawn against. Nothing is read from disk.
//!
//! ```bash
//! cargo run --release --example from_scratch
//! ```
//!
//! The certificates are written to `target/from-scratch/`.

use std::fs;
use std::path::Path;

use pac_rattle::appeal::ConformalCalibrator;
use pac_rattle::generate::designs;
use pac_rattle::orchestrator::PacRattlePipeline;
use pac_rattle::rigging::Skeleton;

const K_VIEWS: usize = 40;
const P_POSES: usize = 20;
const EPSILON: f64 = 0.08;
const DELTA: f64 = 0.05;
const ALPHA: f64 = 0.10;
const BT_WINS_A: usize = 420;
const BT_WINS_B: usize = 180;

fn main() {
    let output_dir = Path::new("target/from-scratch");
    let _ = fs::create_dir_all(output_dir);

    println!("\n=== PAC Rattle: ten assets generated from scratch ===\n");
    println!(
        "{:<12} {:>5} {:>5} {:>5} {:>4} {:>7}  {:<10} shape",
        "design", "V", "E", "F", "chi", "fill", "verdict"
    );
    println!("{}", "-".repeat(104));

    let mut certified = 0;
    let mut failures = 0;

    for design in designs() {
        let mesh = design.mesh();
        let (chi, v, e, f) = mesh.euler_characteristic();
        let fill = mesh.enclosed_volume_ratio();

        let pipeline = PacRattlePipeline {
            spec: design.spec(),
            reference_silhouettes: vec![design.silhouette()],
            calibration_set: ConformalCalibrator::new(vec![
                0.02, 0.03, 0.04, 0.05, 0.06, 0.08, 0.09, 0.10, 0.115, 0.125,
            ]),
            rest_skeleton: Skeleton::humanoid_rest(),
        };

        // The pipeline narrates its seven audits on stdout; the summary table
        // stays readable by writing it after each design is done.
        let result = pipeline.verify_asset::<K_VIEWS, P_POSES>(
            design.name,
            &mesh,
            EPSILON,
            DELTA,
            ALPHA,
            BT_WINS_A,
            BT_WINS_B,
        );

        let (verdict, note) = match result {
            Ok(certificate) => {
                certified += 1;
                let path = output_dir.join(format!("{}.pratt", design.name));
                let _ = fs::write(&path, certificate.to_json().unwrap_or_default());
                ("CERTIFIED", design.description)
            }
            Err(error) => {
                failures += 1;
                eprintln!("{}: rejected: {}", design.name, error);
                ("rejected", design.description)
            }
        };

        println!(
            "{:<12} {:>5} {:>5} {:>5} {:>4} {:>7.3}  {:<10} {}",
            design.name, v, e, f, chi, fill, verdict, note
        );
    }

    println!("\n{} certified, {} rejected", certified, failures);
    println!("Certificates written to {}", output_dir.display());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_ten_designs_are_certified() {
        for design in designs() {
            let mesh = design.mesh();
            let pipeline = PacRattlePipeline {
                spec: design.spec(),
                reference_silhouettes: vec![design.silhouette()],
                calibration_set: ConformalCalibrator::new(vec![
                    0.02, 0.03, 0.04, 0.05, 0.06, 0.08, 0.09, 0.10, 0.115, 0.125,
                ]),
                rest_skeleton: Skeleton::humanoid_rest(),
            };
            let certificate = pipeline
                .verify_asset::<8, 4>(
                    design.name,
                    &mesh,
                    EPSILON,
                    DELTA,
                    ALPHA,
                    BT_WINS_A,
                    BT_WINS_B,
                )
                .unwrap_or_else(|error| panic!("{}: {}", design.name, error));
            assert!(certificate.verify_signature(), "{}", design.name);
            assert_eq!(certificate.claims.euler_characteristic, 2);
            assert!(certificate.claims.is_manifold);
            assert!(certificate.claims.max_projection_error <= EPSILON);
            assert!(
                certificate.claims.volumetric_ratio >= certificate.claims.min_volumetric_ratio,
                "{}",
                design.name
            );
        }
    }
}
