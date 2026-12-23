//! Basic sample quantities shared by the methods.

pub fn mean(data: &[f64]) -> f64 {
    // Equal values: exactly that value, or the rounding of the sum gives them a tiny sd.
    if let Some(first) = data.first().filter(|f| data.iter().all(|v| v == *f)) {
        return *first;
    }
    data.iter().sum::<f64>() / data.len() as f64
}

/// Sum of the squared deviations from `center`.
pub fn sum_of_squares(data: &[f64], center: f64) -> f64 {
    data.iter().map(|v| (v - center) * (v - center)).sum()
}

/// Sample standard deviation (n - 1 denominator); NaN below 2 values.
pub fn standard_deviation(data: &[f64]) -> f64 {
    if data.len() < 2 {
        return f64::NAN;
    }
    (sum_of_squares(data, mean(data)) / (data.len() as f64 - 1.0)).sqrt()
}

/// Unbiased third central moment (numerator of TG eq. 2-38/2-43).
pub fn third_central_moment(data: &[f64]) -> f64 {
    let (n, m) = (data.len() as f64, mean(data));
    let cubes: f64 = data.iter().map(|v| (v - m).powi(3)).sum();
    n * cubes / ((n - 1.0) * (n - 2.0))
}

/// Median of at least one value.
pub fn median(mut v: Vec<f64>) -> f64 {
    let middle = v.len() / 2;
    let even = v.len().is_multiple_of(2);
    let (lower, upper, _) = v.select_nth_unstable_by(middle, f64::total_cmp);
    if even { 0.5 * (lower.iter().copied().fold(f64::MIN, f64::max) + *upper) } else { *upper }
}

pub(crate) fn sorted(data: &[f64]) -> Vec<f64> {
    let mut x = data.to_vec();
    x.sort_by(f64::total_cmp);
    x
}

/// Skewness with the sample sd (TG eq. 2-38 over sd³), as ProUCL and Excel's SKEW.
pub fn skewness(data: &[f64]) -> f64 {
    third_central_moment(data) / standard_deviation(data).powi(3)
}

/// Excess kurtosis with the sample sd, as ProUCL and Excel's KURT; NaN below 4 values.
pub fn kurtosis(data: &[f64]) -> f64 {
    let n = data.len() as f64;
    let (m, sd) = (mean(data), standard_deviation(data));
    let fourth: f64 = data.iter().map(|v| ((v - m) / sd).powi(4)).sum();
    n * (n + 1.0) / ((n - 1.0) * (n - 2.0) * (n - 3.0)) * fourth
        - 3.0 * (n - 1.0).powi(2) / ((n - 2.0) * (n - 3.0))
}

/// Median absolute deviation divided by 0.6745, the robust sd that ProUCL labels "MAD/0.675".
pub fn scaled_mad(data: &[f64]) -> f64 {
    let center = median(data.to_vec());
    median(data.iter().map(|v| (v - center).abs()).collect()) / 0.6745
}

/// The `p` percentile between ordered values, as ProUCL's General Statistics and Excel's
/// PERCENTILE (Hyndman-Fan type 7).
pub fn percentile(data: &[f64], p: f64) -> f64 {
    let x = sorted(data);
    let h = (x.len() - 1) as f64 * p.clamp(0.0, 1.0);
    let low = h.floor() as usize;
    let high = (low + 1).min(x.len() - 1);
    x[low] + (h - low as f64) * (x[high] - x[low])
}

/// The ceil(p·N)-th ordered value: the order statistic used by the bootstrap methods.
pub(crate) fn ordered(sorted: &[f64], p: f64) -> f64 {
    let n = sorted.len();
    // 1 - 0.95 is a little over 0.05: without the margin its 100th of 2000 would be the 101st.
    let rank = (p * n as f64 - 1e-9).ceil() as usize;
    sorted[rank.clamp(1, n) - 1]
}

/// Ranks from 1, averaged over ties, in the order of `data`, and the sum of t³ - t over
/// the groups of t tied values. Values closer than `tolerance` are tied.
pub(crate) fn average_ranks(data: &[f64], tolerance: f64) -> (Vec<f64>, f64) {
    let mut order: Vec<usize> = (0..data.len()).collect();
    order.sort_by(|a, b| data[*a].total_cmp(&data[*b]));
    let mut ranks = vec![0.0; data.len()];
    let (mut ties, mut first) = (0.0, 0);
    for group in order.chunk_by(|a, b| data[*b] - data[*a] <= tolerance) {
        let t = group.len() as f64;
        for i in group {
            ranks[*i] = first as f64 + 0.5 * (t + 1.0);
        }
        ties += t * t * t - t;
        first += group.len();
    }
    (ranks, ties)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Aluminum of SuperFund.xls, ProUCL 5.2 General Statistics (campaign 5, R1).
    const ALUMINUM: [f64; 24] = [
        6280.0, 3830.0, 3900.0, 5130.0, 9310.0, 15300.0, 9730.0, 7840.0, 10400.0, 16200.0, 6350.0, 10700.0,
        15400.0, 12500.0, 2850.0, 9040.0, 2700.0, 1710.0, 3430.0, 6790.0, 11600.0, 4110.0, 7230.0, 4610.0,
    ];

    #[test]
    fn general_statistics_as_proucl() {
        let close = |a: f64, b: f64| assert!((a - b).abs() <= 1e-6 * b.abs(), "{a} vs {b}");
        close(skewness(&ALUMINUM), 0.5418982);
        close(scaled_mad(&ALUMINUM), 4662.7131);
        let percentiles = [3024.0, 3872.0, 4057.5, 7010.0, 10475.0, 11060.0, 14460.0, 15385.0, 16016.0];
        for (p, want) in [0.1, 0.2, 0.25, 0.5, 0.75, 0.8, 0.9, 0.95, 0.99].into_iter().zip(percentiles) {
            close(percentile(&ALUMINUM, p), want);
        }
        // Excel's KURT of 1 to 5.
        close(kurtosis(&[1.0, 2.0, 3.0, 4.0, 5.0]), -1.2);
    }
}
