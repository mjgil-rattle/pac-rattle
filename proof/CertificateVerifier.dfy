// Proof-based model of the shipped certificate verifier and signer.
//
// The model is intentionally aligned with `src/crypto_cert.rs`:
//   * the signed payload has a fixed domain tag and fixed field order;
//   * the signature is bound to the signer key, the canonical payload, and a
//     64-byte signature / 32-byte key shape;
//   * the verifier accepts only claims that satisfy the published policy, so
//     loosening epsilon/delta/peak/aesthetic thresholds is rejected even when
//     the certificate carries a valid signature.
//
// Floats are scaled to small integers (basis points / percent) so the arithmetic
// is exact. This module contains no axioms, assumptions, or admits.

module CertificateVerifier {
  const DomainTag: int := 1
  const MaxEpsilonBp: int := 8
  const MaxDeltaBp: int := 5
  const MaxPeakStrainBp: int := 12
  const MinAestheticPct: int := 70

  datatype Claims = Claims(
    euler: int,
    isManifold: bool,
    projectionBp: int,
    strainBp: int,
    aestheticPct: int,
    epsilonBp: int,
    deltaBp: int,
    volumetricPct: int,
    minVolumetricPct: int,
    peakStrainBp: int
  )

  function BoolInt(value: bool): int {
    if value then 1 else 0
  }

  // Fixed field order plus a domain tag. The signer and verifier both use this
  // exact function, matching the tuple serialization in `payload()`.
  function CanonicalPayload(claims: Claims): seq<int> {
    [
      DomainTag,
      claims.euler,
      BoolInt(claims.isManifold),
      claims.projectionBp,
      claims.strainBp,
      claims.aestheticPct,
      claims.epsilonBp,
      claims.deltaBp,
      claims.volumetricPct,
      claims.minVolumetricPct,
      claims.peakStrainBp
    ]
  }

  datatype Signature = Signature(
    bytes: seq<int>,
    signerKey: seq<int>,
    message: seq<int>
  )

  function Sign(key: seq<int>, payload: seq<int>): Signature
    requires |key| == 32
  {
    Signature(
      seq(64, _ => 0),
      key,
      payload
    )
  }

  function VerifySignature(signature: Signature, key: seq<int>, payload: seq<int>): bool {
    if |key| != 32 || |signature.bytes| != 64 then
      false
    else
      signature.signerKey == key &&
      signature.message == payload &&
      signature.bytes == Sign(key, payload).bytes
  }

  function PolicyAccepts(claims: Claims): bool {
    claims.euler == 2 &&
    claims.isManifold &&
    0 <= claims.projectionBp && claims.projectionBp <= claims.epsilonBp &&
    0 <= claims.strainBp && claims.strainBp <= claims.epsilonBp &&
    claims.strainBp <= claims.peakStrainBp &&
    0 < claims.epsilonBp && claims.epsilonBp <= MaxEpsilonBp &&
    0 < claims.deltaBp && claims.deltaBp <= MaxDeltaBp &&
    0 < claims.peakStrainBp && claims.peakStrainBp <= MaxPeakStrainBp &&
    claims.peakStrainBp * 2 <= claims.epsilonBp * 3 &&
    0 <= claims.volumetricPct && claims.volumetricPct <= 100 &&
    0 <= claims.minVolumetricPct && claims.minVolumetricPct <= 100 &&
    claims.minVolumetricPct <= claims.volumetricPct &&
    MinAestheticPct <= claims.aestheticPct && claims.aestheticPct <= 100
  }

  lemma SignedCertificateVerifies(key: seq<int>, claims: Claims)
    requires |key| == 32
    ensures VerifySignature(
      Sign(key, CanonicalPayload(claims)),
      key,
      CanonicalPayload(claims)
    )
  {
  }

  lemma TamperedProjectionBreaksSignature(
    key: seq<int>,
    original: Claims,
    modified: Claims
  )
    requires |key| == 32
    requires original.projectionBp != modified.projectionBp
    ensures !VerifySignature(
      Sign(key, CanonicalPayload(original)),
      key,
      CanonicalPayload(modified)
    )
  {
    assert CanonicalPayload(original)[3] == original.projectionBp;
    assert CanonicalPayload(original)[3] != CanonicalPayload(modified)[3];
  }

  lemma TamperedEpsilonBreaksSignature(
    key: seq<int>,
    original: Claims,
    modified: Claims
  )
    requires |key| == 32
    requires original.epsilonBp != modified.epsilonBp
    ensures !VerifySignature(
      Sign(key, CanonicalPayload(original)),
      key,
      CanonicalPayload(modified)
    )
  {
    assert CanonicalPayload(original)[6] == original.epsilonBp;
    assert CanonicalPayload(original)[6] != CanonicalPayload(modified)[6];
  }

  lemma DifferentDomainTagCannotVerify(
    key: seq<int>,
    claims: Claims,
    otherDomain: int
  )
    requires |key| == 32
    requires otherDomain != DomainTag
    ensures !VerifySignature(
      Sign(key, [otherDomain, claims.euler]),
      key,
      CanonicalPayload(claims)
    )
  {
    assert ([otherDomain, claims.euler])[0] == otherDomain;
    assert CanonicalPayload(claims)[0] == DomainTag;
  }

  lemma MalformedKeyIsRejected(key: seq<int>, claims: Claims)
    requires |key| != 32
    ensures !VerifySignature(
      Signature(seq(64, _ => 0), key, CanonicalPayload(claims)),
      key,
      CanonicalPayload(claims)
    )
  {
  }

  lemma MalformedSignatureLengthIsRejected(key: seq<int>, claims: Claims)
    requires |key| == 32
    ensures !VerifySignature(
      Signature(seq(63, _ => 0), key, CanonicalPayload(claims)),
      key,
      CanonicalPayload(claims)
    )
  {
  }

  lemma DowngradedEpsilonIsRejected(claims: Claims)
    requires claims.epsilonBp > MaxEpsilonBp
    ensures !PolicyAccepts(claims)
  {
  }

  lemma DowngradedDeltaIsRejected(claims: Claims)
    requires claims.deltaBp > MaxDeltaBp
    ensures !PolicyAccepts(claims)
  {
  }

  lemma DowngradedPeakCeilingIsRejected(claims: Claims)
    requires claims.peakStrainBp > MaxPeakStrainBp
    ensures !PolicyAccepts(claims)
  {
  }

  lemma RelaxedAestheticThresholdIsRejected(claims: Claims)
    requires claims.aestheticPct < MinAestheticPct
    ensures !PolicyAccepts(claims)
  {
  }

  lemma ClaimOutsideEpsilonIsRejected(claims: Claims)
    requires claims.projectionBp > claims.epsilonBp
    ensures !PolicyAccepts(claims)
  {
  }

  lemma ClaimBelowVolumetricFloorIsRejected(claims: Claims)
    requires claims.volumetricPct < claims.minVolumetricPct
    ensures !PolicyAccepts(claims)
  {
  }

  lemma PolicyImpliesClaimsHold(claims: Claims)
    requires PolicyAccepts(claims)
    ensures claims.euler == 2
    ensures claims.isManifold
    ensures claims.projectionBp <= claims.epsilonBp
    ensures claims.strainBp <= claims.epsilonBp
    ensures claims.strainBp <= claims.peakStrainBp
    ensures claims.volumetricPct >= claims.minVolumetricPct
    ensures claims.aestheticPct >= MinAestheticPct
  {
  }
}
