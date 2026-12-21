//! A specification file: the contract an asset is certified against.
//!
//! The certificate records the SHA-256 of the specification it was certified
//! against, so the specification has to be something that can be written down
//! and handed to someone else. This is that file: a JSON document naming the
//! measurement window, the reference outlines, and the three audit levels.

use crate::core_stats::Interval;
use crate::geom_mesh::MeasurementSpec;
use crate::projection::Silhouette;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// A named contract: what the asset must be, and how sure the audit is.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Spec {
    /// A name for the asset class this contract describes.
    pub name: String,
    /// The measurement window, the fill floor, the genus bound and the wall
    /// thickness floor.
    pub measurement: MeasurementSpec,
    /// The outlines the asset's front projection must match.
    pub silhouettes: Vec<Silhouette>,
    /// The projection and strain tolerance.
    pub epsilon: f64,
    /// The family-wise failure probability.
    pub delta: f64,
    /// The conformal level.
    pub alpha: f64,
}

impl Spec {
    /// Reads a specification from a JSON file.
    pub fn load(path: &Path) -> Result<Spec, String> {
        let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
        serde_json::from_str(&text).map_err(|error| error.to_string())
    }

    /// Writes the specification to a JSON file.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|error| error.to_string())?;
        std::fs::write(path, text).map_err(|error| error.to_string())
    }

    /// The SHA-256 the certificate records: the measurement window and the
    /// reference outlines.
    pub fn hash(&self) -> String {
        crate::crypto_cert::spec_hash(&self.measurement, &self.silhouettes)
    }
}

/// The reference specification for the humanoid the crate certifies by
/// default: 1800 x 500 x 300 mm within tolerance, a fill floor of 0.40, genus
/// 0, no wall-thickness floor, and the front outline of the reference mesh.
pub fn reference_spec() -> Spec {
    Spec {
        name: "reference_humanoid".to_string(),
        measurement: MeasurementSpec {
            height_mm: Interval::new(1780.0, 1820.0),
            width_mm: Interval::new(480.0, 520.0),
            depth_mm: Interval::new(280.0, 320.0),
            min_volumetric_ratio: 0.40,
            max_genus: 0,
            min_wall_thickness_mm: 0.0,
        },
        silhouettes: vec![Silhouette {
            camera: crate::projection::CameraView::front(),
            boundary_points: vec![
                (-250.0, 0.0),
                (250.0, 0.0),
                (-125.0, 1350.0),
                (125.0, 1350.0),
                (-50.0, 1800.0),
                (50.0, 1800.0),
            ],
        }],
        epsilon: 0.08,
        delta: 0.05,
        alpha: 0.10,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spec_round_trips_through_its_file() {
        let spec = reference_spec();
        let path = std::env::temp_dir().join("pac-rattle-spec-test.json");
        spec.save(&path).expect("the spec should save");
        let loaded = Spec::load(&path).expect("the spec should load");
        assert_eq!(loaded.name, spec.name);
        assert_eq!(loaded.measurement.max_genus, spec.measurement.max_genus);
        assert_eq!(loaded.hash(), spec.hash());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn the_spec_hash_follows_the_specification() {
        let spec = reference_spec();
        let mut other = spec.clone();
        other.measurement.min_volumetric_ratio = 0.5;
        assert_ne!(spec.hash(), other.hash());
        assert!(spec.hash().starts_with("SHA256_"));
    }
}
