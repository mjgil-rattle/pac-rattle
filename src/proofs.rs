//! Formal mathematical proof checkers, concentration inequalities, and conformal prediction.
use std::error::Error;

/// Verification module for PAC sample complexity bounds.
pub struct PacVerifier;

impl PacVerifier {
    /// Computes minimum samples N needed to guarantee error <= epsilon with probability >= 1 - delta
    /// using Hoeffding's bound for a finite hypothesis space |H|.
    /// N >= (1 / (2 * epsilon^2)) * ln(|H| / delta)
    pub fn hoeffding_sample_complexity(hypotheses_size: f64, epsilon: f64, delta: f64) -> usize {
        assert!(epsilon > 0.0 && epsilon < 1.0);
        assert!(delta > 0.0 && delta < 1.0);
        let num = (hypotheses_size / delta).ln();
        let den = 2.0 * epsilon * epsilon;
        (num / den).ceil() as usize
    }

    /// Computes sample complexity bound for martingales using Azuma-McDiarmid:
    /// N >= (2 * epsilon^2 / sum(c_i^2))
    pub fn azuma_sample_complexity(epsilon: f64, delta: f64, max_diff: f64) -> usize {
        let num = (2.0 / delta).ln() * max_diff * max_diff;
        let den = 2.0 * epsilon * epsilon;
        (num / den).ceil() as usize
    }

    /// Verifies if observed empirical error bounds satisfy Hoeffding's inequality.
    pub fn verify_hoeffding(
        empirical_mean: f64,
        true_bound: f64,
        n: usize,
        epsilon: f64,
        delta: f64,
    ) -> bool {
        let diff = (empirical_mean - true_bound).abs();
        if diff <= epsilon {
            return true;
        }
        let p_bound = 2.0 * (-2.0 * (n as f64) * epsilon * epsilon).exp();
        p_bound <= delta
    }

    /// Verifies if observed empirical sequence satisfies Azuma-McDiarmid bound.
    pub fn verify_azuma(
        empirical_value: f64,
        expectation: f64,
        n: usize,
        c: f64,
        epsilon: f64,
        delta: f64,
    ) -> bool {
        let diff = (empirical_value - expectation).abs();
        if diff <= epsilon {
            return true;
        }
        let sum_c2 = (n as f64) * c * c;
        let p_bound = 2.0 * (-2.0 * epsilon * epsilon / sum_c2).exp();
        p_bound <= delta
    }
}

/// The split-conformal quantile index: `min(ceil((n + 1)(1 - alpha)), n) - 1`.
///
/// Separated from [`ConformalCalibrator::compute_quantile`] so the arithmetic
/// can be checked on its own — by a Kani harness, without a sorted vector.
/// For `n >= 1` and `alpha` in `[0, 1)` the result is in `[0, n - 1]`.
pub fn conformal_quantile_index(n: usize, alpha: f64) -> usize {
    let index_f = ((n as f64 + 1.0) * (1.0 - alpha)).ceil();
    (index_f as usize).min(n) - 1
}

/// Calibration data for split-conformal prediction.
///
/// The guarantee is finite-sample and distribution-free **under
/// exchangeability**: the calibration nonconformity scores and the score of the
/// asset under audit must be drawn from the same distribution (Vovk et al.;
/// Angelopoulos & Bates, arXiv:2107.07511). A hand-picked set of residuals
/// does not give the coverage it appears to; the set has to come from the same
/// population as the asset being scored.
#[derive(Debug)]
pub struct ConformalCalibrator {
    calibration_scores: Vec<f64>,
}

impl ConformalCalibrator {
    pub fn new(mut scores: Vec<f64>) -> Self {
        scores.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        Self {
            calibration_scores: scores,
        }
    }

    /// Computes critical quantile q for target coverage level 1 - alpha.
    /// q = ceil((n + 1) * (1 - alpha)) / n
    pub fn compute_quantile(&self, alpha: f64) -> Result<f64, Box<dyn Error>> {
        let n = self.calibration_scores.len();
        if n == 0 {
            return Err("Empty calibration set".into());
        }
        let idx = conformal_quantile_index(n, alpha);
        Ok(self.calibration_scores[idx])
    }

    /// Returns a validated predictive interval [score - q, score + q] with guaranteed coverage 1 - alpha.
    pub fn predict_interval(&self, score: f64, alpha: f64) -> Result<(f64, f64), Box<dyn Error>> {
        let q = self.compute_quantile(alpha)?;
        Ok((score - q, score + q))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hoeffding_complexity_matches_closed_form() {
        let n = PacVerifier::hoeffding_sample_complexity(1000.0, 0.1, 0.05);
        let expected = ((1000.0f64 / 0.05).ln() / (2.0 * 0.1 * 0.1)).ceil() as usize;
        assert_eq!(n, expected);
        assert!(n > 0);
    }

    #[test]
    fn hoeffding_complexity_shrinks_as_epsilon_shrinks() {
        let loose = PacVerifier::hoeffding_sample_complexity(1000.0, 0.2, 0.05);
        let tight = PacVerifier::hoeffding_sample_complexity(1000.0, 0.05, 0.05);
        assert!(tight > loose);
    }

    #[test]
    #[should_panic]
    fn hoeffding_complexity_rejects_invalid_epsilon() {
        let _ = PacVerifier::hoeffding_sample_complexity(1000.0, 0.0, 0.05);
    }

    #[test]
    fn azuma_complexity_scales_with_the_martingale_range() {
        let wide = PacVerifier::azuma_sample_complexity(0.1, 0.05, 0.5);
        let narrow = PacVerifier::azuma_sample_complexity(0.1, 0.05, 0.1);
        assert!(wide > narrow);
    }

    #[test]
    fn verify_hoeffding_accepts_tight_estimates() {
        assert!(PacVerifier::verify_hoeffding(0.50, 0.51, 100, 0.05, 0.01));
    }

    #[test]
    fn verify_hoeffding_rejects_far_estimates() {
        assert!(!PacVerifier::verify_hoeffding(0.90, 0.10, 100, 0.05, 0.01));
    }

    #[test]
    fn verify_azuma_accepts_tight_estimates() {
        assert!(PacVerifier::verify_azuma(0.50, 0.52, 100, 0.1, 0.05, 0.01));
    }

    #[test]
    fn verify_azuma_rejects_far_estimates() {
        assert!(!PacVerifier::verify_azuma(0.90, 0.10, 100, 0.1, 0.05, 0.01));
    }

    #[test]
    fn conformal_quantile_uses_the_target_coverage() {
        let c = ConformalCalibrator::new(vec![0.1, 0.2, 0.3, 0.4, 0.5]);
        // ceil((5 + 1) * (1 - 0.5)) = 3 -> index 2
        assert_eq!(c.compute_quantile(0.5).unwrap(), 0.3);
    }

    #[test]
    fn conformal_interval_is_centred_on_the_score() {
        let c = ConformalCalibrator::new(vec![0.1, 0.2, 0.3, 0.4, 0.5]);
        let (lo, hi) = c.predict_interval(0.4, 0.5).unwrap();
        assert_eq!(lo, 0.4 - 0.3);
        assert_eq!(hi, 0.4 + 0.3);
    }

    #[test]
    fn empty_calibration_set_is_an_error() {
        let c = ConformalCalibrator::new(Vec::new());
        assert!(c.compute_quantile(0.1).is_err());
    }

    #[test]
    fn calibration_scores_are_sorted_on_construction() {
        let c = ConformalCalibrator::new(vec![0.9, 0.1, 0.5]);
        assert_eq!(c.calibration_scores, vec![0.1, 0.5, 0.9]);
    }
}
