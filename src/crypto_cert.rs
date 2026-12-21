//! Cryptographic .pratt verification certificate generation, hashing, and signature validation.
use serde::{Deserialize, Serialize};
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
            evaluator_id: "PAC_RATTLE_AN_TT_V3.0".to_string(),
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
        }
    }

    #[test]
    fn generated_certificates_verify_their_signature() {
        let cert = PrattCertificate::generate("Paladin_Hero_01", "SHA256_36", claims());
        assert!(cert.verify_signature());
        assert_eq!(cert.metadata.evaluator_id, "PAC_RATTLE_AN_TT_V3.0");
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
    fn hash_is_stable_for_equal_payloads() {
        assert_eq!(murmur_hash3_64(b"pac"), murmur_hash3_64(b"pac"));
        assert_ne!(murmur_hash3_64(b"pac"), murmur_hash3_64(b"rac"));
    }
}
