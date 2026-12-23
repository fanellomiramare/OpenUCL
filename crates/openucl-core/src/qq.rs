//! Quantile-quantile plots (TG §2.2): the ordered values against the quantiles of a
//! distribution, with the least squares line and its correlation, as ProUCL draws them.

use crate::censored::{plotting_positions, sort_observations};
use crate::gamma::{self, GammaMle};
use crate::sample::{mean, sorted};
use crate::{Observation, Result, err, normal};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Distribution {
    Normal,
    Gamma,
    Lognormal,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QqPlot {
    /// Theoretical quantiles, in increasing order: standard normal, or of the fitted gamma.
    pub x: Vec<f64>,
    /// The ordered values; natural logarithms in the lognormal plot.
    pub y: Vec<f64>,
    pub slope: f64,
    pub intercept: f64,
    /// Correlation of the points.
    pub r: f64,
    /// Shape and scale of the gamma quantiles.
    gamma: Option<(f64, f64)>,
}

impl QqPlot {
    /// Blom's plotting positions, (i - 3/8) / (n + 1/4).
    pub fn normal(data: &[f64]) -> Result<Self> {
        let n = data.len() as f64;
        let x = (1..=data.len()).map(|i| normal::quantile((i as f64 - 0.375) / (n + 0.25)));
        Self::fit(x.collect(), sorted(data), None)
    }

    /// The normal plot of the logarithms.
    pub fn lognormal(data: &[f64]) -> Result<Self> {
        if data.iter().any(|v| *v <= 0.0) {
            return err("The lognormal Q-Q plot requires strictly positive values.");
        }
        Self::normal(&data.iter().map(|v| v.ln()).collect::<Vec<_>>())
    }

    /// Positions (i - 1/2) / n and the bias-corrected shape: the correlations that ProUCL 5.2
    /// prints for its gamma plots come from these, not from Blom's or from k hat.
    pub fn gamma(data: &[f64]) -> Result<Self> {
        let fit = GammaMle::fit(data)?;
        let (k, theta, n) = (fit.k_star, fit.theta_star, data.len() as f64);
        let x = (0..data.len()).map(|i| gamma::quantile((i as f64 + 0.5) / n, k, theta));
        Self::fit(x.collect(), sorted(data), Some((k, theta)))
    }

    /// The censored plot (TG figures 4-2 and 4-11, ProUCL's Using Censored Plot): only the detects are points, at
    /// quantiles that count the nondetects. The positions are the ones of the ROS methods, for one
    /// or more detection limits.
    pub fn censored(observations: &[Observation], distribution: Distribution) -> Result<Self> {
        let ordered = sort_observations(observations);
        let gamma = distribution == Distribution::Gamma;
        let positions = if ordered.iter().all(|o| !o.nondetect) {
            let (first, more) = if gamma { (0.5, 0.0) } else { (0.625, 0.25) };
            let n = ordered.len() as f64 + more;
            (0..ordered.len()).map(|i| (i as f64 + first) / n).collect()
        } else {
            plotting_positions(&ordered, gamma)?
        };
        let points = ordered.iter().zip(positions).filter(|(o, _)| !o.nondetect);
        let (y, p): (Vec<f64>, Vec<f64>) = points.map(|(o, p)| (o.value, p)).unzip();
        match distribution {
            Distribution::Gamma => {
                let fit = GammaMle::fit(&y)?;
                let (k, theta) = (fit.k_star, fit.theta_star);
                let x = p.into_iter().map(|p| gamma::quantile(p, k, theta)).collect();
                Self::fit(x, y, Some((k, theta)))
            }
            Distribution::Lognormal if y.iter().any(|v| *v <= 0.0) => {
                err("The lognormal Q-Q plot requires strictly positive values.")
            }
            _ => {
                let log = distribution == Distribution::Lognormal;
                let y = if log { y.into_iter().map(f64::ln).collect() } else { y };
                Self::fit(p.into_iter().map(normal::quantile).collect(), y, None)
            }
        }
    }

    fn fit(x: Vec<f64>, y: Vec<f64>, gamma: Option<(f64, f64)>) -> Result<Self> {
        if y.len() < 3 {
            return err("A Q-Q plot requires at least 3 values.");
        }
        let (x_mean, y_mean) = (mean(&x), mean(&y));
        let (mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0);
        for (a, b) in x.iter().zip(&y) {
            let (a, b) = (a - x_mean, b - y_mean);
            (sxx, sxy, syy) = (sxx + a * a, sxy + a * b, syy + b * b);
        }
        if syy == 0.0 {
            return err("A Q-Q plot requires values that are not all the same.");
        }
        let slope = sxy / sxx;
        Ok(Self { slope, intercept: y_mean - slope * x_mean, r: sxy / (sxx * syy).sqrt(), x, y, gamma })
    }

    pub fn line(&self, x: f64) -> f64 {
        self.intercept + self.slope * x
    }

    /// Half width at `x` of the 95% pointwise band around the line: 1.96 standard errors of an
    /// order statistic, slope / f(x) * sqrt(p (1 - p) / n) (Fox, Applied Regression Analysis,
    /// chapter 3).
    pub fn band(&self, x: f64) -> f64 {
        let (p, density) = match self.gamma {
            Some((k, theta)) => (gamma::cdf(x, k, theta), gamma::density(x, k, theta)),
            None => (normal::cdf(x), normal::density(x)),
        };
        1.959963984540054 * self.slope / density * (p * (1.0 - p) / self.y.len() as f64).sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Zn of ProUCL's Zn-Cu-two-zones-NDs.xls, each value with how many times it appears.
    const DETECTS: [(f64, usize); 28] = [
        (3.0, 2),
        (4.0, 2),
        (5.0, 3),
        (6.0, 1),
        (7.0, 1),
        (8.0, 2),
        (9.0, 1),
        (10.0, 25),
        (11.0, 3),
        (12.0, 3),
        (13.0, 1),
        (14.0, 1),
        (15.0, 1),
        (17.0, 3),
        (18.0, 1),
        (19.0, 1),
        (20.0, 25),
        (23.0, 1),
        (25.0, 1),
        (29.0, 1),
        (30.0, 5),
        (33.0, 1),
        (40.0, 4),
        (50.0, 3),
        (60.0, 2),
        (70.0, 1),
        (90.0, 1),
        (620.0, 1),
    ];
    const NONDETECTS: [(f64, usize); 2] = [(3.0, 2), (10.0, 18)];

    fn values(counts: &[(f64, usize)], factor: f64) -> Vec<f64> {
        counts.iter().flat_map(|&(v, n)| std::iter::repeat_n(v * factor, n)).collect()
    }

    /// "Correlation Coefficient R" of ProUCL's GOF Statistics sheet with nondetects.
    #[test]
    fn correlations_as_proucl() {
        let with = |factor| [values(&DETECTS, 1.0), values(&NONDETECTS, factor)].concat();
        for (data, normal, gamma, lognormal) in [
            (values(&DETECTS, 1.0), 0.4469976, 0.6266804, 0.9493149),
            (with(1.0), 0.4315566, 0.6086240, 0.9374752),
            (with(0.5), 0.4439804, 0.6289460, 0.9662549),
        ] {
            let plots = [QqPlot::normal(&data), QqPlot::gamma(&data), QqPlot::lognormal(&data)];
            for (plot, r) in plots.into_iter().zip([normal, gamma, lognormal]) {
                let found = plot.unwrap().r;
                assert!((found - r).abs() < 1e-7, "{found} != {r}");
            }
        }
    }

    /// Aluminum of SuperFund.xls: slope, intercept and R on the panel of ProUCL's graph.
    #[test]
    fn line_as_proucl() {
        let aluminum = [
            6280.0, 3830.0, 3900.0, 5130.0, 9310.0, 15300.0, 9730.0, 7840.0, 10400.0, 16200.0, 6350.0,
            10700.0, 15400.0, 12500.0, 2850.0, 9040.0, 2700.0, 1710.0, 3430.0, 6790.0, 11600.0, 4110.0,
            7230.0, 4610.0,
        ];
        let plot = QqPlot::normal(&aluminum).unwrap();
        assert_eq!((plot.slope.round(), plot.intercept.round()), (4298.0, 7789.0));
        assert!((plot.r - 0.976).abs() < 5e-4);
        // At the median of a normal: 1.96 * slope * sqrt(pi / 2 / n).
        let middle = 1.959964 * plot.slope * (std::f64::consts::FRAC_PI_2 / 24.0).sqrt();
        assert!((plot.band(0.0) / middle - 1.0).abs() < 1e-6);
        assert!(plot.band(2.0) > plot.band(0.0));
        assert!(QqPlot::lognormal(&[1.0, 0.0, 2.0]).is_err());
        assert!(QqPlot::normal(&[5.0; 6]).is_err());
    }

    /// ProUCL's censored plot, lognormal: every nondetect takes the rank of its limit, as if measured
    /// there. Kept as evidence for docs/differences-from-proucl.md.
    fn censored_as_proucl(sample: &[Observation]) -> QqPlot {
        let ordered = sort_observations(sample);
        let position = |i: usize| (i as f64 + 0.625) / (ordered.len() as f64 + 0.25);
        let detects = ordered.iter().enumerate().filter(|(_, o)| !o.nondetect);
        let (x, y) = detects.map(|(i, o)| (normal::quantile(position(i)), o.value.ln())).unzip();
        QqPlot::fit(x, y, None).unwrap()
    }

    /// TG example 4-9 (n = 25, 11 nondetects at 7 limits): the panel of ProUCL's censored plot
    /// in figure 4-11.
    #[test]
    fn censored_plot_as_proucl() {
        let nondetects = [0.24, 0.24, 1.0, 0.24, 15.0, 10.0, 0.24, 22.0, 0.24, 5.56, 6.61];
        let detects = [1.33, 168.6, 0.28, 0.47, 18.4, 0.48, 0.26, 3.29, 2.35, 2.46, 1.1, 51.97, 3.06, 200.54];
        let sample: Vec<Observation> = nondetects
            .map(Observation::nondetect)
            .into_iter()
            .chain(detects.map(Observation::detect))
            .collect();
        let plot = censored_as_proucl(&sample);
        for (found, printed, digits) in [
            (plot.slope, 2.64, 0.005),
            (plot.intercept, 0.576, 5e-4),
            (plot.r, 0.994, 5e-4),
            (plot.x[13], 1.964, 5e-4),
        ] {
            assert!((found - printed).abs() <= digits, "{found} != {printed}");
        }
        // Zinc of Zn-Cu-two-zones-NDs, printed beside ProUCL's graph.
        let measured = values(&DETECTS, 1.0).into_iter().map(Observation::detect);
        let zinc: Vec<_> =
            measured.chain(values(&NONDETECTS, 1.0).into_iter().map(Observation::nondetect)).collect();
        let zinc = censored_as_proucl(&zinc);
        for (found, printed) in [(zinc.slope, 0.774), (zinc.intercept, 2.615), (zinc.r, 0.946)] {
            assert!((found - printed).abs() <= 5e-4, "{found} != {printed}");
        }
        // The same line as the ROS that imputes the nondetects, not ProUCL's.
        let own = QqPlot::censored(&sample, Distribution::Lognormal).unwrap();
        let ros = crate::censored::Ros::lognormal(&sample).unwrap();
        assert!((own.slope - ros.slope).abs() < 1e-9 && (own.intercept - ros.intercept).abs() < 1e-9);
        assert!((own.slope - plot.slope).abs() > 0.05, "{} {}", own.slope, plot.slope);

        // One limit below every detect: the two agree.
        let one: Vec<Observation> =
            [Observation::nondetect(0.1); 5].into_iter().chain(detects.map(Observation::detect)).collect();
        assert_eq!(QqPlot::censored(&one, Distribution::Lognormal).unwrap(), censored_as_proucl(&one));
        // Without nondetects it is the ordinary plot.
        for d in [Distribution::Normal, Distribution::Gamma, Distribution::Lognormal] {
            let detects = detects.map(Observation::detect);
            let plain = QqPlot::censored(&detects, d).unwrap();
            let values = detects.map(|o| o.value);
            let expected = match d {
                Distribution::Normal => QqPlot::normal(&values),
                Distribution::Gamma => QqPlot::gamma(&values),
                Distribution::Lognormal => QqPlot::lognormal(&values),
            };
            assert_eq!(plain, expected.unwrap());
        }
    }
}
