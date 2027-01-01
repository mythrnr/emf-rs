use crate::imports::*;

/// The LogPenEx object specifies the style, width, and color of an extended
/// logical pen.
#[derive(Clone, Debug)]
pub struct LogPenEx {
    /// PenStyle (4 bytes): An unsigned integer that specifies the pen style.
    /// This value is defined from the PenStyle enumeration.
    ///
    /// The pen style is a combination of pen type, line style, line cap, and
    /// line join.
    pub pen_style: crate::parser::PenStyleFlags,
    /// An unsigned integer that specifies the width of the line drawn by the
    /// pen.
    ///
    /// If the pen type in the PenStyle field is PS_GEOMETRIC, this value is
    /// the width in logical units; otherwise, the width is specified in device
    /// units. If the pen type in the PenStyle field is PS_COSMETIC, this value
    /// MUST be 0x00000001.
    pub width: u32,
    /// BrushStyle (4 bytes): An unsigned integer that specifies a brush style
    /// for the pen from the BrushStyle enumeration ([MS-WMF] section 2.1.1.4).
    ///
    /// If the pen type in the PenStyle field is PS_GEOMETRIC, this value is
    /// either BS_SOLID or BS_HATCHED. The value of this field can be BS_NULL,
    /// but only if the line style specified in PenStyle is PS_NULL. The
    /// BS_NULL style SHOULD be used to specify a brush that has no effect.
    ///
    /// ColorRef (4 bytes): A ColorRef object ([MS-WMF] section 2.2.2.8). The
    /// interpretation of this field depends on the BrushStyle value, as shown
    /// in the table later in this section.
    ///
    /// BrushHatch (4 bytes): The brush hatch pattern. The definition of this
    /// field depends on the BrushStyle value, as shown in the table later in
    /// this section.
    pub brush: LogPenExBrush,
    /// NumStyleEntries (4 bytes): The number of elements in the array
    /// specified in the StyleEntry field. This value SHOULD be zero if
    /// PenStyle does not specify PS_USERSTYLE.
    pub num_style_entries: u32,
    /// StyleEntry (variable, optional): An array of 32-bit unsigned integers
    /// that defines the lengths of dashes and gaps in the line drawn by this
    /// pen when the value of PenStyle is PS_USERSTYLE. The array contains the
    /// number of entries specified by NumStyleEntries, but it is used as if it
    /// repeated indefinitely.
    ///
    /// The first entry in the StyleEntry array specifies the length of the
    /// first dash. The second entry specifies the length of the first gap.
    /// Thereafter, lengths of dashes and gaps alternate.
    ///
    /// If the pen type in the PenStyle field is PS_GEOMETRIC, lengths are
    /// specified in logical units; otherwise, they are specified in device
    /// units.
    ///
    /// The LogPenEx object includes the specification of brush attributes, so
    /// it can be used to draw lines that consist of custom or predefined
    /// patterns. The following table shows the relationship between the
    /// BrushStyle, ColorRef, and BrushHatch fields in this object. Only
    /// supported brush styles are listed.
    pub style_entry: Vec<u32>,
}

impl LogPenEx {
    /// The bits of the pen style that hold the line style.
    const LINE_STYLE_MASK: u32 = 0x0000_000F;

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip_all,
        err(level = tracing::Level::DEBUG, Display),
    ))]
    pub fn parse<R: crate::Read>(
        buf: &mut R,
    ) -> Result<(Self, usize), crate::parser::ParseError> {
        use crate::parser::records::{
            bounded_vec, check_total_points, read_array_field, read_field,
            read_with,
        };

        let mut consumed_bytes: usize = 0;
        let pen_style = crate::parser::PenStyleFlags::from_raw(read_field(
            buf,
            &mut consumed_bytes,
        )?);

        let Some(line_style) = Self::line_style(pen_style) else {
            return Err(crate::parser::ParseError::UnexpectedEnumValue {
                cause: format!(
                    "unexpected value as PenStyle: {:#010X}",
                    pen_style.raw(),
                )
                .into(),
            });
        };
        let width = read_field(buf, &mut consumed_bytes)?;
        let brush = if line_style == crate::parser::PenStyle::PS_NULL {
            // GDI does not look at the brush of a pen that draws nothing.
            let _: [u8; LogPenExBrush::BYTES] =
                read_array_field(buf, &mut consumed_bytes)?;

            LogPenExBrush::Null
        } else {
            read_with(buf, &mut consumed_bytes, |b| {
                LogPenExBrush::parse(b, pen_style)
            })?
        };
        let num_style_entries: u32 = read_field(buf, &mut consumed_bytes)?;

        // `num_style_entries` is unbounded in the spec; cap it before
        // driving the read loop.
        check_total_points(num_style_entries)?;

        let style_entry = {
            let mut entries: Vec<u32> = bounded_vec(num_style_entries as usize);

            for _ in 0..num_style_entries {
                entries.push(read_field(buf, &mut consumed_bytes)?);
            }

            entries
        };

        Ok((
            Self { pen_style, width, brush, num_style_entries, style_entry },
            consumed_bytes,
        ))
    }

    /// Returns the style of the line, which is a number in the low bits of the
    /// pen style, or `None` for an unknown one.
    pub(crate) fn line_style(
        pen_style: crate::parser::PenStyleFlags,
    ) -> Option<crate::parser::PenStyle> {
        crate::parser::PenStyle::from_repr(
            pen_style.raw() & Self::LINE_STYLE_MASK,
        )
    }

    pub fn black_pen() -> Self {
        Self {
            pen_style: crate::parser::PenStyleFlags::single(
                crate::parser::PenStyle::PS_SOLID,
            ),
            width: 1,
            brush: LogPenExBrush::Solid {
                color_ref: wmf_core::parser::ColorRef::black(),
            },
            num_style_entries: 0,
            style_entry: vec![],
        }
    }

    pub fn white_pen() -> Self {
        Self {
            pen_style: crate::parser::PenStyleFlags::single(
                crate::parser::PenStyle::PS_SOLID,
            ),
            width: 1,
            brush: LogPenExBrush::Solid {
                color_ref: wmf_core::parser::ColorRef::white(),
            },
            num_style_entries: 0,
            style_entry: vec![],
        }
    }

    pub fn null_pen() -> Self {
        Self {
            pen_style: crate::parser::PenStyleFlags::single(
                crate::parser::PenStyle::PS_NULL,
            ),
            width: 0,
            brush: LogPenExBrush::Null,
            num_style_entries: 0,
            style_entry: vec![],
        }
    }
}

#[derive(Clone, Debug)]
pub enum LogPenExBrush {
    Solid {
        /// A ColorRef object that specifies the color of lines drawn by the
        /// pen.
        color_ref: wmf_core::parser::ColorRef,
    },
    Null,
    Hatched {
        /// A ColorRef object that specifies the foreground color of the hatch
        /// pattern.
        color_ref: wmf_core::parser::ColorRef,
        /// A value from the HatchStyle enumeration that specifies the
        /// orientation of lines used to create the hatch. If PS_GEOMETRIC is
        /// not set in the PenStyle field, this field MUST be either
        /// HS_SOLIDTEXTCLR (`0x0008`) or HS_SOLIDBKCLR (`0x000A`).
        brush_hatch: crate::parser::HatchStyle,
    },
    Pattern {
        /// The low-order 16-bits is a value from the ColorUsage enumeration
        /// ([MS-WMF] section 2.1.1.6).
        color_usage: wmf_core::parser::ColorUsage,
    },
    DIBPattern {
        /// The low-order 16 bits is a value from the ColorUsage enumeration.
        color_usage: wmf_core::parser::ColorUsage,
    },
    DIBPatternPT {
        /// The low-order word is a value from the ColorUsage enumeration.
        color_usage: wmf_core::parser::ColorUsage,
    },
}

impl LogPenExBrush {
    /// The size of BrushStyle, ColorRef and BrushHatch.
    const BYTES: usize = 12;

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip_all,
        err(level = tracing::Level::DEBUG, Display),
    ))]
    fn parse<R: crate::Read>(
        buf: &mut R,
        pen_style: crate::parser::PenStyleFlags,
    ) -> Result<(Self, usize), crate::parser::ParseError> {
        use crate::parser::records::{read_array_field, read_wide_enum};

        let mut consumed_bytes: usize = 0;
        let brush_style = read_wide_enum(
            buf,
            &mut consumed_bytes,
            "BrushStyle",
            wmf_core::parser::BrushStyle::from_repr,
        )?;
        let color: [u8; 4] = read_array_field(buf, &mut consumed_bytes)?;
        let brush_hatch: [u8; 4] = read_array_field(buf, &mut consumed_bytes)?;

        let color_usage = || {
            // The low-order word of the color
            wmf_core::parser::ColorUsage::parse(&mut &color[..2])
                .map(|(v, _)| v)
        };

        let v = match brush_style {
            wmf_core::parser::BrushStyle::BS_SOLID => {
                let mut b = &color[..];
                let (color_ref, _) = wmf_core::parser::ColorRef::parse(&mut b)?;

                Self::Solid { color_ref }
            }
            wmf_core::parser::BrushStyle::BS_NULL => Self::Null,
            wmf_core::parser::BrushStyle::BS_HATCHED => {
                let mut b = &color[..];
                let (color_ref, _) = wmf_core::parser::ColorRef::parse(&mut b)?;
                let mut b = &brush_hatch[..];
                let (brush_hatch, _) =
                    crate::parser::HatchStyle::parse(&mut b)?;

                if !pen_style.contains(crate::parser::PenStyle::PS_GEOMETRIC)
                    && !matches!(
                        brush_hatch,
                        crate::parser::HatchStyle::HS_SOLIDTEXTCLR
                            | crate::parser::HatchStyle::HS_SOLIDBKCLR
                    )
                {
                    return Err(crate::parser::ParseError::NotSupported {
                        cause: format!(
                            "If PS_GEOMETRIC is not set in the PenStyle \
                             field, this field MUST be either HS_SOLIDTEXTCLR \
                             (0x0008) or HS_SOLIDBKCLR (0x000A). but \
                             HatchStyle is {brush_hatch:?}"
                        )
                        .into(),
                    });
                }

                Self::Hatched { color_ref, brush_hatch }
            }
            wmf_core::parser::BrushStyle::BS_PATTERN => {
                Self::Pattern { color_usage: color_usage()? }
            }
            wmf_core::parser::BrushStyle::BS_DIBPATTERN => {
                Self::DIBPattern { color_usage: color_usage()? }
            }
            wmf_core::parser::BrushStyle::BS_DIBPATTERNPT => {
                Self::DIBPatternPT { color_usage: color_usage()? }
            }
            _ => {
                return Err(crate::parser::ParseError::NotSupported {
                    cause: format!("Unsupported BrushStyle {brush_style:?}")
                        .into(),
                });
            }
        };

        Ok((v, consumed_bytes))
    }
}

impl From<crate::parser::LogPen> for LogPenEx {
    fn from(v: crate::parser::LogPen) -> Self {
        Self {
            // GDI takes the width of these pens for logical units, although
            // the specification demands PS_GEOMETRIC for that.
            pen_style: crate::parser::PenStyleFlags::from_raw(
                v.pen_style as u32
                    | crate::parser::PenStyle::PS_GEOMETRIC as u32,
            ),
            width: v.width.x.unsigned_abs(),
            brush: LogPenExBrush::Solid { color_ref: v.color_ref },
            num_style_entries: 0,
            style_entry: vec![],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_usage_of_the_colors_is_the_low_order_word() {
        // BS_PATTERN, BS_DIBPATTERN and BS_DIBPATTERNPT
        for brush_style in [3, 5, 6] {
            let bytes: Vec<u8> = [0, 1, brush_style, 0x0000_0001, 0, 0]
                .into_iter()
                .flat_map(u32::to_le_bytes)
                .collect();
            let (pen, _) = LogPenEx::parse(&mut bytes.as_slice()).unwrap();

            let (LogPenExBrush::Pattern { color_usage }
            | LogPenExBrush::DIBPattern { color_usage }
            | LogPenExBrush::DIBPatternPT { color_usage }) = pen.brush
            else {
                panic!("{brush_style}: unexpected {:?}", pen.brush);
            };

            assert_eq!(
                color_usage,
                wmf_core::parser::ColorUsage::DIB_PAL_COLORS,
                "{brush_style}",
            );
        }
    }
}
