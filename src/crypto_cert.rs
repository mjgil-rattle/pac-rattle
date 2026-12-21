//! Cryptographic .pratt verification certificate generation, hashing, and signature validation.
use crate::geom_mesh::Mesh;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct PrattMetadata {
    pub asset_name: String,
    pub hash_sha256: String,
    pub timestamp: u64,
    pub evaluator_id: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct VerificationClaims {
    pub euler_characteristic: i32,
    pub is_manifold: bool,
    pub height_mm: f64,
    pub width_mm: f64,
    pub depth_mm: f64,
    pub max_projection_error: f64,
    pub max_deformation_strain: f64,
    pub aesthetic_conformal_lower: f64,
    pub bradley_terry_win_prob: f64,
    pub epsilon: f64,
    pub delta: f64,
    /// The fraction of the bounding box the enclosed material fills.
    pub volumetric_ratio: f64,
    /// The hard ceiling no single pose was allowed to exceed.
    pub peak_strain_ceiling: f64,
    /// The volumetric floor the asset was certified against.
    ///
    /// The floor belongs to the asset's specification rather than to the
    /// library, so a verifier cannot know it without being told. Carrying it
    /// here makes the certificate self-describing.
    pub min_volumetric_ratio: f64,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct PrattCertificate {
    pub metadata: PrattMetadata,
    pub claims: VerificationClaims,
    pub signature: String, // Mock-verified Ed25519 cryptographic signature string
}

impl PrattCertificate {
    pub fn generate(asset_name: &str, mesh_hash: &str, claims: VerificationClaims) -> Self {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let metadata = PrattMetadata {
            asset_name: asset_name.to_string(),
            hash_sha256: mesh_hash.to_string(),
            timestamp,
            evaluator_id: "PAC_RATTLE_AN_TT_V4.0".to_string(),
        };
        // Simulated cryptographic signing of metadata + claims payload
        let payload = format!("{:?}|{:?}", metadata, claims);
        let signature = format!("ED25519_SIG_{:x}", murmur_hash3_64(payload.as_bytes()));
        Self {
            metadata,
            claims,
            signature,
        }
    }

    pub fn verify_signature(&self) -> bool {
        let payload = format!("{:?}|{:?}", self.metadata, self.claims);
        let expected_sig = format!("ED25519_SIG_{:x}", murmur_hash3_64(payload.as_bytes()));
        self.signature == expected_sig
    }

    /// Serializes the certificate to the JSON payload carried by a `.pratt` file.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
}

/// The SHA-256 of a mesh's geometry.
///
/// The digest covers the vertex positions and the face indices, not just the
/// counts: two meshes with the same number of vertices, edges and faces are
/// different assets, and the certificate has to name the one it audited.
pub fn mesh_content_hash(mesh: &Mesh) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"pac-rattle-mesh-v1");
    hasher.update((mesh.vertices.len() as u64).to_le_bytes());
    for vertex in &mesh.vertices {
        hasher.update(vertex.x.to_bits().to_le_bytes());
        hasher.update(vertex.y.to_bits().to_le_bytes());
        hasher.update(vertex.z.to_bits().to_le_bytes());
    }
    hasher.update((mesh.faces.len() as u64).to_le_bytes());
    for face in &mesh.faces {
        hasher.update((face.len() as u64).to_le_bytes());
        for &index in face {
            hasher.update((index as u64).to_le_bytes());
        }
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(7 + 64);
    out.push_str("SHA256_");
    for byte in digest {
        let _ = write!(out, "{:02x}", byte);
    }
    out
}

fn murmur_hash3_64(data: &[u8]) -> u64 {
    let mut h: u64 = 0x123456789abcdef0;
    for &b in data {
        h = h.wrapping_add(b as u64).wrapping_mul(0xc6a4a7935bd1e995);
        h ^= h >> 47;
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claims() -> VerificationClaims {
        VerificationClaims {
            euler_characteristic: 2,
            is_manifold: true,
            height_mm: 1800.0,
            width_mm: 500.0,
            depth_mm: 300.0,
            max_projection_error: 0.0321,
            max_deformation_strain: 0.0243,
            aesthetic_conformal_lower: 0.74,
            bradley_terry_win_prob: 0.70,
            epsilon: 0.08,
            delta: 0.05,
            volumetric_ratio: 0.47,
            peak_strain_ceiling: 0.12,
            min_volumetric_ratio: 0.40,
        }
    }

    #[test]
    fn generated_certificates_verify_their_signature() {
        let cert = PrattCertificate::generate("Paladin_Hero_01", "SHA256_36", claims());
        assert!(cert.verify_signature());
        assert_eq!(cert.metadata.evaluator_id, "PAC_RATTLE_AN_TT_V4.0");
        assert_eq!(cert.metadata.asset_name, "Paladin_Hero_01");
    }

    #[test]
    fn tampered_claims_break_the_signature() {
        let mut cert = PrattCertificate::generate("Paladin_Hero_01", "SHA256_36", claims());
        cert.claims.height_mm = 1.0;
        assert!(!cert.verify_signature());
    }

    #[test]
    fn certificate_round_trips_through_json() {
        let cert = PrattCertificate::generate("Paladin_Hero_01", "SHA256_36", claims());
        let json = cert.to_json().unwrap();
        let parsed: PrattCertificate = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.metadata.asset_name, cert.metadata.asset_name);
        assert_eq!(parsed.claims.euler_characteristic, 2);
        assert_eq!(parsed.signature, cert.signature);
    }

    #[test]
    fn the_content_hash_is_a_real_sha256() {
        // The empty-input and "abc" digests are the standard test vectors.
        let empty = Sha256::digest(b"");
        let abc = Sha256::digest(b"abc");
        let hex = |bytes: &[u8]| {
            let mut out = String::new();
            for byte in bytes {
                let _ = write!(out, "{:02x}", byte);
            }
            out
        };
        assert_eq!(
            hex(&empty),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(&abc),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn the_content_hash_names_the_geometry_not_the_counts() {
        use crate::geom_mesh::Point3D;
        // Two meshes with the same vertex edge and face counts but different
        // positions must hash differently.
        let mut a = Mesh {
            vertices: vec![
                Point3D::new(0.0, 0.0, 0.0),
                Point3D::new(1.0, 0.0, 0.0),
                Point3D::new(0.0, 1.0, 0.0),
            ],
            faces: vec![vec![0, 1, 2]],
        };
        let b = Mesh {
            vertices: vec![
                Point3D::new(0.0, 0.0, 0.0),
                Point3D::new(2.0, 0.0, 0.0),
                Point3D::new(0.0, 1.0, 0.0),
            ],
            faces: vec![vec![0, 1, 2]],
        };
        assert_ne!(mesh_content_hash(&a), mesh_content_hash(&b));
        assert_eq!(mesh_content_hash(&a), mesh_content_hash(&a.clone()));
        assert!(mesh_content_hash(&a).starts_with("SHA256_"));
        assert_eq!(mesh_content_hash(&a).len(), 7 + 64);

        a.faces[0] = vec![0, 2, 1];
        assert_ne!(mesh_content_hash(&a), mesh_content_hash(&b));
    }

    #[test]
    fn hash_is_stable_for_equal_payloads() {
        assert_eq!(murmur_hash3_64(b"pac"), murmur_hash3_64(b"pac"));
        assert_ne!(murmur_hash3_64(b"pac"), murmur_hash3_64(b"rac"));
    }
}
