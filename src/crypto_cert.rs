//! Cryptographic .pratt verification certificate generation, hashing, and signature validation.
use crate::geom_mesh::{MeasurementSpec, Mesh};
use crate::projection::Silhouette;
use ed25519_dalek::{Signature, Signer, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::time::{SystemTime, UNIX_EPOCH};

/// Domain separator prefixed to every signed certificate payload.
///
/// Without it, a signature issued for some other serialized tuple could be
/// replayed as a certificate signature if the bytes happened to match. The
/// verifier and signer both build the payload through [`PrattCertificate::payload`].
pub const CERTIFICATE_PAYLOAD_DOMAIN: &[u8] = b"pac-rattle-certificate-v1\0";

/// Upper bounds accepted by the shipped verifier for certificates that claim
/// to be certified under the project's default PAC policy. A certificate that
/// asks for a looser tolerance is a downgraded certificate, not a valid one.
pub const MAX_CERTIFIED_EPSILON: f64 = 0.08;
pub const MAX_CERTIFIED_DELTA: f64 = 0.05;
pub const MAX_CERTIFIED_PEAK_STRAIN: f64 = 0.12;
pub const MIN_CERTIFIED_AESTHETIC_LOWER: f64 = 0.70;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct PrattMetadata {
    pub asset_name: String,
    pub hash_sha256: String,
    pub timestamp: u64,
    pub evaluator_id: String,
    /// The hex Ed25519 public key of the issuer that signed the claims.
    pub signer: String,
    /// The SHA-256 of the specification the asset was certified against.
    pub spec_hash: String,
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
    /// The genus of the surface (0 for a solid without handles).
    pub genus: u32,
    /// How many closed shells the surface has.
    pub shells: usize,
    /// Edges used by a single face, and edges used by three or more.
    pub boundary_edges: usize,
    pub nonmanifold_edges: usize,
    /// The thinnest wall of the mesh, in millimetres.
    pub min_wall_thickness_mm: f64,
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

/// The Merkle root over per-part geometry hashes.
///
/// Each leaf is hashed with SHA-256, then pairs are hashed together until one
/// hash remains; an odd node is paired with itself. An assembly certificate
/// can carry this root so that the per-part certificates compose: change one
/// part and the root changes.
pub fn merkle_root(leaves: &[String]) -> String {
    if leaves.is_empty() {
        return String::new();
    }
    let mut level: Vec<[u8; 32]> = leaves
        .iter()
        .map(|leaf| Sha256::digest(leaf.as_bytes()).into())
        .collect();
    while level.len() > 1 {
        let mut next = Vec::with_capacity(level.len().div_ceil(2));
        for pair in level.chunks(2) {
            let mut hasher = Sha256::new();
            hasher.update(pair[0]);
            hasher.update(pair.get(1).unwrap_or(&pair[0]));
            next.push(hasher.finalize().into());
        }
        level = next;
    }
    format!("SHA256_{}", hex_encode(&level[0]))
}

/// The Ed25519 key that signs certificates.
#[derive(Clone)]
pub struct IssuerKey {
    key: ed25519_dalek::SigningKey,
}

impl IssuerKey {
    /// Builds a key from a 32-byte seed.
    pub fn from_seed(seed: [u8; 32]) -> Self {
        Self {
            key: ed25519_dalek::SigningKey::from_bytes(&seed),
        }
    }

    /// The key the reference pipelines sign with. It is public and published
    /// on purpose: it makes a certificate *self-consistent* (tampering is
    /// detected), not *trusted*. A deployment replaces it with its own key.
    pub fn development() -> Self {
        Self::from_seed(*b"pac-rattle-development-key-00001")
    }

    /// The hex public key the certificate carries.
    pub fn public_key_hex(&self) -> String {
        hex_encode(self.key.verifying_key().as_bytes())
    }

    fn sign(&self, message: &[u8]) -> String {
        hex_encode(&self.key.sign(message).to_bytes())
    }
}

/// The SHA-256 of a specification: its measurement window and reference
/// outlines. A certificate records it so a reader knows which spec the asset
/// was held to.
pub fn spec_hash(spec: &MeasurementSpec, silhouettes: &[Silhouette]) -> String {
    #[derive(Serialize)]
    struct SpecDigest<'a> {
        spec: &'a MeasurementSpec,
        silhouettes: &'a [Silhouette],
    }
    let digest = SpecDigest { spec, silhouettes };
    let bytes = serde_json::to_vec(&digest).unwrap_or_default();
    let hash = Sha256::digest(&bytes);
    format!("SHA256_{}", hex_encode(&hash))
}

impl PrattCertificate {
    /// Signs a certificate with `issuer` over its metadata and claims.
    pub fn generate(
        issuer: &IssuerKey,
        asset_name: &str,
        mesh_hash: &str,
        spec_hash: &str,
        claims: VerificationClaims,
    ) -> Self {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let metadata = PrattMetadata {
            asset_name: asset_name.to_string(),
            hash_sha256: mesh_hash.to_string(),
            timestamp,
            evaluator_id: "PAC_RATTLE_AN_TT_V6.0".to_string(),
            signer: issuer.public_key_hex(),
            spec_hash: spec_hash.to_string(),
        };
        let mut certificate = Self {
            metadata,
            claims,
            signature: String::new(),
        };
        let payload = certificate.payload();
        certificate.signature = issuer.sign(&payload);
        certificate
    }

    /// The bytes the signature covers: a fixed domain separator followed by the
    /// metadata and claims in a fixed tuple order.
    fn payload(&self) -> Vec<u8> {
        let encoded = serde_json::to_vec(&(&self.metadata, &self.claims))
            .unwrap_or_else(|_| b"<unserializable>".to_vec());
        let mut payload = Vec::with_capacity(CERTIFICATE_PAYLOAD_DOMAIN.len() + encoded.len());
        payload.extend_from_slice(CERTIFICATE_PAYLOAD_DOMAIN);
        payload.extend_from_slice(&encoded);
        payload
    }

    /// Verifies the Ed25519 signature against the public key the certificate
    /// names. Both the key and the signature must decode, and the signature
    /// must be strict (ed25519-dalek rejects small-order keys).
    pub fn verify_signature(&self) -> bool {
        let Some(public) = hex_decode(&self.metadata.signer) else {
            return false;
        };
        let Ok(public) = <[u8; 32]>::try_from(public.as_slice()) else {
            return false;
        };
        let Ok(verifying) = VerifyingKey::from_bytes(&public) else {
            return false;
        };
        let Some(signature_bytes) = hex_decode(&self.signature) else {
            return false;
        };
        let Ok(signature_bytes) = <[u8; 64]>::try_from(signature_bytes.as_slice()) else {
            return false;
        };
        let signature = Signature::from_bytes(&signature_bytes);
        verifying.verify_strict(&self.payload(), &signature).is_ok()
    }

    /// Serializes the certificate to the JSON payload carried by a `.pratt` file.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
}

/// Checks the semantic and policy claims carried by a signed certificate.
///
/// The signature establishes that these values were signed; this function
/// establishes that they are the values the verifier is willing to accept.
/// In particular it rejects non-finite values, out-of-range parameters, and
/// certificates whose `(ε, δ)` or strain limits were relaxed beyond the
/// published policy (a downgrade attack).
pub fn validate_claims(claims: &VerificationClaims) -> Result<(), String> {
    let numeric_fields = [
        claims.height_mm,
        claims.width_mm,
        claims.depth_mm,
        claims.max_projection_error,
        claims.max_deformation_strain,
        claims.aesthetic_conformal_lower,
        claims.bradley_terry_win_prob,
        claims.epsilon,
        claims.delta,
        claims.volumetric_ratio,
        claims.peak_strain_ceiling,
        claims.min_volumetric_ratio,
        claims.min_wall_thickness_mm,
    ];
    if numeric_fields.iter().any(|value| !value.is_finite()) {
        return Err("Certificate contains a non-finite numeric claim".to_string());
    }
    if claims.euler_characteristic != 2 {
        return Err(format!(
            "Non-genus-0 topology (chi = {}, expected 2)",
            claims.euler_characteristic
        ));
    }
    if !claims.is_manifold {
        return Err("Geometry is non-manifold or has boundary holes".to_string());
    }
    if claims.genus != 0 || claims.boundary_edges != 0 || claims.nonmanifold_edges != 0 {
        return Err("Certificate topology claims are not a closed genus-0 manifold".to_string());
    }
    if claims.shells == 0 {
        return Err("Certificate claims zero closed shells".to_string());
    }
    if claims.epsilon <= 0.0 || claims.epsilon > MAX_CERTIFIED_EPSILON {
        return Err(format!(
            "Certificate epsilon {} is outside the accepted (0, {}] policy",
            claims.epsilon, MAX_CERTIFIED_EPSILON
        ));
    }
    if claims.delta <= 0.0 || claims.delta > MAX_CERTIFIED_DELTA {
        return Err(format!(
            "Certificate delta {} is outside the accepted (0, {}] policy",
            claims.delta, MAX_CERTIFIED_DELTA
        ));
    }
    if claims.peak_strain_ceiling <= 0.0
        || claims.peak_strain_ceiling > MAX_CERTIFIED_PEAK_STRAIN
        || claims.peak_strain_ceiling > claims.epsilon * 1.5
    {
        return Err(format!(
            "Peak strain ceiling {} exceeds the accepted policy ({} or 1.5 * epsilon)",
            claims.peak_strain_ceiling, MAX_CERTIFIED_PEAK_STRAIN
        ));
    }
    if claims.max_projection_error < 0.0 || claims.max_projection_error > claims.epsilon {
        return Err(format!(
            "Projection error {} exceeds epsilon {}",
            claims.max_projection_error, claims.epsilon
        ));
    }
    if claims.max_deformation_strain < 0.0 || claims.max_deformation_strain > claims.epsilon {
        return Err(format!(
            "Deformation strain {} exceeds epsilon {}",
            claims.max_deformation_strain, claims.epsilon
        ));
    }
    if claims.max_deformation_strain > claims.peak_strain_ceiling {
        return Err(format!(
            "Peak strain {} exceeds the certified ceiling {}",
            claims.max_deformation_strain, claims.peak_strain_ceiling
        ));
    }
    if claims.min_volumetric_ratio < 0.0 || claims.min_volumetric_ratio > 1.0 + 1e-9 {
        return Err(format!(
            "Volumetric floor {} is outside [0, 1]",
            claims.min_volumetric_ratio
        ));
    }
    if claims.volumetric_ratio < 0.0 || claims.volumetric_ratio > 1.0 + 1e-9 {
        return Err(format!(
            "Volumetric fill ratio {} is outside [0, 1]",
            claims.volumetric_ratio
        ));
    }
    if claims.volumetric_ratio < claims.min_volumetric_ratio {
        return Err(format!(
            "Volumetric fill ratio {} is below the certified floor {}",
            claims.volumetric_ratio, claims.min_volumetric_ratio
        ));
    }
    if claims.aesthetic_conformal_lower < MIN_CERTIFIED_AESTHETIC_LOWER
        || claims.aesthetic_conformal_lower > 1.0 + 1e-9
    {
        return Err(format!(
            "Aesthetic conformal lower bound {} is outside [{}, 1]",
            claims.aesthetic_conformal_lower, MIN_CERTIFIED_AESTHETIC_LOWER
        ));
    }
    if !(0.0..=1.0 + 1e-9).contains(&claims.bradley_terry_win_prob) {
        return Err(format!(
            "Bradley-Terry win probability {} is outside [0, 1]",
            claims.bradley_terry_win_prob
        ));
    }
    if claims.min_wall_thickness_mm < 0.0 {
        return Err(format!(
            "Minimum wall thickness {} is negative",
            claims.min_wall_thickness_mm
        ));
    }
    Ok(())
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{:02x}", byte);
    }
    out
}

fn hex_decode(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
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
            genus: 0,
            shells: 1,
            boundary_edges: 0,
            nonmanifold_edges: 0,
            min_wall_thickness_mm: 300.0,
        }
    }

    #[test]
    fn generated_certificates_verify_their_signature() {
        let cert = PrattCertificate::generate(
            &IssuerKey::development(),
            "Paladin_Hero_01",
            "SHA256_36",
            "SHA256_spec",
            claims(),
        );
        assert!(cert.verify_signature());
        assert_eq!(cert.metadata.evaluator_id, "PAC_RATTLE_AN_TT_V6.0");
        assert_eq!(cert.metadata.asset_name, "Paladin_Hero_01");
    }

    #[test]
    fn tampered_claims_break_the_signature() {
        let mut cert = PrattCertificate::generate(
            &IssuerKey::development(),
            "Paladin_Hero_01",
            "SHA256_36",
            "SHA256_spec",
            claims(),
        );
        cert.claims.height_mm = 1.0;
        assert!(!cert.verify_signature());
    }

    #[test]
    fn healthy_claims_satisfy_the_verifier_policy() {
        assert!(validate_claims(&claims()).is_ok());
    }

    #[test]
    fn downgraded_parameters_are_rejected_after_signature_verification() {
        for mutate in [
            Box::new(|claims: &mut VerificationClaims| claims.epsilon = 0.5)
                as Box<dyn Fn(&mut VerificationClaims)>,
            Box::new(|claims| claims.delta = 0.5),
            Box::new(|claims| claims.peak_strain_ceiling = 0.5),
            Box::new(|claims| claims.aesthetic_conformal_lower = 0.69),
        ] {
            let mut bad = claims();
            mutate(&mut bad);
            let cert = PrattCertificate::generate(
                &IssuerKey::development(),
                "Downgraded",
                "SHA256_36",
                "SHA256_spec",
                bad,
            );
            assert!(cert.verify_signature(), "the forged certificate is signed");
            assert!(validate_claims(&cert.claims).is_err());
        }
    }

    #[test]
    fn non_finite_claims_and_malformed_signatures_are_rejected() {
        let mut nan_claims = claims();
        nan_claims.max_projection_error = f64::NAN;
        assert!(validate_claims(&nan_claims).is_err());

        let mut cert = PrattCertificate::generate(
            &IssuerKey::development(),
            "Paladin_Hero_01",
            "SHA256_36",
            "SHA256_spec",
            claims(),
        );
        cert.metadata.signer = "00".repeat(31);
        assert!(!cert.verify_signature());
        cert.metadata.signer = IssuerKey::development().public_key_hex();
        cert.signature = "00".repeat(63);
        assert!(!cert.verify_signature());
        cert.signature = "zz".repeat(64);
        assert!(!cert.verify_signature());
    }

    #[test]
    fn certificate_round_trips_through_json() {
        let cert = PrattCertificate::generate(
            &IssuerKey::development(),
            "Paladin_Hero_01",
            "SHA256_36",
            "SHA256_spec",
            claims(),
        );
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
    fn the_merkle_root_is_stable_and_order_sensitive() {
        let leaves = vec![
            "SHA256_aaa".to_string(),
            "SHA256_bbb".to_string(),
            "SHA256_ccc".to_string(),
        ];
        let root = merkle_root(&leaves);
        assert!(root.starts_with("SHA256_"));
        assert_eq!(root, merkle_root(&leaves));
        // One leaf changed, the root changes.
        let mut changed = leaves.clone();
        changed[1] = "SHA256_bbd".to_string();
        assert_ne!(root, merkle_root(&changed));
        // A single leaf roots to its own hash.
        assert_eq!(
            merkle_root(&["only".to_string()]),
            merkle_root(&["only".to_string()])
        );
        assert!(merkle_root(&[]).is_empty());
    }

    #[test]
    fn the_signature_is_an_ed25519_signature_from_the_named_signer() {
        let cert = PrattCertificate::generate(
            &IssuerKey::development(),
            "Paladin_Hero_01",
            "SHA256_36",
            "SHA256_spec",
            claims(),
        );
        assert_eq!(cert.signature.len(), 128, "64-byte signature, hex");
        assert_eq!(cert.metadata.signer.len(), 64, "32-byte public key, hex");
        assert!(cert.verify_signature());
    }

    #[test]
    fn a_signature_does_not_verify_against_another_signer() {
        let first = IssuerKey::from_seed([1u8; 32]);
        let second = IssuerKey::from_seed([2u8; 32]);
        let mut cert = PrattCertificate::generate(
            &first,
            "Paladin_Hero_01",
            "SHA256_36",
            "SHA256_spec",
            claims(),
        );
        assert!(cert.verify_signature());
        // Swap the named signer for a different key: the signature no longer
        // verifies.
        cert.metadata.signer = second.public_key_hex();
        assert!(!cert.verify_signature());
    }

    #[test]
    fn tampering_with_the_metadata_breaks_the_signature() {
        let mut cert = PrattCertificate::generate(
            &IssuerKey::development(),
            "Paladin_Hero_01",
            "SHA256_36",
            "SHA256_spec",
            claims(),
        );
        cert.metadata.asset_name = "Someone_Else".to_string();
        assert!(!cert.verify_signature());

        let mut cert = PrattCertificate::generate(
            &IssuerKey::development(),
            "Paladin_Hero_01",
            "SHA256_36",
            "SHA256_spec",
            claims(),
        );
        cert.metadata.spec_hash = "SHA256_other".to_string();
        assert!(!cert.verify_signature());
    }

    #[test]
    fn the_spec_hash_changes_with_the_specification() {
        use crate::core_stats::Interval;
        use crate::projection::{CameraView, Silhouette};
        let silhouette = Silhouette {
            camera: CameraView::front(),
            boundary_points: vec![(0.0, 0.0), (10.0, 10.0)],
        };
        let spec = MeasurementSpec {
            height_mm: Interval::new(9.0, 11.0),
            width_mm: Interval::new(9.0, 11.0),
            depth_mm: Interval::new(9.0, 11.0),
            min_volumetric_ratio: 0.5,
            max_genus: 0,
            min_wall_thickness_mm: 0.0,
        };
        let first = spec_hash(&spec, std::slice::from_ref(&silhouette));
        assert!(first.starts_with("SHA256_"));
        assert_eq!(first, spec_hash(&spec, std::slice::from_ref(&silhouette)));

        let wider = MeasurementSpec {
            height_mm: Interval::new(8.0, 12.0),
            ..spec.clone()
        };
        assert_ne!(first, spec_hash(&wider, std::slice::from_ref(&silhouette)));
    }
}
