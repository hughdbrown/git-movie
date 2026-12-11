//! Change-point, burst and trend detection on bucketed time series.
//!
//! All three are simple enough to explain in a sentence, which matters
//! more here than statistical power: the output is evidence for a story,
//! and a person must be able to see why a point was flagged.

/// Jensen-Shannon divergence (base 2, so 0..=1) between two non-negative
/// vectors, which are normalized first. Two empty vectors do not diverge.
pub fn jsd(p: &[f64], q: &[f64]) -> f64 {
    let (sp, sq): (f64, f64) = (p.iter().sum(), q.iter().sum());
    if sp <= 0.0 || sq <= 0.0 {
        return 0.0;
    }
    let mut total = 0.0;
    for (&a, &b) in p.iter().zip(q) {
        let (a, b) = (a / sp, b / sq);
        let m = (a + b) / 2.0;
        if a > 0.0 {
            total += 0.5 * a * (a / m).log2();
        }
        if b > 0.0 {
            total += 0.5 * b * (b / m).log2();
        }
    }
    total.clamp(0.0, 1.0)
}

fn median(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mid = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        sorted[mid]
    } else {
        (sorted[mid - 1] + sorted[mid]) / 2.0
    }
}

/// The window used on each side of a boundary for `n` buckets.
pub fn window_for(n: usize) -> usize {
    (n / 10).max(2)
}

/// For each boundary `t` in `w..=n-w`, the divergence between the summed
/// distributions of the `w` buckets before and the `w` buckets after.
/// `rows[i][t]` is component `i` (a module, a term) in bucket `t`.
/// Boundaries outside that range score 0. The result has `n` entries.
pub fn divergence_scores(rows: &[Vec<f64>], n: usize, w: usize) -> Vec<f64> {
    let mut scores = vec![0.0; n];
    if n < 2 * w {
        return scores;
    }
    for (t, score) in scores.iter_mut().enumerate().take(n - w + 1).skip(w) {
        let sum = |range: std::ops::Range<usize>| -> Vec<f64> {
            rows.iter()
                .map(|row| row[range.clone()].iter().sum())
                .collect()
        };
        *score = jsd(&sum(t - w..t), &sum(t..t + w));
    }
    scores
}

/// For each boundary, how strongly the rate changes: the absolute log
/// ratio of the mean before and after, with 1 added to each so that quiet
/// periods do not explode.
pub fn rate_scores(counts: &[f64], w: usize) -> Vec<f64> {
    let n = counts.len();
    let mut scores = vec![0.0; n];
    if n < 2 * w {
        return scores;
    }
    for (t, score) in scores.iter_mut().enumerate().take(n - w + 1).skip(w) {
        let before: f64 = counts[t - w..t].iter().sum::<f64>() / w as f64;
        let after: f64 = counts[t..t + w].iter().sum::<f64>() / w as f64;
        *score = ((after + 1.0) / (before + 1.0)).ln().abs();
    }
    scores
}

/// Floor for divergence signals: a JSD of 0.05 between windows is noise.
pub const JSD_FLOOR: f64 = 0.05;
/// Floor for the rate signal: a log ratio of 0.25 is a 28% change.
pub const RATE_FLOOR: f64 = 0.25;

/// A detected change point.
#[derive(Clone, Debug, PartialEq)]
pub struct ChangePoint {
    /// The first bucket of the new regime.
    pub index: usize,
    /// Combined score, in multiples of each signal's median.
    pub score: f64,
    /// Names of the signals at least 3× their median here, strongest first.
    pub signals: Vec<String>,
}

/// Combine several per-boundary score series into change points.
///
/// Each series is divided by its own median over the scored boundaries, so
/// "3" means three times a typical boundary, where typical is never taken
/// to be less than the signal's floor (the third tuple field). A boundary is a change point
/// when its strongest normalized signal is a local maximum within `w`, is
/// at least `threshold`, and is at least `w` from the previous point.
pub fn change_points(
    signals: &[(&str, Vec<f64>, f64)],
    w: usize,
    threshold: f64,
) -> Vec<ChangePoint> {
    let n = signals.iter().map(|(_, s, _)| s.len()).min().unwrap_or(0);
    if n < 2 * w {
        return Vec::new();
    }
    let normalized: Vec<(&str, Vec<f64>)> = signals
        .iter()
        .map(|(name, scores, floor)| {
            let scored: Vec<f64> = scores[w..=n - w].to_vec();
            // The floor is the smallest score worth calling typical: without
            // it a nearly flat series turns its own noise into change points.
            let base = median(&scored).max(*floor);
            (*name, scores.iter().map(|s| s / base).collect())
        })
        .collect();
    let combined: Vec<f64> = (0..n)
        .map(|t| normalized.iter().map(|(_, s)| s[t]).fold(0.0, f64::max))
        .collect();
    let mut points: Vec<ChangePoint> = Vec::new();
    for t in w..=n - w {
        let lo = t.saturating_sub(w);
        let hi = (t + w).min(n - 1);
        let is_peak = (lo..=hi).all(|u| combined[u] <= combined[t]);
        if !is_peak || combined[t] < threshold {
            continue;
        }
        if points.last().is_some_and(|p| t - p.index < w) {
            continue;
        }
        let mut strong: Vec<(&str, f64)> = normalized
            .iter()
            .map(|(name, s)| (*name, s[t]))
            .filter(|(_, s)| *s >= threshold)
            .collect();
        strong.sort_by(|a, b| b.1.total_cmp(&a.1));
        points.push(ChangePoint {
            index: t,
            score: combined[t],
            signals: strong
                .into_iter()
                .map(|(name, _)| name.to_string())
                .collect(),
        });
    }
    points
}

/// Keep the `max` strongest change points, in time order.
pub fn strongest(mut points: Vec<ChangePoint>, max: usize) -> Vec<ChangePoint> {
    if points.len() > max {
        points.sort_by(|a, b| b.score.total_cmp(&a.score));
        points.truncate(max);
        points.sort_by_key(|p| p.index);
    }
    points
}

/// A run of buckets where a series is far above its own normal.
#[derive(Clone, Debug, PartialEq)]
pub struct BurstSpan {
    pub start: usize,
    /// Inclusive.
    pub end: usize,
    pub peak_z: f64,
    /// Largest share of the total in any bucket of the run.
    pub peak_share: f64,
}

/// Bursts in `series` against the `total` of all series per bucket.
///
/// A bucket is hot when its robust z-score `(x - median) / (1.4826·MAD)`
/// is at least `min_z` and it holds at least `min_share` of that bucket's
/// total. Hot buckets separated by at most one cool bucket are one burst.
/// The MAD has a floor of 5% of the series' maximum, so a series that is
/// almost always zero does not turn every small commit into a burst.
pub fn bursts(series: &[f64], total: &[f64], min_z: f64, min_share: f64) -> Vec<BurstSpan> {
    let max = series.iter().cloned().fold(0.0, f64::max);
    if max <= 0.0 {
        return Vec::new();
    }
    let med = median(series);
    let deviations: Vec<f64> = series.iter().map(|x| (x - med).abs()).collect();
    let mad = (1.4826 * median(&deviations)).max(0.05 * max);
    let mut spans: Vec<BurstSpan> = Vec::new();
    for (t, &x) in series.iter().enumerate() {
        let z = (x - med) / mad;
        let share = if total[t] > 0.0 { x / total[t] } else { 0.0 };
        if z < min_z || share < min_share {
            continue;
        }
        match spans.last_mut() {
            Some(last) if t - last.end <= 2 => {
                last.end = t;
                last.peak_z = last.peak_z.max(z);
                last.peak_share = last.peak_share.max(share);
            }
            _ => spans.push(BurstSpan {
                start: t,
                end: t,
                peak_z: z,
                peak_share: share,
            }),
        }
    }
    spans
}

/// The Mann-Kendall trend statistic for `xs`: `(S, Z)`. `Z` is the normal
/// approximation with tie correction; |Z| ≥ 1.96 is significant at 5%.
pub fn mann_kendall(xs: &[f64]) -> (i64, f64) {
    let n = xs.len();
    if n < 3 {
        return (0, 0.0);
    }
    let mut s: i64 = 0;
    for i in 0..n - 1 {
        for j in i + 1..n {
            s += match xs[j].total_cmp(&xs[i]) {
                std::cmp::Ordering::Greater => 1,
                std::cmp::Ordering::Less => -1,
                std::cmp::Ordering::Equal => 0,
            };
        }
    }
    let mut sorted = xs.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mut tie_term = 0.0;
    let mut i = 0;
    while i < n {
        let mut j = i;
        while j < n && sorted[j] == sorted[i] {
            j += 1;
        }
        let t = (j - i) as f64;
        tie_term += t * (t - 1.0) * (2.0 * t + 5.0);
        i = j;
    }
    let nf = n as f64;
    let variance = (nf * (nf - 1.0) * (2.0 * nf + 5.0) - tie_term) / 18.0;
    if variance <= 0.0 {
        return (s, 0.0);
    }
    let z = match s.cmp(&0) {
        std::cmp::Ordering::Greater => (s as f64 - 1.0) / variance.sqrt(),
        std::cmp::Ordering::Less => (s as f64 + 1.0) / variance.sqrt(),
        std::cmp::Ordering::Equal => 0.0,
    };
    (s, z)
}

/// Sen's slope: the median of all pairwise slopes, per bucket.
pub fn sens_slope(xs: &[f64]) -> f64 {
    let mut slopes = Vec::new();
    for i in 0..xs.len() {
        for j in i + 1..xs.len() {
            slopes.push((xs[j] - xs[i]) / (j - i) as f64);
        }
    }
    median(&slopes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jsd_bounds() {
        assert_eq!(jsd(&[1.0, 0.0], &[1.0, 0.0]), 0.0);
        assert!((jsd(&[1.0, 0.0], &[0.0, 1.0]) - 1.0).abs() < 1e-12);
        // Scale-invariant: only the shares matter.
        assert!((jsd(&[1.0, 3.0], &[10.0, 30.0])).abs() < 1e-12);
        assert_eq!(jsd(&[0.0, 0.0], &[1.0, 1.0]), 0.0);
        // Reference value: P=(1/2,1/2), Q=(1/4,3/4) → 0.0487949...
        assert!((jsd(&[0.5, 0.5], &[0.25, 0.75]) - 0.048_794_940_695_398_6).abs() < 1e-12);
    }

    /// Synthetic history: module A owns the first 20 buckets, module B the
    /// last 20. The switch at bucket 20 must be the one change point.
    #[test]
    fn finds_a_module_switch() {
        let n = 40;
        let a: Vec<f64> = (0..n)
            .map(|t| if t < 20 { 90.0 + (t % 3) as f64 } else { 8.0 })
            .collect();
        let b: Vec<f64> = (0..n)
            .map(|t| if t < 20 { 10.0 } else { 95.0 - (t % 4) as f64 })
            .collect();
        let w = window_for(n);
        let scores = divergence_scores(&[a, b], n, w);
        let points = change_points(&[("module mix", scores, JSD_FLOOR)], w, 3.0);
        assert_eq!(points.len(), 1, "{points:?}");
        assert_eq!(points[0].index, 20);
        assert_eq!(points[0].signals, vec!["module mix"]);
    }

    /// A steady history has no change points.
    #[test]
    fn steady_history_has_no_change_points() {
        let n = 40;
        let a: Vec<f64> = (0..n).map(|t| 50.0 + ((t * 7) % 5) as f64).collect();
        let b: Vec<f64> = (0..n).map(|t| 50.0 - ((t * 3) % 4) as f64).collect();
        let w = window_for(n);
        let mix = divergence_scores(&[a.clone(), b], n, w);
        let rate = rate_scores(&a, w);
        assert!(
            change_points(
                &[
                    ("module mix", mix, JSD_FLOOR),
                    ("commit rate", rate, RATE_FLOOR)
                ],
                w,
                3.0
            )
            .is_empty()
        );
    }

    /// The commit rate jumps tenfold at bucket 15.
    #[test]
    fn finds_a_rate_change() {
        let counts: Vec<f64> = (0..30)
            .map(|t| {
                if t < 15 {
                    2.0 + (t % 2) as f64
                } else {
                    25.0 + (t % 3) as f64
                }
            })
            .collect();
        let w = window_for(counts.len());
        let points = change_points(
            &[("commit rate", rate_scores(&counts, w), RATE_FLOOR)],
            w,
            3.0,
        );
        assert_eq!(points.len(), 1, "{points:?}");
        assert_eq!(points[0].index, 15);
    }

    /// A small wobble in a steady rate (5 → 6 a week) is not a change.
    #[test]
    fn a_small_rate_wobble_is_not_a_change_point() {
        let counts: Vec<f64> = (0..30).map(|t| if t < 15 { 5.0 } else { 6.0 }).collect();
        let w = window_for(counts.len());
        assert!(
            change_points(
                &[("commit rate", rate_scores(&counts, w), RATE_FLOOR)],
                w,
                3.0
            )
            .is_empty()
        );
    }

    #[test]
    fn too_short_for_change_points() {
        assert!(change_points(&[("x", vec![1.0, 2.0, 3.0], 0.1)], 2, 3.0).is_empty());
    }

    #[test]
    fn strongest_keeps_time_order() {
        let p = |index, score| ChangePoint {
            index,
            score,
            signals: vec![],
        };
        let kept = strongest(vec![p(5, 4.0), p(10, 9.0), p(20, 3.0), p(30, 7.0)], 2);
        assert_eq!(
            kept.iter().map(|c| c.index).collect::<Vec<_>>(),
            vec![10, 30]
        );
    }

    /// A module idles at ~5 lines a week, then takes 300 and 280 lines in
    /// weeks 10 and 11 while everything else stays near 100.
    #[test]
    fn finds_a_burst() {
        let mut series = vec![5.0; 30];
        series[3] = 7.0;
        series[10] = 300.0;
        series[11] = 280.0;
        let total: Vec<f64> = series.iter().map(|x| x + 100.0).collect();
        let found = bursts(&series, &total, 3.5, 0.15);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0].start, found[0].end), (10, 11));
        assert!(found[0].peak_share > 0.7);
    }

    #[test]
    fn no_burst_in_steady_or_empty_series() {
        let steady: Vec<f64> = (0..30).map(|t| 50.0 + (t % 5) as f64).collect();
        let total: Vec<f64> = steady.iter().map(|x| x * 2.0).collect();
        assert!(bursts(&steady, &total, 3.5, 0.15).is_empty());
        assert!(bursts(&[0.0; 10], &[10.0; 10], 3.5, 0.15).is_empty());
    }

    /// A high value that is a small share of a busy bucket is not a burst.
    #[test]
    fn burst_needs_share() {
        let mut series = vec![1.0; 20];
        series[8] = 60.0;
        let mut total = vec![50.0; 20];
        total[8] = 5000.0;
        assert!(bursts(&series, &total, 3.5, 0.15).is_empty());
    }

    #[test]
    fn mann_kendall_reference_values() {
        // Strictly increasing, n=10: S = n(n-1)/2 = 45, var = 125, Z = 44/sqrt(125).
        let up: Vec<f64> = (0..10).map(f64::from).collect();
        let (s, z) = mann_kendall(&up);
        assert_eq!(s, 45);
        assert!((z - 44.0 / 125f64.sqrt()).abs() < 1e-12);
        let down: Vec<f64> = up.iter().rev().cloned().collect();
        let (s, z) = mann_kendall(&down);
        assert_eq!(s, -45);
        assert!(z < -1.96);
        // Constant: no trend, and the tie correction zeroes the variance.
        assert_eq!(mann_kendall(&[3.0; 8]), (0, 0.0));
        // Alternating: no significant trend.
        let flat: Vec<f64> = (0..12).map(|t| (t % 2) as f64).collect();
        assert!(mann_kendall(&flat).1.abs() < 1.96);
    }

    #[test]
    fn sens_slope_of_a_line() {
        let xs: Vec<f64> = (0..8).map(|t| 2.0 + 0.5 * t as f64).collect();
        assert!((sens_slope(&xs) - 0.5).abs() < 1e-12);
        // One outlier does not move the median slope.
        let mut noisy = xs.clone();
        noisy[4] = 100.0;
        assert!((sens_slope(&noisy) - 0.5).abs() < 1e-12);
    }
}
