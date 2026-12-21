//! Goodness of fit: Shapiro-Wilk, Lilliefors, and the joint conclusion of two tests.

use std::f64::consts::PI;

use crate::normal::{self, poly};
use crate::sample::{mean, sorted, standard_deviation, sum_of_squares};
use crate::{Result, err};

/// ProUCL runs Shapiro-Wilk up to this sample size.
pub const SHAPIRO_WILK_MAX_N: usize = 2000;

// Royston (1995), AS R94: polynomials for the weights, then mean and ln(sd) of the
// transformed W for n = 4..11 and n >= 12. Constant term first.
const WEIGHT_1: [f64; 6] = [0.0, 0.221157, -0.147981, -2.07119, 4.434685, -2.706056];
const WEIGHT_2: [f64; 6] = [0.0, 0.042981, -0.293762, -1.752461, 5.682633, -3.582633];
const MU_SMALL: [f64; 4] = [0.544, -0.39978, 0.025054, -0.0006714];
const LN_SIGMA_SMALL: [f64; 4] = [1.3822, -0.77857, 0.062767, -0.0020322];
const MU_LARGE: [f64; 4] = [-1.5861, -0.31082, -0.083751, 0.0038915];
const LN_SIGMA_LARGE: [f64; 3] = [-0.4803, -0.082676, 0.0030302];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShapiroWilk {
    pub n: usize,
    pub w: f64,
    pub p_value: f64,
}

impl ShapiroWilk {
    /// Shapiro-Wilk W and p-value by AS R94, for 3 <= n <= 5000.
    pub fn compute(data: &[f64]) -> Result<Self> {
        let n = data.len();
        if !(3..=5000).contains(&n) {
            return err("Shapiro-Wilk requires between 3 and 5000 observations.");
        }
        let x = sorted(data);
        let range = x[n - 1] - x[0];
        if range.is_nan() || range <= 1e-19 {
            return err("Shapiro-Wilk is not defined when all values are identical.");
        }
        let ss = sum_of_squares(&x, mean(&x));
        let w = if n == 3 {
            range * range / 2.0 / ss
        } else {
            let a = weights(n);
            let norm: f64 = a.iter().map(|v| 2.0 * v * v).sum();
            let cross: f64 = a.iter().enumerate().map(|(i, v)| v * (x[n - 1 - i] - x[i])).sum();
            cross * cross / (norm * ss)
        }
        .clamp(0.0, 1.0);
        Ok(Self { n, w, p_value: p_value(w, n) })
    }

    /// Critical value of W: normality is rejected below it (inverse of the p-value).
    pub fn critical_value(&self, alpha: f64) -> f64 {
        if self.n == 3 {
            let angle = 0.75f64.sqrt().asin() + alpha * PI / 6.0;
            return angle.sin().powi(2);
        }
        let (mu, sigma) = w_moments(self.n);
        let y = mu + sigma * normal::quantile(1.0 - alpha);
        let ln_1_minus_w = if self.n <= 11 { gamma_small(self.n) - (-y).exp() } else { y };
        (1.0 - ln_1_minus_w.exp()).clamp(0.0, 1.0)
    }
}

/// Weights of the upper half of the sample, largest first.
fn weights(n: usize) -> Vec<f64> {
    let mut a: Vec<f64> =
        (0..n / 2).map(|i| normal::quantile((i as f64 + 0.625) / (n as f64 + 0.25))).collect();
    let summ2: f64 = a.iter().map(|v| 2.0 * v * v).sum();
    let root = summ2.sqrt();
    let rsn = 1.0 / (n as f64).sqrt();
    // `fac` subtracts the original scores of the replaced weights, as Royston's swilk does.
    let replaced = if n > 5 { 2 } else { 1 };
    let new: Vec<f64> =
        [&WEIGHT_1, &WEIGHT_2].iter().zip(&a).take(replaced).map(|(c, m)| poly(*c, rsn) - m / root).collect();
    let old_ss: f64 = a[..replaced].iter().map(|v| 2.0 * v * v).sum();
    let new_ss: f64 = new.iter().map(|v| 2.0 * v * v).sum();
    let fac = ((summ2 - old_ss) / (1.0 - new_ss)).sqrt();
    a.iter_mut().for_each(|v| *v = -*v / fac);
    a[..replaced].copy_from_slice(&new);
    a
}

fn gamma_small(n: usize) -> f64 {
    -2.273 + 0.459 * n as f64
}

fn w_moments(n: usize) -> (f64, f64) {
    if n <= 11 {
        (poly(&MU_SMALL, n as f64), poly(&LN_SIGMA_SMALL, n as f64).exp())
    } else {
        let u = (n as f64).ln();
        (poly(&MU_LARGE, u), poly(&LN_SIGMA_LARGE, u).exp())
    }
}

fn p_value(w: f64, n: usize) -> f64 {
    if n == 3 {
        return ((6.0 / PI) * (w.sqrt().asin() - 0.75f64.sqrt().asin())).max(0.0);
    }
    let mut y = (1.0 - w).max(f64::MIN_POSITIVE).ln();
    if n <= 11 {
        let gamma = gamma_small(n);
        if y >= gamma {
            return 1e-99;
        }
        y = -(gamma - y).ln();
    }
    let (mu, sigma) = w_moments(n);
    (1.0 - normal::cdf((y - mu) / sigma)).clamp(0.0, 1.0)
}

/// Kolmogorov-Smirnov test with estimated mean and sd (Lilliefors).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lilliefors {
    pub n: usize,
    pub d: f64,
}

impl Lilliefors {
    pub fn compute(data: &[f64]) -> Result<Self> {
        let n = data.len();
        if n < 3 {
            return err("Lilliefors test requires at least 3 observations.");
        }
        let x = sorted(data);
        let (m, sd) = (mean(&x), standard_deviation(&x));
        if sd.is_nan() || sd <= 0.0 {
            return err("Lilliefors test requires a nonzero standard deviation.");
        }
        let d = ks_distance(x.iter().map(|v| normal::cdf((v - m) / sd)), n);
        Ok(Self { n, d })
    }

    /// Critical value (normality is rejected above it): Abdi and Molin (2007), Table 2,
    /// for 4 <= n <= 50, the source cited by TG 5.2; Stephens-type formula elsewhere.
    pub fn critical_value(&self, alpha: f64) -> f64 {
        let (column, factor) = match tabulated_alpha(alpha) {
            0.01 => (4, 1.035),
            0.05 => (3, 0.895),
            0.10 => (2, 0.819),
            _ => (0, 0.741),
        };
        if (4..=50).contains(&self.n) {
            return ABDI_MOLIN[self.n - 4][column];
        }
        let n = self.n as f64;
        factor / ((0.83 + n) / n.sqrt() - 0.01)
    }
}

/// Largest distance between the empirical CDF and the fitted one, given in ascending order.
pub(crate) fn ks_distance(cdf: impl Iterator<Item = f64>, n: usize) -> f64 {
    let n = n as f64;
    cdf.enumerate().fold(0.0, |d: f64, (i, f)| {
        let i = i as f64;
        d.max((i + 1.0) / n - f).max(f - i / n)
    })
}

/// The tabulated level used for `alpha`: the smallest one not below it.
pub fn tabulated_alpha(alpha: f64) -> f64 {
    [0.01, 0.05, 0.10].into_iter().find(|level| alpha <= level + 1e-9).unwrap_or(0.20)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conclusion {
    Pass,
    /// The two tests disagree.
    Approximate,
    Fail,
}

impl Conclusion {
    pub fn from_tests(first: bool, second: bool) -> Self {
        match (first, second) {
            (true, true) => Self::Pass,
            (false, false) => Self::Fail,
            _ => Self::Approximate,
        }
    }
}

/// Joint normality conclusion; Lilliefors alone above [`SHAPIRO_WILK_MAX_N`].
pub fn normality(data: &[f64], alpha: f64) -> Result<Conclusion> {
    let lf = Lilliefors::compute(data)?;
    let lf_pass = lf.d <= lf.critical_value(alpha);
    if data.len() > SHAPIRO_WILK_MAX_N {
        return Ok(Conclusion::from_tests(lf_pass, lf_pass));
    }
    let sw = ShapiroWilk::compute(data)?;
    Ok(Conclusion::from_tests(sw.w >= sw.critical_value(alpha), lf_pass))
}

/// Shapiro-Wilk as ProUCL 5.2 computes it (decision #94): the 1965 weights and critical
/// values up to n = 50; above, Royston's AS 181 (1982), with Blom scores for the weights, and
/// its p-value. OpenUCL decides with [`ShapiroWilk`] (AS R94); this one only tells where
/// ProUCL would conclude otherwise (plan 1.2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProUclShapiroWilk {
    pub n: usize,
    pub w: f64,
    /// AS 181, for n > 50; up to 50 ProUCL compares W with the 1965 table.
    pub p_value: Option<f64>,
}

// AS 181, Applied Statistics 31 (1982) 176-180, WEXT for n > 20: lambda, mean and sd of
// (1 - W)^lambda as polynomials in ln(n) - 5. As printed; ProUCL evaluates WE with 6 terms.
const AS181_LAMBDA: [f64; 6] = [0.480385, 0.318828, 0.0, -0.0241665, 0.00879701, 0.002989646];
const AS181_MEAN: [f64; 6] = [-1.91487, -1.37888, -0.04183209, 0.1066339, -0.03513666, -0.01504614];
const AS181_SD: [f64; 7] = [-3.73538, -1.015807, -0.331885, 0.1773538, -0.01638782, -0.03215018, 0.003852646];

impl ProUclShapiroWilk {
    /// For 3 <= n <= 2000, ProUCL's range.
    pub fn compute(data: &[f64]) -> Result<Self> {
        let n = data.len();
        if !(3..=SHAPIRO_WILK_MAX_N).contains(&n) {
            return err("Shapiro-Wilk as ProUCL requires between 3 and 2000 observations.");
        }
        let x = sorted(data);
        let ss = sum_of_squares(&x, mean(&x));
        if ss.is_nan() || ss <= 0.0 {
            return err("Shapiro-Wilk is not defined when all values are identical.");
        }
        let a = if n <= 50 { crate::sw1965::WEIGHTS[n - 2].to_vec() } else { as181_weights(n) };
        let cross: f64 = a.iter().enumerate().map(|(i, v)| v * (x[n - 1 - i] - x[i])).sum();
        let w = (cross * cross / ss).min(1.0);
        let p_value = (n > 50).then(|| {
            let u = (n as f64).ln() - 5.0;
            let lambda = poly(&AS181_LAMBDA, u);
            let (mu, sigma) = (poly(&AS181_MEAN, u).exp(), poly(&AS181_SD, u).exp());
            1.0 - normal::cdf(((1.0 - w).powf(lambda) - mu) / sigma)
        });
        Ok(Self { n, w, p_value })
    }

    /// The 1965 critical value at alpha 0.01, 0.02, 0.05 or 0.10, for n <= 50.
    pub fn critical_value(&self, alpha: f64) -> Option<f64> {
        let column = [0.01, 0.02, 0.05, 0.10].iter().position(|a| (a - alpha).abs() < 1e-9)?;
        (self.n <= 50).then(|| crate::sw1965::CRITICAL[self.n - 3][column])
    }

    /// Whether ProUCL finds the data normal at `alpha`; None where its table has no column.
    pub fn passes(&self, alpha: f64) -> Option<bool> {
        match self.p_value {
            Some(p) => Some(p >= alpha),
            None => self.critical_value(alpha).map(|c| self.w >= c),
        }
    }
}

/// AS 181 weights (WCOEF) with Blom's scores in place of AS 177, as ProUCL: the largest is
/// the square root of Royston's g(n), the others are proportional to the scores.
fn as181_weights(n: usize) -> Vec<f64> {
    let nf = n as f64;
    let scores: Vec<f64> =
        (0..n / 2).map(|i| normal::quantile((nf - i as f64 - 0.375) / (nf + 0.25))).collect();
    let an = if n <= 20 { nf - 1.0 } else { nf };
    let a1_squared = ((6.0 * an + 7.0).ln() - (6.0 * an + 13.0).ln()
        + 0.5 * (1.0 + (an - 2.0) * (an + 1.0).ln() - (an - 1.0) * (an + 2.0).ln()))
    .exp();
    let rest: f64 = scores[1..].iter().map(|m| 2.0 * m * m).sum();
    let scale = ((1.0 - 2.0 * a1_squared) / rest).sqrt();
    let mut a: Vec<f64> = scores.iter().map(|m| m * scale).collect();
    a[0] = a1_squared.sqrt();
    a
}

/// [`normality`] with ProUCL's Shapiro-Wilk; None where ProUCL's table has no column for alpha.
pub fn normality_as_proucl(data: &[f64], alpha: f64) -> Result<Option<Conclusion>> {
    let lf = Lilliefors::compute(data)?;
    let lf_pass = lf.d <= lf.critical_value(alpha);
    if data.len() > SHAPIRO_WILK_MAX_N {
        return Ok(Some(Conclusion::from_tests(lf_pass, lf_pass)));
    }
    let sw = ProUclShapiroWilk::compute(data)?;
    Ok(sw.passes(alpha).map(|sw_pass| Conclusion::from_tests(sw_pass, lf_pass)))
}

// Abdi and Molin (2007), Encyclopedia of Measurement and Statistics, Table 2.
// Columns: alpha = .20, .15, .10, .05, .01.
#[rustfmt::skip]
const ABDI_MOLIN: [[f64; 5]; 47] = [
    [0.3027, 0.3216, 0.3456, 0.3754, 0.4129], // n = 4
    [0.2893, 0.3027, 0.3188, 0.3427, 0.3959], // n = 5
    [0.2694, 0.2816, 0.2982, 0.3245, 0.3728], // n = 6
    [0.2521, 0.2641, 0.2802, 0.3041, 0.3504], // n = 7
    [0.2387, 0.2502, 0.2649, 0.2875, 0.3331], // n = 8
    [0.2273, 0.2382, 0.2522, 0.2744, 0.3162], // n = 9
    [0.2171, 0.2273, 0.2410, 0.2616, 0.3037], // n = 10
    [0.2080, 0.2179, 0.2306, 0.2506, 0.2905], // n = 11
    [0.2004, 0.2101, 0.2228, 0.2426, 0.2812], // n = 12
    [0.1932, 0.2025, 0.2147, 0.2337, 0.2714], // n = 13
    [0.1869, 0.1959, 0.2077, 0.2257, 0.2627], // n = 14
    [0.1811, 0.1899, 0.2016, 0.2196, 0.2545], // n = 15
    [0.1758, 0.1843, 0.1956, 0.2128, 0.2477], // n = 16
    [0.1711, 0.1794, 0.1902, 0.2071, 0.2408], // n = 17
    [0.1666, 0.1747, 0.1852, 0.2018, 0.2345], // n = 18
    [0.1624, 0.1700, 0.1803, 0.1965, 0.2285], // n = 19
    [0.1589, 0.1666, 0.1764, 0.1920, 0.2226], // n = 20
    [0.1553, 0.1629, 0.1726, 0.1881, 0.2190], // n = 21
    [0.1517, 0.1592, 0.1690, 0.1840, 0.2141], // n = 22
    [0.1484, 0.1555, 0.1650, 0.1798, 0.2090], // n = 23
    [0.1458, 0.1527, 0.1619, 0.1766, 0.2053], // n = 24
    [0.1429, 0.1498, 0.1589, 0.1726, 0.2010], // n = 25
    [0.1406, 0.1472, 0.1562, 0.1699, 0.1985], // n = 26
    [0.1381, 0.1448, 0.1533, 0.1665, 0.1941], // n = 27
    [0.1358, 0.1423, 0.1509, 0.1641, 0.1911], // n = 28
    [0.1334, 0.1398, 0.1483, 0.1614, 0.1886], // n = 29
    [0.1315, 0.1378, 0.1460, 0.1590, 0.1848], // n = 30
    [0.1291, 0.1353, 0.1432, 0.1559, 0.1820], // n = 31
    [0.1274, 0.1336, 0.1415, 0.1542, 0.1798], // n = 32
    [0.1254, 0.1314, 0.1392, 0.1518, 0.1770], // n = 33
    [0.1236, 0.1295, 0.1373, 0.1497, 0.1747], // n = 34
    [0.1220, 0.1278, 0.1356, 0.1478, 0.1720], // n = 35
    [0.1203, 0.1260, 0.1336, 0.1454, 0.1695], // n = 36
    [0.1188, 0.1245, 0.1320, 0.1436, 0.1677], // n = 37
    [0.1174, 0.1230, 0.1303, 0.1421, 0.1653], // n = 38
    [0.1159, 0.1214, 0.1288, 0.1402, 0.1634], // n = 39
    [0.1147, 0.1204, 0.1275, 0.1386, 0.1616], // n = 40
    [0.1131, 0.1186, 0.1258, 0.1373, 0.1599], // n = 41
    [0.1119, 0.1172, 0.1244, 0.1353, 0.1573], // n = 42
    [0.1106, 0.1159, 0.1228, 0.1339, 0.1556], // n = 43
    [0.1095, 0.1148, 0.1216, 0.1322, 0.1542], // n = 44
    [0.1083, 0.1134, 0.1204, 0.1309, 0.1525], // n = 45
    [0.1071, 0.1123, 0.1189, 0.1293, 0.1512], // n = 46
    [0.1062, 0.1113, 0.1180, 0.1282, 0.1499], // n = 47
    [0.1047, 0.1098, 0.1165, 0.1269, 0.1476], // n = 48
    [0.1040, 0.1089, 0.1153, 0.1256, 0.1463], // n = 49
    [0.1030, 0.1079, 0.1142, 0.1246, 0.1457], // n = 50
];
