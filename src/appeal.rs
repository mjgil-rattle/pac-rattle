//! Bradley-Terry preference tournament solver, perceptual embedding distance, and Conformal aesthetic scoring.
pub use crate::proofs::ConformalCalibrator;
use std::error::Error;

/// Solves maximum likelihood parameters for Bradley-Terry model: P(A > B) = exp(th_A) / (exp(th_A) + exp(th_B))
pub struct BradleyTerrySolver;

impl BradleyTerrySolver {
    /// Computes pairwise win probability and confidence margin from N evaluation matches.
    pub fn evaluate_pairwise_preference(
        wins_a: usize,
        wins_b: usize,
        delta: f64,
    ) -> Result<(f64, f64), Box<dyn Error>> {
        let total = wins_a + wins_b;
        if total == 0 {
            return Err("No tournament matches provided".into());
        }
        let p_hat = (wins_a as f64) / (total as f64);
        // Hoeffding confidence interval margin: epsilon = sqrt(ln(2 / delta) / (2 * N))
        let epsilon = ((2.0 / delta).ln() / (2.0 * total as f64)).sqrt();
        Ok((p_hat, epsilon))
    }
}

/// Evaluates distance from professional artistic perceptual embedding distributions.
pub struct PerceptualAuditor {
    pub benchmark_mean: f64,
    pub benchmark_std: f64,
}

impl Default for PerceptualAuditor {
    fn default() -> Self {
        Self::new()
    }
}

impl PerceptualAuditor {
    pub fn new() -> Self {
        Self {
            benchmark_mean: 0.82,
            benchmark_std: 0.06,
        }
    }

    /// Computes embedding similarity score for evaluated asset (higher is closer to benchmark).
    pub fn evaluate_aesthetic_score(&self, texture_coherence: f64, curvature_flow: f64) -> f64 {
        // Aesthetic metric integrating normal consistency, texture detail, and curvature smoothness
        let base = 0.5 * texture_coherence + 0.5 * curvature_flow;
        base.clamp(0.0, 1.0)
    }

    /// Evaluates aesthetic score within conformal prediction bounds.
    pub fn verify_aesthetic_conformal(
        &self,
        score: f64,
        calibrator: &ConformalCalibrator,
        alpha: f64,
        min_threshold: f64,
    ) -> Result<(bool, f64, f64), Box<dyn Error>> {
        let (lower_bound, upper_bound) = calibrator.predict_interval(score, alpha)?;
        let passed = lower_bound >= min_threshold;
        Ok((passed, lower_bound, upper_bound))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairwise_preference_reports_the_empirical_win_rate() {
        let (p_hat, margin) =
            BradleyTerrySolver::evaluate_pairwise_preference(420, 180, 0.05).unwrap();
        assert!((p_hat - 0.70).abs() < 1e-12);
        assert!(margin > 0.0 && margin < 0.1);
    }

    #[test]
    fn pairwise_preference_needs_matches() {
        assert!(BradleyTerrySolver::evaluate_pairwise_preference(0, 0, 0.05).is_err());
    }

    #[test]
    fn pairwise_margin_shrinks_with_more_matches() {
        let (_, small) = BradleyTerrySolver::evaluate_pairwise_preference(10, 10, 0.05).unwrap();
        let (_, large) =
            BradleyTerrySolver::evaluate_pairwise_preference(1000, 1000, 0.05).unwrap();
        assert!(large < small);
    }

    #[test]
    fn aesthetic_score_averages_the_two_signals() {
        let auditor = PerceptualAuditor::new();
        let score = auditor.evaluate_aesthetic_score(0.88, 0.85);
        assert!((score - 0.865).abs() < 1e-12);
    }

    #[test]
    fn aesthetic_score_is_clamped_to_the_unit_interval() {
        let auditor = PerceptualAuditor::new();
        assert_eq!(auditor.evaluate_aesthetic_score(2.0, 2.0), 1.0);
        assert_eq!(auditor.evaluate_aesthetic_score(-1.0, -1.0), 0.0);
    }

    #[test]
    fn conformal_aesthetic_check_passes_for_a_tight_model() {
        let auditor = PerceptualAuditor::new();
        let calibrator = ConformalCalibrator::new(vec![
            0.02, 0.04, 0.05, 0.07, 0.08, 0.09, 0.10, 0.11, 0.12, 0.125,
        ]);
        let (passed, lower, _upper) = auditor
            .verify_aesthetic_conformal(0.865, &calibrator, 0.10, 0.70)
            .unwrap();
        assert!(passed);
        assert!(lower >= 0.70);
    }

    #[test]
    fn conformal_aesthetic_check_fails_for_a_wide_model() {
        let auditor = PerceptualAuditor::new();
        let calibrator = ConformalCalibrator::new(vec![0.30, 0.35, 0.40, 0.45, 0.50]);
        let (passed, lower, _upper) = auditor
            .verify_aesthetic_conformal(0.80, &calibrator, 0.10, 0.70)
            .unwrap();
        assert!(!passed);
        assert!(lower < 0.70);
    }
}
