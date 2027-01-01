/// The XForm object defines a two-dimensional, linear transform matrix.
///
/// The following equations specify how the matrix values are used to transform
/// a point (X,Y) to a new point (X',Y'):
///
/// ```text
/// X' = M11 * X + M21 * Y + Dx
/// Y' = M12 * X + M22 * Y + Dy
/// ```
#[derive(Clone, Debug)]
pub struct XForm {
    /// M11 (4 bytes): A FLOAT matrix value.
    pub m11: f32,
    /// M12 (4 bytes): A FLOAT matrix value.
    pub m12: f32,
    /// M21 (4 bytes): A FLOAT matrix value.
    pub m21: f32,
    /// M22 (4 bytes): A FLOAT matrix value.
    pub m22: f32,
    /// Dx (4 bytes): A FLOAT value that contains a horizontal translation
    /// component, in logical units.
    pub dx: f32,
    /// Dy (4 bytes): A FLOAT value that contains a vertical translation
    /// component, in logical units.
    pub dy: f32,
}

impl XForm {
    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip_all,
        err(level = tracing::Level::DEBUG, Display),
    ))]
    pub fn parse<R: crate::Read>(
        buf: &mut R,
    ) -> Result<(Self, usize), crate::parser::ParseError> {
        use crate::parser::records::read_field;

        let mut consumed_bytes: usize = 0;
        let m11 = read_field(buf, &mut consumed_bytes)?;
        let m12 = read_field(buf, &mut consumed_bytes)?;
        let m21 = read_field(buf, &mut consumed_bytes)?;
        let m22 = read_field(buf, &mut consumed_bytes)?;
        let dx = read_field(buf, &mut consumed_bytes)?;
        let dy = read_field(buf, &mut consumed_bytes)?;

        Ok((Self { m11, m12, m21, m22, dx, dy }, consumed_bytes))
    }

    /// Returns the factor by which the transform changes lengths. A
    /// transform that mirrors has a negative determinant, which does not
    /// affect lengths.
    pub fn calc_scale(&self) -> f32 {
        (self.m11 * self.m22 - self.m12 * self.m21).abs().sqrt()
    }

    /// Returns the factor by which the transform changes the length of
    /// horizontal lines.
    pub(crate) fn horizontal_scale(&self) -> f64 {
        f64::from(self.m11).hypot(f64::from(self.m12))
    }

    /// Whether horizontal and vertical lines stay horizontal or vertical,
    /// so that the image of a rectangle is a rectangle as well.
    pub(crate) fn is_axis_aligned(&self) -> bool {
        (self.m12 == 0.0 && self.m21 == 0.0)
            || (self.m11 == 0.0 && self.m22 == 0.0)
    }

    /// Whether all the components are numbers that an SVG can hold.
    pub(crate) fn is_finite(&self) -> bool {
        [self.m11, self.m12, self.m21, self.m22, self.dx, self.dy]
            .iter()
            .all(|v| v.is_finite())
    }

    /// Whether the transform neither turns, mirrors nor shears.
    pub(crate) fn is_upright(&self) -> bool {
        self.m11 > 0.0 && self.m12 == 0.0 && self.m21 == 0.0 && self.m22 > 0.0
    }

    /// Returns the transform that applies `self` first and `next` second.
    pub(crate) fn then(&self, next: &Self) -> Self {
        Self {
            m11: self.m11 * next.m11 + self.m12 * next.m21,
            m12: self.m11 * next.m12 + self.m12 * next.m22,
            m21: self.m21 * next.m11 + self.m22 * next.m21,
            m22: self.m21 * next.m12 + self.m22 * next.m22,
            dx: self.dx * next.m11 + self.dy * next.m21 + next.dx,
            dy: self.dx * next.m12 + self.dy * next.m22 + next.dy,
        }
    }

    /// Transforms a position, which can lie between the integer coordinates
    /// of a file.
    pub(crate) fn transform(&self, x: f64, y: f64) -> (f64, f64) {
        (
            f64::from(self.m11) * x
                + f64::from(self.m21) * y
                + f64::from(self.dx),
            f64::from(self.m12) * x
                + f64::from(self.m22) * y
                + f64::from(self.dy),
        )
    }
}

impl Default for XForm {
    fn default() -> Self {
        Self { m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, dx: 0.0, dy: 0.0 }
    }
}
