/// The LogPen object defines the style, width, and color of a logical pen.
#[derive(Clone, Debug)]
pub struct LogPen {
    /// PenStyle (4 bytes): An unsigned integer that specifies a value from the
    /// PenStyle enumeration.
    pub pen_style: crate::parser::PenStyle,
    /// Width (8 bytes): A PointL object ([MS-WMF] section 2.2.2.15) that
    /// specifies the width of the pen by the value of its x field. The value
    /// of its y field MUST be ignored.
    ///
    /// If the pen type in the PenStyle field is PS_GEOMETRIC, this value is
    /// the width in logical units; otherwise, the width is specified in device
    /// units. If the pen type in the PenStyle field is PS_COSMETIC, this value
    /// MUST be 0x00000001.
    pub width: wmf_core::parser::PointL,
    /// ColorRef (4 bytes): A ColorRef object ([MS-WMF] section 2.2.2.8) that
    /// specifies the pen color value.
    pub color_ref: wmf_core::parser::ColorRef,
}

impl LogPen {
    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip_all,
        err(level = tracing::Level::DEBUG, Display),
    ))]
    pub fn parse<R: crate::Read>(
        buf: &mut R,
    ) -> Result<(Self, usize), crate::parser::ParseError> {
        use crate::parser::{
            PenStyle,
            records::{read_field, read_with},
        };

        let mut consumed_bytes: usize = 0;
        // GDI takes every other style for a solid line.
        let pen_style =
            PenStyle::from_repr(read_field(buf, &mut consumed_bytes)?)
                .filter(|style| *style <= PenStyle::PS_INSIDEFRAME)
                .unwrap_or(PenStyle::PS_SOLID);
        let width = read_with(
            buf,
            &mut consumed_bytes,
            wmf_core::parser::PointL::parse,
        )?;
        let color_ref = read_with(
            buf,
            &mut consumed_bytes,
            wmf_core::parser::ColorRef::parse,
        )?;

        Ok((Self { pen_style, width, color_ref }, consumed_bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::imports::*;

    #[test]
    fn a_style_above_ps_insideframe_is_solid() {
        let cases = [
            (0, crate::parser::PenStyle::PS_SOLID),
            (1, crate::parser::PenStyle::PS_DASH),
            (5, crate::parser::PenStyle::PS_NULL),
            (6, crate::parser::PenStyle::PS_INSIDEFRAME),
            (7, crate::parser::PenStyle::PS_SOLID),
            (8, crate::parser::PenStyle::PS_SOLID),
            (9, crate::parser::PenStyle::PS_SOLID),
            (0x0100, crate::parser::PenStyle::PS_SOLID),
            (u32::MAX, crate::parser::PenStyle::PS_SOLID),
        ];

        for (style, expected) in cases {
            let bytes: Vec<u8> = [style, 1, 0, 0]
                .into_iter()
                .flat_map(u32::to_le_bytes)
                .collect();
            let (pen, _) = LogPen::parse(&mut bytes.as_slice()).unwrap();

            assert_eq!(pen.pen_style, expected, "{style:#X}");
        }
    }
}
