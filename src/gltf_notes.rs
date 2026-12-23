//! Metadata note summarization for glTF 2.0 documents.

use serde_json::Value;

/// Summarizes glTF features handled, approximated, or ignored during geometry extraction.
pub(crate) fn metadata_notes(json: &Value) -> Vec<String> {
    let mut notes = Vec::new();
    let skins = json
        .get("skins")
        .and_then(Value::as_array)
        .map_or(0, |a| a.len());
    if skins > 0 {
        notes.push(format!(
            "contains {} skin(s): linear blend skinning applied",
            skins
        ));
    }
    let animations = json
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
    if let Some(materials) = json.get("materials").and_then(Value::as_array) {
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
    let images = json
        .get("images")
        .and_then(Value::as_array)
        .map_or(0, |a| a.len());
    if images > 0 {
        notes.push(format!(
            "contains {} embedded/referenced image texture(s) (ignored)",
            images
        ));
    }
    if let Some(meshes) = json.get("meshes").and_then(Value::as_array) {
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
