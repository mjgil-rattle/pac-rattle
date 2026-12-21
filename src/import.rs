//! Format detection and canonicalisation for imported assets.
//!
//! The contracts in this crate are statements about a *surface*: a closed
//! manifold with a known topology, measured in world space. An asset file is
//! none of those things until it has been read, transformed into world space,
//! split into its parts and welded. This module is that step, so that the CLI
//! and the survey agree on what an "imported mesh" is.
//!
//! # Why parts, and why welding
//!
//! Two things about real glTF binary files drive the design:
//!
//! * A model is usually **several primitives**, not one surface. Asking the
//!   topological contracts about the merged model is almost always the wrong
//!   question — in a corpus of 1,849 assets only 162 whole models are a
//!   closed genus-0 surface, while 4,025 of their 10,206 parts are. So an
//!   import returns [`Part`]s, and the caller decides whether to audit a part
//!   or the merged model.
//! * Vertices are **unwelded**: every triangle carries its own copy of each
//!   corner. The Euler characteristic of an unwelded cube is 6, not 2. So
//!   every part is welded by position before it leaves this module.

use crate::geom_mesh::Mesh;
use crate::gltf;
use std::path::Path;

/// A tolerance for welding, relative to a part's bounding-box diagonal.
///
/// Two vertices that share a position within this distance are the same
/// vertex. It is small enough not to merge distinct features and large enough
/// to survive the float rounding of an exporter.
const WELD_TOLERANCE: f64 = 1e-6;

/// The file formats this crate can import.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// A glTF 2.0 binary (`.glb`).
    GltfBinary,
    /// The simple `{vertices, faces}` JSON this crate also emits.
    MeshJson,
}

/// A named piece of an imported asset.
#[derive(Debug, Clone)]
pub struct Part {
    /// The node the primitive belonged to, or the file stem for mesh JSON.
    pub name: String,
    /// The triangles of the part, in world space, welded.
    pub mesh: Mesh,
}

/// The result of importing an asset file.
#[derive(Debug, Clone)]
pub struct Imported {
    /// The format the asset was read from.
    pub format: Format,
    /// One entry per triangle primitive, welded.
    pub parts: Vec<Part>,
    /// What the import did to the geometry, in plain language.
    pub notes: Vec<String>,
}

impl Imported {
    /// Reads an asset file and canonicalises it.
    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
        let mut imported = Self::from_bytes(&bytes)?;
        if imported.format == Format::MeshJson {
            let stem = path
                .file_stem()
                .and_then(|value| value.to_str())
                .unwrap_or("Asset")
                .to_string();
            for part in &mut imported.parts {
                part.name = stem.clone();
            }
        }
        Ok(imported)
    }

    /// Reads an asset from memory. The format is decided by the bytes, not by
    /// the file name: a glTF binary starts with `glTF`.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.starts_with(b"glTF") {
            let scene = gltf::load_glb(bytes)?;
            let raw: Vec<Part> = scene
                .into_iter()
                .map(|part| Part {
                    name: part.name,
                    mesh: part.mesh,
                })
                .collect();
            Ok(weld_parts(Format::GltfBinary, raw))
        } else {
            let text = std::str::from_utf8(bytes).map_err(|error| error.to_string())?;
            let mesh: Mesh = serde_json::from_str(text).map_err(|error| error.to_string())?;
            Ok(weld_parts(
                Format::MeshJson,
                vec![Part {
                    name: "mesh".to_string(),
                    mesh,
                }],
            ))
        }
    }

    /// Every part merged into one mesh, welded again across the part
    /// boundaries, which is what a whole-model audit is asked about.
    pub fn merged(&self) -> Mesh {
        let mut vertices = Vec::new();
        let mut faces = Vec::new();
        for part in &self.parts {
            let offset = vertices.len();
            vertices.extend(part.mesh.vertices.iter().copied());
            for face in &part.mesh.faces {
                faces.push(face.iter().map(|index| index + offset).collect());
            }
        }
        let mesh = Mesh { vertices, faces };
        mesh.welded(weld_tolerance(&mesh))
    }
}

/// Welds every part and records what that did.
fn weld_parts(format: Format, parts: Vec<Part>) -> Imported {
    let mut notes = Vec::new();
    let mut before_vertices = 0usize;
    let mut after_vertices = 0usize;
    let mut welded = Vec::with_capacity(parts.len());

    for part in parts {
        before_vertices += part.mesh.vertices.len();
        let mesh = part.mesh.welded(weld_tolerance(&part.mesh));
        after_vertices += mesh.vertices.len();
        welded.push(Part {
            name: part.name,
            mesh,
        });
    }

    if after_vertices < before_vertices {
        notes.push(format!(
            "welded {} vertex references to {} distinct positions",
            before_vertices, after_vertices
        ));
    }

    Imported {
        format,
        parts: welded,
        notes,
    }
}

/// The welding tolerance for a mesh: a tiny fraction of its own diagonal.
fn weld_tolerance(mesh: &Mesh) -> f64 {
    let (min_pt, max_pt) = mesh.bounding_box();
    let diagonal = ((max_pt.x - min_pt.x).powi(2)
        + (max_pt.y - min_pt.y).powi(2)
        + (max_pt.z - min_pt.z).powi(2))
    .sqrt();
    diagonal.max(1.0) * WELD_TOLERANCE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mesh_json_is_one_part_named_after_the_file() {
        let mesh = Mesh {
            vertices: vec![
                crate::geom_mesh::Point3D::new(0.0, 0.0, 0.0),
                crate::geom_mesh::Point3D::new(1.0, 0.0, 0.0),
                crate::geom_mesh::Point3D::new(0.0, 1.0, 0.0),
            ],
            faces: vec![vec![0, 1, 2]],
        };
        let text = serde_json::to_string(&mesh).unwrap();
        let imported = Imported::from_bytes(text.as_bytes()).unwrap();
        assert_eq!(imported.format, Format::MeshJson);
        assert_eq!(imported.parts.len(), 1);
        assert_eq!(imported.parts[0].mesh.faces.len(), 1);
    }

    #[test]
    fn a_glb_is_recognised_by_its_magic_number_not_its_extension() {
        let bytes = b"glTF\x02\x00\x00\x00";
        let error = Imported::from_bytes(bytes).unwrap_err();
        // It is routed to the glTF reader, which complains about the length
        // rather than the JSON parser complaining about the text.
        assert!(
            error.contains("too short") || error.contains("glTF"),
            "unexpected error: {}",
            error
        );
    }

    #[test]
    fn welding_is_recorded_as_a_note() {
        // Four corners, each duplicated, forming a quad.
        let mut vertices = Vec::new();
        for _ in 0..2 {
            vertices.push(crate::geom_mesh::Point3D::new(0.0, 0.0, 0.0));
            vertices.push(crate::geom_mesh::Point3D::new(10.0, 0.0, 0.0));
            vertices.push(crate::geom_mesh::Point3D::new(10.0, 10.0, 0.0));
            vertices.push(crate::geom_mesh::Point3D::new(0.0, 10.0, 0.0));
        }
        let mesh = Mesh {
            vertices,
            faces: vec![vec![0, 1, 2, 3], vec![4, 5, 6, 7]],
        };
        let text = serde_json::to_string(&mesh).unwrap();
        let imported = Imported::from_bytes(text.as_bytes()).unwrap();
        assert_eq!(imported.parts[0].mesh.vertices.len(), 4);
        assert!(
            imported.notes.iter().any(|note| note.contains("welded")),
            "notes were {:?}",
            imported.notes
        );
    }

    #[test]
    fn the_merged_mesh_carries_every_part() {
        let a = Mesh {
            vertices: vec![
                crate::geom_mesh::Point3D::new(0.0, 0.0, 0.0),
                crate::geom_mesh::Point3D::new(1.0, 0.0, 0.0),
                crate::geom_mesh::Point3D::new(0.0, 1.0, 0.0),
            ],
            faces: vec![vec![0, 1, 2]],
        };
        let mut b = a.clone();
        for vertex in &mut b.vertices {
            vertex.x += 10.0;
        }
        let imported = Imported {
            format: Format::GltfBinary,
            parts: vec![
                Part {
                    name: "a".to_string(),
                    mesh: a.clone(),
                },
                Part {
                    name: "b".to_string(),
                    mesh: b,
                },
            ],
            notes: Vec::new(),
        };
        let merged = imported.merged();
        assert_eq!(merged.vertices.len(), 6);
        assert_eq!(merged.faces.len(), 2);
    }

    #[test]
    fn merging_welds_coincident_parts_together() {
        // Two coincident copies of one triangle are one triangle once the
        // merged model is welded.
        let a = Mesh {
            vertices: vec![
                crate::geom_mesh::Point3D::new(0.0, 0.0, 0.0),
                crate::geom_mesh::Point3D::new(1.0, 0.0, 0.0),
                crate::geom_mesh::Point3D::new(0.0, 1.0, 0.0),
            ],
            faces: vec![vec![0, 1, 2]],
        };
        let imported = Imported {
            format: Format::GltfBinary,
            parts: vec![
                Part {
                    name: "a".to_string(),
                    mesh: a.clone(),
                },
                Part {
                    name: "b".to_string(),
                    mesh: a,
                },
            ],
            notes: Vec::new(),
        };
        let merged = imported.merged();
        assert_eq!(merged.vertices.len(), 3);
        assert_eq!(merged.faces.len(), 2);
    }
}
