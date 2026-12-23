//! Trend of a series in time (TG chapter 10): Mann-Kendall, Theil-Sen and least squares, on
//! the times of the observations or, without them, on the index 0, 1, 2...

use crate::sample::{mean, median, sorted};
use crate::{Result, err, normal, student_t};

/// Mann-Kendall test (TG section 10.2.2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MannKendall {
    /// S: pairs in time order that rise, less those that fall; pairs at the same time count 0.
    pub s: f64,
    /// Standard deviation of S, corrected for tied values and repeated times (Kendall 1970).
    pub sd: f64,
    /// Continuity-corrected standardized S.
    pub z: f64,
    /// One-sided, in the direction of S, as ProUCL's "approximate p-value".
    pub approximate: f64,
    /// The exact one-sided p, below n = 23 without repeated values or times: the guide's tables
    /// (TG 10.2.1.2, step 3).
    pub exact: Option<f64>,
}

/// Theil-Sen line (TG section 10.2.3) on the values averaged at each time, as ProUCL's
/// default "Average Replicates".
#[derive(Debug, Clone, PartialEq)]
pub struct TheilSen {
    /// Times after averaging the replicates, and how many replicates were averaged.
    pub times: usize,
    pub replicates: usize,
    /// Number of pairwise slopes between different times.
    pub slopes: usize,
    /// Median of the pairwise slopes, and median(y) - slope * median(t).
    pub slope: f64,
    pub intercept: f64,
    /// Median time and median value, on the line.
    pub center: (f64, f64),
    /// Mann-Kendall test of the averaged values, which sets the confidence limits.
    pub mann_kendall: MannKendall,
    /// Gilbert (1987) limits of the slope: one-sided lower, two-sided lower and upper.
    pub lower_one_sided: f64,
    pub lower: f64,
    pub upper: f64,
    /// The averaged series: time, value.
    pub points: Vec<(f64, f64)>,
}

/// Least squares line on the times.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Regression {
    pub n: usize,
    pub slope: f64,
    pub intercept: f64,
    pub slope_error: f64,
    pub intercept_error: f64,
    /// ProUCL's "scale": the square root of the mean squared residual.
    pub scale: f64,
    /// Sum of squares of the values around their mean.
    pub total: f64,
    pub r2: f64,
    /// Two-sided, of the slope.
    pub p_value: f64,
    mean_time: f64,
    /// Sum of squares of the times around their mean.
    spread: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Trend {
    pub mann_kendall: MannKendall,
    /// None above 5000 observations.
    pub theil_sen: Option<TheilSen>,
    pub regression: Regression,
}

/// The pairwise slopes take 100 MB at this size.
const THEIL_SEN_MAX: usize = 5000;

impl Trend {
    /// `t`: the times of `x`, or empty for the index; `alpha` sets the Theil-Sen limits.
    pub fn compute(t: &[f64], x: &[f64], alpha: f64) -> Result<Self> {
        let index: Vec<f64> = (0..x.len()).map(|i| i as f64).collect();
        let t = if t.is_empty() { &index } else { t };
        if t.len() != x.len() {
            return err("Trend analysis needs one time for each value.");
        }
        if x.len() < 4 {
            return err("Trend analysis requires at least 4 observations.");
        }
        let theil_sen = if x.len() <= THEIL_SEN_MAX { Some(TheilSen::compute(t, x, alpha)?) } else { None };
        Ok(Self { mann_kendall: MannKendall::compute(t, x), theil_sen, regression: Regression::fit(t, x)? })
    }
}

impl MannKendall {
    pub fn compute(t: &[f64], x: &[f64]) -> Self {
        let n = x.len() as f64;
        let pairs = || (0..x.len()).flat_map(|i| (i + 1..x.len()).map(move |j| (i, j)));
        let sign = |a: f64, b: f64| f64::from(b > a) - f64::from(b < a);
        // The sign of the value change in the direction of time.
        let s: f64 = pairs().map(|(i, j)| sign(x[i], x[j]) * sign(t[i], t[j])).sum();
        // Over the groups of k equal values, the sums that the variance needs.
        let ties = |v: &[f64]| {
            sorted(v).chunk_by(|a, b| a == b).map(|g| g.len() as f64).fold([0.0; 3], |[a, b, c], k| {
                let pairs = k * (k - 1.0);
                [a + pairs * (2.0 * k + 5.0), b + pairs * (k - 2.0), c + pairs]
            })
        };
        let ([x1, x2, x3], [t1, t2, t3]) = (ties(x), ties(t));
        let pairs = n * (n - 1.0);
        let sd = ((pairs * (2.0 * n + 5.0) - x1 - t1) / 18.0
            + x2 * t2 / (9.0 * pairs * (n - 2.0))
            + x3 * t3 / (2.0 * pairs))
            .sqrt();
        let z = if s == 0.0 { 0.0 } else { (s - s.signum()) / sd };
        let repeated = |v: &[f64]| sorted(v).windows(2).any(|w| w[0] == w[1]);
        let exact = (x.len() < 23 && !repeated(x) && !repeated(t)).then(|| at_least(x.len(), s.abs()));
        Self { s, sd, z, approximate: normal::cdf(-z.abs()), exact }
    }

    /// The p of the conclusion: exact where it is known.
    pub fn p_value(&self) -> f64 {
        self.exact.unwrap_or(self.approximate)
    }
}

/// The share of the orders of n different values with S of `s` or more.
fn at_least(n: usize, s: f64) -> f64 {
    // How many orders have 0, 1, 2... falling pairs, adding a value at a time.
    let mut orders = vec![1.0];
    for k in 2..=n {
        let mut next = vec![0.0; orders.len() + k - 1];
        for (falling, count) in orders.iter().enumerate() {
            next[falling..falling + k].iter_mut().for_each(|v| *v += count);
        }
        orders = next;
    }
    let pairs = orders.len() as f64 - 1.0;
    let enough = orders.iter().enumerate().filter(|(falling, _)| pairs - 2.0 * *falling as f64 >= s);
    enough.map(|(_, count)| count).sum::<f64>() / orders.iter().sum::<f64>()
}

impl TheilSen {
    /// The line at a time.
    pub fn at(&self, t: f64) -> f64 {
        self.intercept + self.slope * t
    }

    pub fn compute(t: &[f64], x: &[f64], alpha: f64) -> Result<Self> {
        let mut order: Vec<usize> = (0..x.len()).collect();
        order.sort_by(|a, b| t[*a].total_cmp(&t[*b]));
        let points: Vec<(f64, f64)> = order
            .chunk_by(|a, b| t[*a] == t[*b])
            .map(|group| (t[group[0]], mean(&group.iter().map(|i| x[*i]).collect::<Vec<_>>())))
            .collect();
        if points.len() < 3 {
            return err("Theil-Sen requires at least 3 different times.");
        }
        let (times, values): (Vec<f64>, Vec<f64>) = points.iter().copied().unzip();
        let mut slopes: Vec<f64> = (0..points.len())
            .flat_map(|i| (i + 1..points.len()).map(move |j| (i, j)))
            .map(|(i, j)| (values[j] - values[i]) / (times[j] - times[i]))
            .collect();
        slopes.sort_by(f64::total_cmp);
        let slope = median(slopes.clone());
        let center = (median(times.clone()), median(values.clone()));
        let mann_kendall = MannKendall::compute(&times, &values);
        let count = slopes.len() as f64;
        // The slope at a rank from 1, between ordered slopes.
        let at = |rank: f64| {
            let rank = rank.clamp(1.0, count);
            let low = rank.floor() as usize;
            let high = low.min(slopes.len() - 1);
            slopes[low - 1] + (rank - low as f64) * (slopes[high] - slopes[low - 1])
        };
        let c = |p: f64| normal::quantile(p) * mann_kendall.sd;
        Ok(Self {
            times: points.len(),
            replicates: x.len() - points.len(),
            slopes: slopes.len(),
            slope,
            intercept: center.1 - slope * center.0,
            center,
            mann_kendall,
            lower_one_sided: at((count - c(1.0 - alpha)) / 2.0),
            lower: at((count - c(1.0 - alpha / 2.0)) / 2.0),
            // Gilbert (1987) eq. 16.8: rank M2 + 1; ProUCL 5.2 takes rank M2.
            upper: at((count + c(1.0 - alpha / 2.0)) / 2.0 + 1.0),
            points,
        })
    }
}

impl Regression {
    fn fit(t: &[f64], y: &[f64]) -> Result<Self> {
        let n = y.len() as f64;
        let (t_mean, y_mean) = (mean(t), mean(y));
        let (mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0);
        for (ti, v) in t.iter().zip(y) {
            let (dt, dy) = (ti - t_mean, v - y_mean);
            sxx += dt * dt;
            sxy += dt * dy;
            syy += dy * dy;
        }
        if sxx == 0.0 {
            return err("Trend analysis needs at least two different times.");
        }
        let slope = sxy / sxx;
        let scale = ((syy - slope * sxy).max(0.0) / (n - 2.0)).sqrt();
        let error = scale / sxx.sqrt();
        let p_value = match (error > 0.0, slope == 0.0) {
            (true, _) => 2.0 * student_t::cdf(-(slope / error).abs(), n - 2.0),
            (false, true) => 1.0,
            (false, false) => 0.0, // perfect fit
        };
        let r2 = if syy > 0.0 { sxy * sxy / (sxx * syy) } else { 0.0 };
        Ok(Self {
            n: y.len(),
            slope,
            intercept: y_mean - slope * t_mean,
            slope_error: error,
            intercept_error: scale * (1.0 / n + t_mean * t_mean / sxx).sqrt(),
            scale,
            total: syy,
            r2,
            p_value,
            mean_time: t_mean,
            spread: sxx,
        })
    }

    /// The line at a time.
    pub fn at(&self, t: f64) -> f64 {
        self.intercept + self.slope * t
    }

    /// Standard error of the line at a time.
    pub fn error(&self, t: f64) -> f64 {
        self.scale * (1.0 / self.n as f64 + (t - self.mean_time).powi(2) / self.spread).sqrt()
    }

    /// Standard error of a new value at a time.
    pub fn prediction_error(&self, t: f64) -> f64 {
        self.error(t).hypot(self.scale)
    }

    /// How many standard errors make a two-sided interval at the level alpha.
    pub fn errors(&self, alpha: f64) -> f64 {
        student_t::quantile(1.0 - alpha / 2.0, self.n as f64 - 2.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// MW-28 on Time (days)-6, ProUCL 5.2 campaign 5 (S1, S2).
    const DAYS: [f64; 18] = [
        0.0, 83.0, 161.0, 254.0, 352.0, 523.0, 617.0, 705.0, 705.0, 807.0, 926.0, 926.0, 1009.0, 1177.0,
        1349.0, 1535.0, 1535.0, 1619.0,
    ];
    const MW28: [f64; 18] = [
        2880.0, 2117.0, 1632.5, 1845.0, 1705.6, 1718.6, 1065.0, 831.8, 920.6, 424.6, 181.1, 184.9, 14.0,
        26.8, 5.9, 1.8, 1.7, 5.5,
    ];
    /// Val-A-miss on Evt-a-miss without the two text rows (S3).
    const EVENTS: [f64; 14] =
        [89.6, 89.8, 90.1, 90.3, 90.6, 90.8, 91.3, 91.6, 92.1, 92.6, 93.1, 93.6, 94.1, 94.6];
    const VALUES: [f64; 14] =
        [480.0, 450.0, 490.0, 520.0, 485.0, 510.0, 530.0, 510.0, 560.0, 540.0, 590.0, 550.0, 600.0, 700.0];

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() <= 1e-6 * b.abs().max(1e-12), "{a} vs {b}");
    }

    #[test]
    fn mann_kendall_and_least_squares_on_the_times() {
        let t = Trend::compute(&DAYS, &MW28, 0.05).unwrap();
        // ProUCL prints -133 (error 18 of the register): the pairs at the same time count 0.
        assert_eq!(t.mann_kendall.s, -136.0);
        // With the three repeated times in the variance, which ProUCL leaves out (26.400758).
        close(t.mann_kendall.sd, 26.343880);
        // R lm, as ProUCL's OLS Regression (S1).
        close(t.regression.slope, -1.637236);
        close(t.regression.intercept, 2163.7246);
        // The rest of ProUCL's OLS sheet, as it prints it: errors, scale, intervals at three times.
        let r = t.regression;
        let near = |a: f64, b: f64| assert!((a - b).abs() <= 5.1e-4 * b.abs(), "{a} vs {b}");
        near(r.slope_error, 0.1765);
        near(r.intercept_error, 165.3);
        close(r.scale, 372.69022);
        close(r.total, 14174799.0);
        close(r.r2, 0.8432170);
        for (time, sheet) in [
            (0.0, [1813.0, 2514.0, 1299.0, 3028.0]),
            (1177.0, [1.609, 471.8, -587.6, 1061.0]),
            (1619.0, [-847.6, -126.3, -1355.0, 381.5]),
        ] {
            let k = r.errors(0.05);
            let (line, a, b) = (r.at(time), k * r.error(time), k * r.prediction_error(time));
            [line - a, line + a, line - b, line + b].into_iter().zip(sheet).for_each(|(a, b)| near(a, b));
        }
        // Repeated times: no exact p.
        assert_eq!(t.mann_kendall.exact, None);
    }

    #[test]
    fn theil_sen_as_proucl_with_gilbert_upper_limit() {
        let ts = Trend::compute(&EVENTS, &VALUES, 0.05).unwrap().theil_sen.unwrap();
        assert_eq!((ts.slopes, ts.replicates, ts.mann_kendall.s), (91, 0, 72.0));
        close(ts.mann_kendall.sd, 18.239152);
        close(ts.mann_kendall.z, 3.8927248);
        assert!((ts.mann_kendall.approximate - 4.9562e-5).abs() < 1e-8);
        close(ts.slope, 31.428571);
        close(ts.intercept, -2349.143);
        close(ts.lower_one_sided, 21.359423);
        close(ts.lower, 20.0);
        // Gilbert's rank M2 + 1, recomputed in R; ProUCL's rank M2 gives 42.158684.
        assert!((ts.upper - 42.92).abs() < 0.01, "{}", ts.upper);
    }

    /// Hollander and Wolfe's table of Kendall's statistic, and a sum over every order.
    #[test]
    fn the_exact_p_of_mann_kendall() {
        for (n, s, p) in [(4, 6.0, 0.042), (5, 8.0, 0.042), (8, 16.0, 0.031), (10, 21.0, 0.036)] {
            assert!((at_least(n, s) - p).abs() < 5e-4, "n {n} S {s}: {}", at_least(n, s));
        }
        assert!((at_least(8, 12.0) - 0.089434523810).abs() < 1e-11);
        let p = |x: &[f64]| MannKendall::compute(&[1.0, 2.0, 3.0, 4.0, 5.0], x);
        let rising = p(&[1.0, 2.0, 3.0, 4.0, 5.0]);
        assert!((rising.p_value() - 1.0 / 120.0).abs() < 1e-15);
        let tied = p(&[1.0, 2.0, 2.0, 4.0, 5.0]);
        assert_eq!((tied.exact, tied.p_value()), (None, tied.approximate));
    }

    #[test]
    fn replicates_are_averaged_for_theil_sen_only() {
        let t = Trend::compute(&DAYS, &MW28, 0.05).unwrap();
        let ts = t.theil_sen.unwrap();
        assert_eq!((ts.times, ts.replicates), (15, 3));
        assert_eq!(ts.points[7], (705.0, (831.8 + 920.6) / 2.0));
    }
}
