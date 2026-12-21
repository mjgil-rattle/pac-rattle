//! Invariant and property-style tests for the statistical and geometric layers.
//!
//! Every sweep is driven by the seeded PRNG, so a failure reproduces exactly.

mod common;

use common::{cube_mesh, humanoid_mesh, reference_silhouette};
use pac_rattle::appeal::{BradleyTerrySolver, ConformalCalibrator, PerceptualAuditor};
use pac_rattle::core_stats::{Interval, Rand, Sample, VerifiedRng};
use pac_rattle::geom_mesh::Mesh;
use pac_rattle::projection::{verify_cross_view_consistency, CameraView};
use pac_rattle::proofs::PacVerifier;
use pac_rattle::rigging::{
    compute_deformation_strain, sample_natural_pose, verify_pose_deformability, Skeleton,
};

/// How many seeded draws each sweep takes.
const SWEEP: usize = 512;

#[test]
fn the_prng_is_reproducible_for_a_seed_and_diverges_across_seeds() {
    for seed in 0..64u64 {
        let mut a = VerifiedRng::new(seed);
        let mut b = VerifiedRng::new(seed);
        for _ in 0..32 {
            assert_eq!(a.next_u32(), b.next_u32());
        }
    }

    let mut a = VerifiedRng::new(1);
    let mut b = VerifiedRng::new(2);
    let differing = (0..64).filter(|_| a.next_u32() != b.next_u32()).count();
    assert!(
        differing > 0,
        "distinct seeds must not produce identical streams"
    );
}

#[test]
fn sampled_values_stay_inside_their_declared_ranges() {
    let mut rng = VerifiedRng::new(7);
    for _ in 0..SWEEP {
        let value = rng.next_f64();
        assert!((0.0..1.0).contains(&value), "draw out of range: {}", value);

        let ranged = rng.sample_range(-12.5, 4.25);
        assert!(
            (-12.5..=4.25).contains(&ranged),
            "draw out of range: {}",
            ranged
        );

        let [x, y, z] = rng.sample_sphere();
        let norm = (x * x + y * y + z * z).sqrt();
        assert!(
            (norm - 1.0).abs() < 1e-9,
            "sphere draw was not unit: {}",
            norm
        );
    }
}

#[test]
fn a_rand_computation_obeys_the_law_of_the_underlying_function() {
    let mut rng = VerifiedRng::new(23);
    let computation = Rand::new(|rng: &mut VerifiedRng| rng.next_f64() * 10.0);
    for _ in 0..SWEEP {
        let value = computation.sample(&mut rng);
        assert!(
            (0.0..10.0).contains(&value),
            "value out of range: {}",
            value
        );
    }

    let mapped = Rand::new(|rng: &mut VerifiedRng| rng.next_f64()).map(|value| value * 3.0);
    for _ in 0..SWEEP {
        let value = mapped.sample(&mut rng);
        assert!((0.0..3.0).contains(&value), "value out of range: {}", value);
    }
}

#[test]
fn intervals_contain_their_closed_bounds_and_nothing_outside() {
    for (min, max) in [(0.0, 1.0), (-5.5, 5.5), (2.25, 2.25)] {
        let interval = Interval::new(min, max);
        assert!(interval.contains(min));
        assert!(interval.contains(max));
        assert!(interval.contains((min + max) / 2.0));
        assert!(!interval.contains(min - 1e-9));
        assert!(!interval.contains(max + 1e-9));
    }
}

#[test]
fn sample_complexity_grows_as_the_requirement_tightens() {
    // N = ln(|H| / delta) / (2 epsilon^2): a tighter tolerance or a stricter
    // confidence requirement both demand more samples.
    for hypothesis in [10.0, 1_000.0, 1_000_000.0] {
        let mut previous = 0usize;
        for epsilon in [0.5, 0.25, 0.1, 0.05, 0.01] {
            let n = PacVerifier::hoeffding_sample_complexity(hypothesis, epsilon, 0.05);
            assert!(n > 0);
            assert!(
                n > previous,
                "complexity did not grow: epsilon={} n={} previous={}",
                epsilon,
                n,
                previous
            );
            previous = n;
        }
    }

    for hypothesis in [10.0, 1_000.0] {
        let mut previous = 0usize;
        for delta in [0.5, 0.1, 0.05, 0.01] {
            let n = PacVerifier::hoeffding_sample_complexity(hypothesis, 0.1, delta);
            assert!(
                n > previous,
                "complexity did not grow: delta={} n={} previous={}",
                delta,
                n,
                previous
            );
            previous = n;
        }
    }

    // The martingale bound behaves the same way. The martingale range is large
    // enough here that the ceiling never flattens two adjacent values.
    const MAX_DIFF: f64 = 10.0;
    for epsilon in [0.5, 0.25, 0.1, 0.05] {
        let mut previous = 0usize;
        for delta in [0.5, 0.1, 0.05, 0.01] {
            let n = PacVerifier::azuma_sample_complexity(epsilon, delta, MAX_DIFF);
            assert!(n > 0);
            assert!(
                n > previous,
                "complexity did not grow: delta={} n={} previous={}",
                delta,
                n,
                previous
            );
            previous = n;
        }
    }

    for delta in [0.5, 0.1, 0.05, 0.01] {
        let mut previous = 0usize;
        for epsilon in [0.5, 0.25, 0.1, 0.05] {
            let n = PacVerifier::azuma_sample_complexity(epsilon, delta, MAX_DIFF);
            assert!(
                n > previous,
                "complexity did not grow: epsilon={} n={} previous={}",
                epsilon,
                n,
                previous
            );
            previous = n;
        }
    }
}

#[test]
fn sample_complexity_is_monotone_even_when_the_ceiling_flattens_values() {
    // With a small martingale range the ceiling can hide a strict increase,
    // so the invariant that always holds is non-decreasing complexity.
    const MAX_DIFF: f64 = 0.5;
    for epsilon in [0.5, 0.25, 0.1, 0.05] {
        let mut previous = 0usize;
        for delta in [0.5, 0.1, 0.05, 0.01] {
            let n = PacVerifier::azuma_sample_complexity(epsilon, delta, MAX_DIFF);
            assert!(
                n >= previous,
                "complexity decreased: delta={} n={} previous={}",
                delta,
                n,
                previous
            );
            previous = n;
        }
    }
}

#[test]
fn the_tail_bound_checks_accept_tight_estimates_and_reject_loose_ones() {
    assert!(PacVerifier::verify_hoeffding(0.50, 0.51, 100, 0.05, 0.01));
    assert!(!PacVerifier::verify_hoeffding(0.90, 0.10, 100, 0.05, 0.01));
    assert!(PacVerifier::verify_azuma(0.50, 0.52, 100, 0.1, 0.05, 0.01));
    assert!(!PacVerifier::verify_azuma(0.90, 0.10, 100, 0.1, 0.05, 0.01));
}

#[test]
fn the_conformal_quantile_is_monotone_in_alpha() {
    let calibrator = ConformalCalibrator::new(vec![
        0.02, 0.04, 0.06, 0.08, 0.10, 0.12, 0.14, 0.16, 0.18, 0.20,
    ]);

    // A looser target coverage (larger alpha) demands a tighter quantile.
    let mut previous = f64::INFINITY;
    for alpha in [0.02, 0.05, 0.10, 0.20, 0.30] {
        let quantile = calibrator.compute_quantile(alpha).unwrap();
        assert!(
            quantile <= previous,
            "quantile did not shrink: alpha={} q={} previous={}",
            alpha,
            quantile,
            previous
        );
        previous = quantile;
    }
}

#[test]
fn split_conformal_coverage_matches_the_guarantee() {
    // Exchangeable draws: the calibration residuals and the test residual come
    // from the same distribution. The finite-sample guarantee says the test
    // residual falls inside the interval at least 1 - alpha of the time.
    let alpha = 0.10;
    let mut rng = VerifiedRng::new(20261221);
    let trials = 4000;
    let mut covered = 0;
    for _ in 0..trials {
        let calibration: Vec<f64> = (0..49).map(|_| rng.sample_range(0.0, 1.0)).collect();
        let test = rng.sample_range(0.0, 1.0);
        let calibrator = ConformalCalibrator::new(calibration);
        let quantile = calibrator.compute_quantile(alpha).unwrap();
        if test <= quantile {
            covered += 1;
        }
    }
    let coverage = covered as f64 / trials as f64;
    assert!(
        coverage >= 1.0 - alpha - 0.03,
        "empirical coverage {:.3} is below the {:.2} the guarantee promises",
        coverage,
        1.0 - alpha
    );
}

#[test]
fn the_conformal_interval_is_centred_on_the_score_and_scales_with_the_quantile() {
    let calibrator = ConformalCalibrator::new(vec![0.1, 0.2, 0.3, 0.4, 0.5]);
    let (lower, upper) = calibrator.predict_interval(0.4, 0.5).unwrap();
    assert!((lower - 0.1).abs() < 1e-12);
    assert!((upper - 0.7).abs() < 1e-12);
    assert!((lower + upper - 0.8).abs() < 1e-12);
}

#[test]
fn the_bradley_terry_probability_is_a_symmetric_winning_chance() {
    for wins_a in 0..=20usize {
        for wins_b in 0..=20usize {
            if wins_a + wins_b == 0 {
                continue;
            }
            let (forward, _) =
                BradleyTerrySolver::evaluate_pairwise_preference(wins_a, wins_b, 0.05).unwrap();
            let (reverse, _) =
                BradleyTerrySolver::evaluate_pairwise_preference(wins_b, wins_a, 0.05).unwrap();
            assert!(
                (forward + reverse - 1.0).abs() < 1e-12,
                "probabilities did not complement: {} + {}",
                forward,
                reverse
            );
            assert!((0.0..=1.0).contains(&forward));
        }
    }

    assert!(BradleyTerrySolver::evaluate_pairwise_preference(0, 0, 0.05).is_err());
}

#[test]
fn the_bradley_terry_margin_shrinks_as_the_tournament_grows() {
    let mut previous = f64::INFINITY;
    for matches in [10usize, 50, 100, 500, 1_000, 10_000] {
        let (_, margin) =
            BradleyTerrySolver::evaluate_pairwise_preference(matches, matches, 0.05).unwrap();
        assert!(margin > 0.0);
        assert!(
            margin < previous,
            "margin did not shrink: matches={} margin={}",
            matches,
            margin
        );
        previous = margin;
    }
}

#[test]
fn the_aesthetic_score_stays_inside_the_unit_interval() {
    let auditor = PerceptualAuditor::new();
    for texture in [-5.0, -1.0, 0.0, 0.5, 1.0, 7.0] {
        for curvature in [-5.0, -1.0, 0.0, 0.5, 1.0, 7.0] {
            let score = auditor.evaluate_aesthetic_score(texture, curvature);
            assert!(
                (0.0..=1.0).contains(&score),
                "score escaped the unit interval: {}",
                score
            );
        }
    }
}

#[test]
fn a_wide_calibration_set_cannot_certify_aesthetic_appeal() {
    let auditor = PerceptualAuditor::new();
    let wide = ConformalCalibrator::new(vec![0.30, 0.35, 0.40, 0.45, 0.50]);
    let (passed, lower, _upper) = auditor
        .verify_aesthetic_conformal(0.80, &wide, 0.10, 0.70)
        .unwrap();
    assert!(!passed);
    assert!(lower < 0.70);

    let tight = ConformalCalibrator::new(vec![
        0.02, 0.04, 0.05, 0.07, 0.08, 0.09, 0.10, 0.11, 0.12, 0.125,
    ]);
    let (passed, lower, _upper) = auditor
        .verify_aesthetic_conformal(0.865, &tight, 0.10, 0.70)
        .unwrap();
    assert!(passed);
    assert!(lower >= 0.70);
}

#[test]
fn every_natural_pose_stays_inside_the_certified_strain_tolerance() {
    let mesh = humanoid_mesh();
    let rest = Skeleton::humanoid_rest();
    let sampler = sample_natural_pose(&rest);

    for seed in 0..64u64 {
        let mut rng = VerifiedRng::new(seed);
        for _ in 0..8 {
            let posed = sampler.sample(&mut rng);
            let strain = compute_deformation_strain(&mesh, &rest, &posed);
            assert!(
                strain <= 0.08,
                "seed {} produced strain {} above the certified tolerance",
                seed,
                strain
            );
        }
    }
}

#[test]
fn the_rest_pose_has_no_strain() {
    let mesh = humanoid_mesh();
    let rest = Skeleton::humanoid_rest();
    assert_eq!(compute_deformation_strain(&mesh, &rest, &rest), 0.0);
}

#[test]
fn cross_view_consistency_accepts_a_matching_asset_across_many_camera_sets() {
    let mesh = humanoid_mesh();
    let silhouettes = vec![reference_silhouette()];

    for seed in 0..32u64 {
        let mut rng = VerifiedRng::new(seed);
        let cameras: Vec<CameraView> = (0..8).map(|_| CameraView::random(&mut rng)).collect();
        let samples = Sample::<CameraView, 8>::new(cameras);
        let error = verify_cross_view_consistency(&mesh, &silhouettes, &samples, 0.08, 0.05)
            .expect("a matching asset must pass the projection audit");
        assert!(error <= 0.08, "projection error {} exceeded epsilon", error);
    }
}

#[test]
fn cross_view_consistency_rejects_an_asset_that_does_not_match_the_reference() {
    let mesh = cube_mesh(100.0);
    let mut rng = VerifiedRng::new(3);
    let cameras: Vec<CameraView> = (0..8).map(|_| CameraView::random(&mut rng)).collect();
    let samples = Sample::<CameraView, 8>::new(cameras);
    let result =
        verify_cross_view_consistency(&mesh, &[reference_silhouette()], &samples, 0.08, 0.05);
    assert!(
        result.is_err(),
        "a mismatched asset must fail the projection audit"
    );
}

#[test]
fn pose_deformability_accepts_a_rate_at_or_below_delta_and_rejects_one_above() {
    let mesh = humanoid_mesh();
    let rest = Skeleton::humanoid_rest();

    let mut broken = rest.clone();
    broken.bones[3].current_rotation = [1.5, 1.5, 0.0];
    broken.bones[4].current_rotation = [1.5, 1.5, 0.0];

    let mut poses = vec![rest.clone(); 19];
    poses.push(broken.clone());
    let at_delta = Sample::<Skeleton, 20>::new(poses);
    // The peak ceiling is lifted so that this test exercises the average-case
    // bound: one failure out of twenty is exactly delta.
    assert!(verify_pose_deformability(&mesh, &rest, &at_delta, 0.08, 0.05, 1.0).is_ok());

    let mut poses = vec![rest.clone(); 17];
    poses.push(broken.clone());
    poses.push(broken.clone());
    poses.push(broken);
    let above_delta = Sample::<Skeleton, 20>::new(poses);
    let error = verify_pose_deformability(&mesh, &rest, &above_delta, 0.08, 0.05, 1.0).unwrap_err();
    assert!(
        error.contains("Deformation verification failed"),
        "unexpected error: {}",
        error
    );

    // The same poses are refused by the L-infinity peak bound, which does not
    // care how rare the tearing pose is.
    let error =
        verify_pose_deformability(&mesh, &rest, &above_delta, 0.08, 0.05, 0.12).unwrap_err();
    assert!(
        error.contains("L-infinity violation"),
        "unexpected error: {}",
        error
    );
}

#[test]
fn closed_shells_always_report_genus_zero_topology() {
    for mesh in [humanoid_mesh(), cube_mesh(100.0)] {
        let (chi, v, e, f) = mesh.euler_characteristic();
        assert_eq!(chi, 2, "chi was {}", chi);
        assert_eq!(v, e - f + 2, "V - E + F != 2");
        assert!(mesh.is_watertight_manifold());
        assert_eq!(mesh.invalid_face_index(), None);
    }
}

#[test]
fn a_mesh_built_from_a_closed_manifold_keeps_its_edge_count() {
    // Every edge of a closed quad shell is shared by exactly two faces.
    let mesh: Mesh = humanoid_mesh();
    let (_, _, edges, faces) = mesh.euler_characteristic();
    assert_eq!(edges, faces * 2);
}
