//! The geometry of elliptical arcs.

use core::f64::consts::{FRAC_PI_2, TAU};

use wmf_core::parser::{PointL, RectL};

use crate::{
    converter::playback_device_context::Area, imports::*, parser::ArcDirection,
};

/// A position between the integer coordinates of a file.
pub(crate) type Position = (f64, f64);

/// An ellipse in logical or in device coordinates.
///
/// Angles are in radians and start at the positive x axis. They grow towards
/// the positive y axis, which is clockwise on a y axis that points down.
/// They belong to the circle that is stretched into the ellipse.
#[derive(Clone, Debug)]
pub(crate) struct Ellipse {
    pub center: Position,
    pub radii: Position,
}

impl Ellipse {
    /// Returns the ellipse that fits into `rect`, unless it is flat.
    pub fn within(rect: &RectL) -> Option<Self> {
        let area = Area::from(rect);

        if area.width() == 0 || area.height() == 0 {
            return None;
        }

        let radii =
            (f64::from(area.width()) / 2.0, f64::from(area.height()) / 2.0);

        Some(Self {
            center: (
                f64::from(area.left) + radii.0,
                f64::from(area.top) + radii.1,
            ),
            radii,
        })
    }

    pub fn point(&self, angle: f64) -> Position {
        let (sin, cos) = angle.sin_cos();

        (self.center.0 + self.radii.0 * cos, self.center.1 + self.radii.1 * sin)
    }

    /// Returns the angle at which the line from the center to `point`
    /// crosses the ellipse.
    pub fn angle_towards(&self, point: &PointL) -> f64 {
        let x = (f64::from(point.x) - self.center.0) / self.radii.0;
        let y = (f64::from(point.y) - self.center.1) / self.radii.1;

        y.atan2(x)
    }

    /// Returns the Bezier curves that follow the ellipse from `start` over
    /// `sweep`, each by its two control points and its end.
    pub fn curves(&self, start: f64, sweep: f64) -> Vec<[Position; 3]> {
        // A curve follows at most a quarter closely. The tolerance keeps
        // rounding errors from adding one that is next to nothing.
        let count = (sweep.abs() / FRAC_PI_2 - 1e-9).ceil().max(1.0);
        let step = sweep / count;
        // Distance of the control points from the ends, for a radius of 1.
        let distance = 4.0 / 3.0 * (step / 4.0).tan();
        let control = |angle: f64, distance: f64| {
            let (x, y) = self.point(angle);
            let (sin, cos) = angle.sin_cos();

            (
                x - distance * self.radii.0 * sin,
                y + distance * self.radii.1 * cos,
            )
        };

        (0..count as u32)
            .map(|i| {
                let from = start + step * f64::from(i);
                let to = from + step;

                [control(from, distance), control(to, -distance), {
                    self.point(to)
                }]
            })
            .collect()
    }
}

/// Returns how far an arc in `direction` sweeps to get from the angle
/// `start` to `end`. Equal angles stand for the whole ellipse.
pub(crate) fn sweep_between(
    start: f64,
    end: f64,
    direction: ArcDirection,
) -> f64 {
    let clockwise = (end - start).rem_euclid(TAU);

    if clockwise < 1e-9 || TAU - clockwise < 1e-9 {
        return match direction {
            ArcDirection::AD_CLOCKWISE => TAU,
            ArcDirection::AD_COUNTERCLOCKWISE => -TAU,
        };
    }

    match direction {
        ArcDirection::AD_CLOCKWISE => clockwise,
        ArcDirection::AD_COUNTERCLOCKWISE => clockwise - TAU,
    }
}

#[cfg(test)]
mod tests {
    use core::f64::consts::PI;

    use super::*;

    fn assert_close(actual: f64, expected: f64, desc: &str) {
        assert!(
            (actual - expected).abs() < 1e-6,
            "{desc}: {actual} is not {expected}",
        );
    }

    #[test]
    fn curves_stay_on_the_ellipse() {
        let ellipse = Ellipse { center: (10.0, 20.0), radii: (100.0, 50.0) };

        // (start, sweep, number of curves)
        for (start, sweep, count) in [
            (0.0, TAU, 4),
            (0.0, -TAU, 4),
            (1.0, FRAC_PI_2, 1),
            (1.0, -PI, 2),
            (-2.0, 1.6, 2),
            (0.5, 0.001, 1),
        ] {
            let desc = format!("{start} + {sweep}");
            let curves = ellipse.curves(start, sweep);
            let mut from = ellipse.point(start);

            assert_eq!(curves.len(), count, "{desc}");

            for [a, b, to] in curves {
                // The middle of a Bezier curve, on the circle of radius 1.
                let middle = |p: f64, a: f64, b: f64, q: f64| {
                    (p + 3.0 * a + 3.0 * b + q) / 8.0
                };
                let x = (middle(from.0, a.0, b.0, to.0) - 10.0) / 100.0;
                let y = (middle(from.1, a.1, b.1, to.1) - 20.0) / 50.0;

                assert!((x.hypot(y) - 1.0).abs() < 1e-3, "{desc}");
                from = to;
            }

            let end = ellipse.point(start + sweep);
            assert_close(from.0, end.0, &desc);
            assert_close(from.1, end.1, &desc);
        }
    }

    #[test]
    fn sweeps_follow_the_direction() {
        use ArcDirection::{AD_CLOCKWISE, AD_COUNTERCLOCKWISE};

        for (start, end, direction, expected) in [
            (0.0, FRAC_PI_2, AD_CLOCKWISE, FRAC_PI_2),
            (0.0, FRAC_PI_2, AD_COUNTERCLOCKWISE, -1.5 * PI),
            (3.0, -3.0, AD_CLOCKWISE, TAU - 6.0),
            (3.0, -3.0, AD_COUNTERCLOCKWISE, -6.0),
            (1.0, 1.0, AD_CLOCKWISE, TAU),
            (1.0, 1.0, AD_COUNTERCLOCKWISE, -TAU),
            (PI, -PI, AD_CLOCKWISE, TAU),
        ] {
            assert_close(
                sweep_between(start, end, direction),
                expected,
                &format!("{start} to {end}, {direction:?}"),
            );
        }
    }
}
