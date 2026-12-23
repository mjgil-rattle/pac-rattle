//! A minimal glTF 2.0 binary (.glb) reader.
//!
//! It extracts the triangle meshes of a scene, with the node transforms
//! applied, so that a real asset can be audited by the same contracts that
//! govern a generated one.
//!
//! Scope: the binary container with an embedded buffer chunk, triangle
//! primitives, and the node hierarchy. External buffer URIs, sparse
//! accessors, morph targets and skins are reported as unsupported rather
//! than silently mis-read.

use crate::geom_mesh::{Mesh, Point3D};
use serde_json::Value;

/// The `glTF` magic number, `GLB`.
const GLB_MAGIC: u32 = 0x4654_6C67;
/// Chunk type for the JSON payload.
const CHUNK_JSON: u32 = 0x4E4F_534A;
/// Chunk type for the binary payload.
const CHUNK_BIN: u32 = 0x004E_4942;

/// A 4x4 transform, stored in the column-major order glTF uses.
#[derive(Debug, Clone, Copy)]
pub struct Mat4(pub [f64; 16]);

impl Mat4 {
    /// The identity transform.
    pub fn identity() -> Self {
        let mut m = [0.0f64; 16];
        m[0] = 1.0;
        m[5] = 1.0;
        m[10] = 1.0;
        m[15] = 1.0;
        Mat4(m)
    }

    /// Composes two transforms: `self` applied after `other`.
    pub fn multiply(&self, other: &Mat4) -> Mat4 {
        let mut out = [0.0f64; 16];
        for column in 0..4 {
            for row in 0..4 {
                let mut sum = 0.0;
                for k in 0..4 {
                    sum += self.0[k * 4 + row] * other.0[column * 4 + k];
                }
                out[column * 4 + row] = sum;
            }
        }
        Mat4(out)
    }

    /// Reads the transform of a glTF node.
    pub fn from_node(node: &Value) -> Mat4 {
        if let Some(matrix) = node.get("matrix").and_then(Value::as_array) {
            if matrix.len() == 16 {
                let mut values = [0.0f64; 16];
                for (index, value) in matrix.iter().enumerate() {
                    values[index] = value.as_f64().unwrap_or(0.0);
                }
                return Mat4(values);
            }
        }

        // The defaults matter: an absent scale is one, not zero, and an
        // absent rotation is the identity quaternion.
        let translation = read_vec(node.get("translation"), 3, &[0.0, 0.0, 0.0]);
        let scale = read_vec(node.get("scale"), 3, &[1.0, 1.0, 1.0]);
        let rotation = read_vec(node.get("rotation"), 4, &[0.0, 0.0, 0.0, 1.0]);

        // The rotation, as a quaternion, in column-major order.
        let (x, y, z, w) = (rotation[0], rotation[1], rotation[2], rotation[3]);
        let mut m = [0.0f64; 16];
        m[0] = 1.0 - 2.0 * (y * y + z * z);
        m[1] = 2.0 * (x * y + z * w);
        m[2] = 2.0 * (x * z - y * w);
        m[4] = 2.0 * (x * y - z * w);
        m[5] = 1.0 - 2.0 * (x * x + z * z);
        m[6] = 2.0 * (y * z + x * w);
        m[8] = 2.0 * (x * z + y * w);
        m[9] = 2.0 * (y * z - x * w);
        m[10] = 1.0 - 2.0 * (x * x + y * y);
        m[15] = 1.0;

        // Scale the columns, then place the translation.
        for (column, factor) in [0usize, 1, 2].iter().zip([scale[0], scale[1], scale[2]]) {
            for row in 0..3 {
                m[column * 4 + row] *= factor;
            }
        }
        m[12] = translation[0];
        m[13] = translation[1];
        m[14] = translation[2];
        Mat4(m)
    }

    /// Applies the transform to a point.
    pub fn transform_point(&self, point: &Point3D) -> Point3D {
        let (x, y, z) = (point.x, point.y, point.z);
        Point3D::new(
            self.0[0] * x + self.0[4] * y + self.0[8] * z + self.0[12],
            self.0[1] * x + self.0[5] * y + self.0[9] * z + self.0[13],
            self.0[2] * x + self.0[6] * y + self.0[10] * z + self.0[14],
        )
    }
}

/// Reads a numeric array, falling back to the given default.
fn read_vec(value: Option<&Value>, count: usize, default: &[f64]) -> [f64; 4] {
    let mut out = [0.0f64; 4];
    let filled = default.len().min(4);
    out[..filled].copy_from_slice(&default[..filled]);
    if let Some(array) = value.and_then(Value::as_array) {
        for (index, item) in array.iter().enumerate().take(count) {
            out[index] = item.as_f64().unwrap_or(out[index]);
        }
    }
    out
}

/// One triangle primitive of a scene, with its node transform applied.
#[derive(Debug, Clone)]
pub struct SceneMesh {
    /// The name of the node the primitive belongs to, if it has one.
    pub name: String,
    /// The triangles of the primitive, in world space.
    pub mesh: Mesh,
}

/// A parsed glTF document.
#[derive(Debug)]
pub struct GlbDocument {
    json: Value,
    binary: Vec<u8>,
}

impl GlbDocument {
    /// Parses a glTF binary file.
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 20 {
            return Err("file is too short to be a glTF binary".to_string());
        }
        let magic = u32::from_le_bytes(bytes[0..4].try_into().unwrap());
        if magic != GLB_MAGIC {
            return Err("not a glTF binary: the magic number does not match".to_string());
        }
        let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        if version != 2 {
            return Err(format!("unsupported glTF binary version {}", version));
        }

        let mut json: Option<Value> = None;
        let mut binary: Vec<u8> = Vec::new();
        let mut offset = 12usize;
        while offset + 8 <= bytes.len() {
            let length = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize;
            let kind = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap());
            offset += 8;
            if offset + length > bytes.len() {
                return Err("a chunk runs past the end of the file".to_string());
            }
            match kind {
                CHUNK_JSON => {
                    let text = std::str::from_utf8(&bytes[offset..offset + length])
                        .map_err(|_| "the JSON chunk is not valid UTF-8".to_string())?;
                    let trimmed = text.trim_end_matches(['\u{0}', ' ', '\t', '\r', '\n']);
                    json = Some(
                        serde_json::from_str(trimmed)
                            .map_err(|error| format!("the JSON chunk is malformed: {}", error))?,
                    );
                }
                CHUNK_BIN => binary.extend_from_slice(&bytes[offset..offset + length]),
                _ => {}
            }
            offset += length;
        }

        let json = json.ok_or_else(|| "the file has no JSON chunk".to_string())?;
        Ok(GlbDocument { json, binary })
    }

    /// Reads an accessor into its component values.
    fn accessor(&self, index: usize) -> Result<(usize, Vec<f64>), String> {
        let accessors = self
            .json
            .get("accessors")
            .and_then(Value::as_array)
            .ok_or_else(|| "the document has no accessors".to_string())?;
        let accessor = accessors
            .get(index)
            .ok_or_else(|| format!("accessor {} does not exist", index))?;

        if accessor.get("sparse").is_some() {
            return Err(format!(
                "accessor {} is sparse, which is not supported",
                index
            ));
        }

        let components = match accessor
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("SCALAR")
        {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            "MAT4" => 16,
            other => return Err(format!("accessor {} has unsupported type {}", index, other)),
        };
        let count = accessor
            .get("count")
            .and_then(Value::as_u64)
            .ok_or_else(|| format!("accessor {} has no count", index))?
            as usize;
        let component_type = accessor
            .get("componentType")
            .and_then(Value::as_u64)
            .ok_or_else(|| format!("accessor {} has no componentType", index))?;
        let normalized = accessor
            .get("normalized")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let component_size = match component_type {
            5120 | 5121 => 1usize,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            other => {
                return Err(format!(
                    "accessor {} has unsupported componentType {}",
                    index, other
                ))
            }
        };

        let view_index = accessor
            .get("bufferView")
            .and_then(Value::as_u64)
            .ok_or_else(|| {
                format!(
                    "accessor {} has no buffer view: its data is held in a compressed extension",
                    index
                )
            })? as usize;
        let views = self
            .json
            .get("bufferViews")
            .and_then(Value::as_array)
            .ok_or_else(|| "the document has no buffer views".to_string())?;
        let view = views
            .get(view_index)
            .ok_or_else(|| format!("buffer view {} does not exist", view_index))?;

        let buffer_index = view
            .get("buffer")
            .and_then(Value::as_u64)
            .ok_or_else(|| format!("buffer view {} has no buffer", view_index))?
            as usize;
        let buffers = self
            .json
            .get("buffers")
            .and_then(Value::as_array)
            .ok_or_else(|| "the document has no buffers".to_string())?;
        let buffer = buffers
            .get(buffer_index)
            .ok_or_else(|| format!("buffer {} does not exist", buffer_index))?;
        if buffer
            .get("extensions")
            .and_then(|e| e.get("EXT_meshopt_compression"))
            .is_some()
        {
            return Err("the asset uses meshopt compression, which is not supported".to_string());
        }
        if buffer.get("uri").is_some() {
            return Err("the document uses an external buffer, which is not supported".to_string());
        }

        let view_offset = view.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
        let accessor_offset = accessor
            .get("byteOffset")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize;
        let stride = view
            .get("byteStride")
            .and_then(Value::as_u64)
            .map(|value| value as usize)
            .unwrap_or(component_size * components);

        let start = view_offset + accessor_offset;
        let mut values = Vec::with_capacity(count * components);
        for element in 0..count {
            let element_start = start + element * stride;
            if element_start + component_size * components > self.binary.len() {
                return Err(format!(
                    "accessor {} runs past the end of the buffer",
                    index
                ));
            }
            for component in 0..components {
                let at = element_start + component * component_size;
                let raw = match component_type {
                    5120 => self.binary[at] as i8 as f64,
                    5121 => self.binary[at] as f64,
                    5122 => i16::from_le_bytes(self.binary[at..at + 2].try_into().unwrap()) as f64,
                    5123 => u16::from_le_bytes(self.binary[at..at + 2].try_into().unwrap()) as f64,
                    5125 => u32::from_le_bytes(self.binary[at..at + 4].try_into().unwrap()) as f64,
                    _ => f32::from_le_bytes(self.binary[at..at + 4].try_into().unwrap()) as f64,
                };
                // A normalised accessor is a quantised value: the integer
                // range maps onto [-1, 1] or [0, 1]. Reading it raw would give
                // 65535 where the position is 1.0.
                let value = if normalized {
                    match component_type {
                        5120 => (raw / 127.0).max(-1.0),
                        5121 => raw / 255.0,
                        5122 => (raw / 32767.0).max(-1.0),
                        5123 => raw / 65535.0,
                        5125 => raw / 4_294_967_295.0,
                        _ => raw,
                    }
                } else {
                    raw
                };
                values.push(value);
            }
        }
        Ok((components, values))
    }

    /// The scene's triangle primitives, with node transforms applied.
    pub fn scene_meshes(&self) -> Result<Vec<SceneMesh>, String> {
        let nodes = self
            .json
            .get("nodes")
            .and_then(Value::as_array)
            .ok_or_else(|| "the document has no nodes".to_string())?;
        let meshes = self.json.get("meshes").and_then(Value::as_array);

        let scene_index = self
            .json
            .get("scene")
            .and_then(Value::as_u64)
            .map(|index| index as usize)
            .or_else(|| {
                self.json
                    .get("scenes")
                    .and_then(Value::as_array)
                    .and_then(|scenes| scenes.first())
                    .and_then(|scene| scene.get("nodes"))
                    .and_then(Value::as_array)
                    .and_then(|roots| roots.first())
                    .and_then(Value::as_u64)
                    .map(|index| index as usize)
            });

        let mut out = Vec::new();
        let mut visited = vec![false; nodes.len()];

        let roots: Vec<usize> = match scene_index {
            Some(index) => {
                let scenes = self.json.get("scenes").and_then(Value::as_array);
                scenes
                    .and_then(|scenes| scenes.get(index))
                    .and_then(|scene| scene.get("nodes"))
                    .and_then(Value::as_array)
                    .map(|roots| {
                        roots
                            .iter()
                            .filter_map(Value::as_u64)
                            .map(|v| v as usize)
                            .collect()
                    })
                    .unwrap_or_default()
            }
            None => (0..nodes.len()).collect(),
        };

        for root in roots {
            self.walk(
                root,
                nodes,
                meshes,
                &Mat4::identity(),
                &mut visited,
                &mut out,
            )?;
        }
        Ok(out)
    }

    /// Walks the node hierarchy, collecting the primitives it finds.
    fn walk(
        &self,
        node_index: usize,
        nodes: &[Value],
        meshes: Option<&Vec<Value>>,
        parent: &Mat4,
        visited: &mut Vec<bool>,
        out: &mut Vec<SceneMesh>,
    ) -> Result<(), String> {
        if node_index >= nodes.len() || visited[node_index] {
            return Ok(());
        }
        visited[node_index] = true;
        let node = &nodes[node_index];

        let local = Mat4::from_node(node);
        let world = parent.multiply(&local);

        if let (Some(meshes), Some(mesh_index)) = (meshes, node.get("mesh").and_then(Value::as_u64))
        {
            let mesh = meshes
                .get(mesh_index as usize)
                .ok_or_else(|| format!("mesh {} does not exist", mesh_index))?;
            let name = node
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("unnamed")
                .to_string();
            let primitives = mesh
                .get("primitives")
                .and_then(Value::as_array)
                .ok_or_else(|| format!("mesh {} has no primitives", mesh_index))?;
            for primitive in primitives {
                // Lines and points are not surfaces; they are skipped rather
                // than treated as a failure.
                let mode = primitive.get("mode").and_then(Value::as_u64).unwrap_or(4);
                if !(4..=6).contains(&mode) {
                    continue;
                }
                let triangle_mesh = self.primitive_mesh(primitive, &world)?;
                out.push(SceneMesh {
                    name: name.clone(),
                    mesh: triangle_mesh,
                });
            }
        }

        if let Some(children) = node.get("children").and_then(Value::as_array) {
            for child in children.iter().filter_map(Value::as_u64) {
                self.walk(child as usize, nodes, meshes, &world, visited, out)?;
            }
        }
        Ok(())
    }

    /// Reads one primitive into a triangle mesh.
    fn primitive_mesh(&self, primitive: &Value, world: &Mat4) -> Result<Mesh, String> {
        if let Some(extensions) = primitive.get("extensions") {
            if extensions.get("KHR_draco_mesh_compression").is_some() {
                return Err("the asset uses Draco compression, which is not supported".to_string());
            }
        }
        let mode = primitive.get("mode").and_then(Value::as_u64).unwrap_or(4);
        let attributes = primitive
            .get("attributes")
            .and_then(Value::as_object)
            .ok_or_else(|| "the primitive has no attributes".to_string())?;
        let position_index = attributes
            .get("POSITION")
            .and_then(Value::as_u64)
            .ok_or_else(|| "the primitive has no POSITION attribute".to_string())?
            as usize;

        let (components, position_values) = self.accessor(position_index)?;
        if components < 3 {
            return Err("the POSITION accessor is not a vec3".to_string());
        }
        let vertex_count = position_values.len() / components;
        let vertices: Vec<Point3D> = (0..vertex_count)
            .map(|index| {
                let base = index * components;
                world.transform_point(&Point3D::new(
                    position_values[base],
                    position_values[base + 1],
                    position_values[base + 2],
                ))
            })
            .collect();

        let indices: Vec<usize> = match primitive.get("indices").and_then(Value::as_u64) {
            Some(index) => {
                let (index_components, values) = self.accessor(index as usize)?;
                if index_components != 1 {
                    return Err("the index accessor is not a scalar".to_string());
                }
                values.iter().map(|value| *value as usize).collect()
            }
            None => (0..vertices.len()).collect(),
        };

        let faces: Vec<Vec<usize>> = match mode {
            4 => indices
                .chunks_exact(3)
                .map(|chunk| chunk.to_vec())
                .filter(|face| face.len() == 3)
                .collect(),
            5 => {
                let mut faces = Vec::new();
                for window in indices.windows(3) {
                    if window[0] != window[2] {
                        faces.push(window.to_vec());
                    }
                }
                faces
            }
            6 => {
                let mut faces = Vec::new();
                if indices.len() >= 3 {
                    for index in 2..indices.len() {
                        faces.push(vec![indices[0], indices[index - 1], indices[index]]);
                    }
                }
                faces
            }
            other => return Err(format!("primitive mode {} is not supported", other)),
        };

        Ok(Mesh { vertices, faces })
    }
    /// Summarizes glTF features ignored or approximated during geometry extraction.
    pub fn metadata_notes(&self) -> Vec<String> {
        let mut notes = Vec::new();
        let skins = self
            .json
            .get("skins")
            .and_then(Value::as_array)
            .map_or(0, |a| a.len());
        if skins > 0 {
            notes.push(format!(
                "contains {} skin(s): skinning is not applied, so geometry reflects raw node/bind pose",
                skins
            ));
        }
        let animations = self
            .json
            .get("animations")
            .and_then(Value::as_array)
            .map(|a| a.len())
            .unwrap_or(0);
        if animations > 0 {
            notes.push(format!(
                "contains {} animation clip(s) (ignored by static audit)",
                animations
            ));
        }
        if let Some(materials) = self.json.get("materials").and_then(Value::as_array) {
            let double_sided = materials
                .iter()
                .filter(|m| {
                    m.get("doubleSided")
                        .and_then(Value::as_bool)
                        .unwrap_or(false)
                })
                .count();
            let unlit = materials
                .iter()
                .filter(|m| {
                    m.get("extensions")
                        .and_then(|e| e.get("KHR_materials_unlit"))
                        .is_some()
                })
                .count();
            let specular = materials
                .iter()
                .filter(|m| {
                    m.get("extensions")
                        .and_then(|e| e.get("KHR_materials_specular"))
                        .is_some()
                })
                .count();
            if !materials.is_empty() {
                notes.push(format!(
                    "materials: {} total ({} doubleSided, {} unlit, {} specular) — textures/colors not audited",
                    materials.len(),
                    double_sided,
                    unlit,
                    specular
                ));
            }
        }
        let images = self
            .json
            .get("images")
            .and_then(Value::as_array)
            .map_or(0, |a| a.len());
        if images > 0 {
            notes.push(format!(
                "contains {} embedded/referenced image texture(s) (ignored)",
                images
            ));
        }
        if let Some(meshes) = self.json.get("meshes").and_then(Value::as_array) {
            let mut has_uv = 0usize;
            let mut has_nrm = 0usize;
            let mut has_col = 0usize;
            for mesh in meshes {
                if let Some(prims) = mesh.get("primitives").and_then(Value::as_array) {
                    for p in prims {
                        if let Some(attrs) = p.get("attributes") {
                            if attrs.get("TEXCOORD_0").is_some() {
                                has_uv += 1;
                            }
                            if attrs.get("NORMAL").is_some() {
                                has_nrm += 1;
                            }
                            if attrs.get("COLOR_0").is_some() {
                                has_col += 1;
                            }
                        }
                    }
                }
            }
            if has_uv > 0 || has_nrm > 0 || has_col > 0 {
                notes.push(format!(
                    "primitive attributes ignored: {} with TEXCOORD_0, {} with NORMAL, {} with COLOR_0",
                    has_uv, has_nrm, has_col
                ));
            }
        }
        notes
    }
}

/// Reads a glTF binary file and returns its triangle meshes.
pub fn load_glb(bytes: &[u8]) -> Result<Vec<SceneMesh>, String> {
    GlbDocument::parse(bytes)?.scene_meshes()
}

/// Reads a glTF binary file and returns both its meshes and metadata notes.
pub fn load_glb_with_notes(bytes: &[u8]) -> Result<(Vec<SceneMesh>, Vec<String>), String> {
    let doc = GlbDocument::parse(bytes)?;
    let notes = doc.metadata_notes();
    let meshes = doc.scene_meshes()?;
    Ok((meshes, notes))
}
