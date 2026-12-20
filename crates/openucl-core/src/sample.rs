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

/// The ceil(p·N)-th ordered value: the order statistic used by the bootstrap methods.
pub(crate) fn ordered(sorted: &[f64], p: f64) -> f64 {
    let n = sorted.len();
    let rank = (p * n as f64).ceil() as usize;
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
