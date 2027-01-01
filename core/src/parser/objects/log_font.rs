use crate::imports::*;

/// The LogFont object specifies the basic attributes of a logical font.
#[derive(Clone, Debug)]
pub struct LogFont {
    /// Height (4 bytes): A signed integer that specifies the height of the
    /// font's character cell in logical units. The character height value,
    /// also known as the em size, is the character cell height value minus the
    /// internal leading value. The font mapper SHOULD interpret the value
    /// specified in the Height field in the following manner.
    ///
    /// | Value | Meaning |
    /// |:-|:-|
    /// | `0x00000000 < value` | The font mapper transforms this value into device units and matches it against the cell height of the available fonts. |
    /// | `0x00000000` | The font mapper uses a default height value when it searches for a match. |
    /// | `value < 0x00000000` | The font mapper transforms this value into device units and matches its absolute value against the character height of the available fonts. |
    ///
    /// For all height comparisons, the font mapper SHOULD look for the largest
    /// font that does not exceed the requested size.
    pub height: i32,
    /// Width (4 bytes): A signed integer that specifies the average width of
    /// characters in the font in logical units. If the Width field value is
    /// zero, an appropriate value SHOULD (In Windows implementations, the
    /// aspect ratio of the device is matched against the digitization aspect
    /// ratios of the available fonts to find the closest match, determined by
    /// the absolute value of the difference.) be calculated from other values
    /// in this object to find a font that has the typographer's intended
    /// aspect ratio.
    pub width: i32,
    /// Escapement (4 bytes): A signed integer that specifies the angle, in
    /// tenths of degrees, between the escapement vector and the x-axis of the
    /// device. The escapement vector is parallel to the baseline of a row of
    /// text.
    ///
    /// When the graphics mode is set to GM_ADVANCED, the escapement angle of
    /// the string can be specified independently of the orientation angle of
    /// the string's characters.
    pub escapement: i32,
    /// Orientation (4 bytes): A signed integer that specifies the angle, in
    /// tenths of degrees, between each character's baseline and the x-axis of
    /// the device.
    pub orientation: i32,
    /// Weight (4 bytes): A signed integer that specifies the weight of the
    /// font in the range zero through 1000. For example, 400 is normal and 700
    /// is bold. If this value is zero, a default weight can be used.
    ///
    /// Windows uses a weight value of 400 by default.
    ///
    /// | Value | Weight |
    /// |:-|:-|
    /// | Thin | 100 |
    /// | Extra Light (Ultra Light) | 200 |
    /// | Light | 300 |
    /// | Normal (Regular) | 400 |
    /// | Medium | 500 |
    /// | Semi-Bold (Demi-Bold) | 600 |
    /// | Bold | 700 |
    /// | Extra Bold (Ultra Bold) | 800 |
    /// | Heavy (Black) | 900 |
    pub weight: i32,
    /// Italic (1 byte): An unsigned integer that specifies an italic font if
    /// set to 0x01; otherwise, it MUST be set to 0x00.
    pub italic: bool,
    /// Underline (1 byte): An unsigned integer that specifies an underlined
    /// font if set to 0x01; otherwise, it MUST be set to 0x00.
    pub underline: bool,
    /// StrikeOut (1 byte): An unsigned integer that specifies a strikeout font
    /// if set to 0x01; otherwise, it MUST be set to 0x00.
    pub strike_out: bool,
    /// CharSet (1 byte): An unsigned integer that specifies the set of
    /// character glyphs. It MUST be a value in the CharacterSet enumeration
    /// ([MS-WMF] section 2.1.1.5). If the character set is unknown, metafile
    /// processing SHOULD NOT attempt to translate or interpret strings that
    /// are rendered with that font.
    ///
    /// If a typeface name is specified in the Facename field, the CharSet
    /// field value MUST match the character set of that typeface.
    ///
    /// An unknown value is read as `DEFAULT_CHARSET`.
    pub charset: wmf_core::parser::CharacterSet,
    /// OutPrecision (1 byte): An unsigned integer that specifies the output
    /// precision. The output precision defines how closely the font is
    /// required to match the requested height, width, character orientation,
    /// escapement, pitch, and font type. It MUST be a value from the
    /// OutPrecision enumeration ([MS-WMF] section 2.1.1.21).
    ///
    /// Applications can use the output precision to control how the font
    /// mapper chooses a font when the operating system contains more than one
    /// font with a specified name. For example, if an operating system
    /// contains a font named Symbol in rasterized and TrueType forms, an
    /// output precision value of OUT_TT_PRECIS forces the font mapper to
    /// choose the TrueType version. A value of OUT_TT_ONLY_PRECIS forces the
    /// font mapper to choose a TrueType font, even if it is necessary to
    /// substitute a TrueType font with another name.
    ///
    /// An unknown value is read as `OUT_DEFAULT_PRECIS`.
    pub out_precision: wmf_core::parser::OutPrecision,
    /// ClipPrecision (1 byte): An unsigned integer that specifies the clipping
    /// precision. The clipping precision defines how to clip characters that
    /// are partially outside the clipping region. It can be one or more of the
    /// ClipPrecision Flags ([MS-WMF] section 2.1.2.1).
    pub clip_precision: BTreeSet<wmf_core::parser::ClipPrecision>,
    /// Quality (1 byte): An unsigned integer that specifies the output
    /// quality. The output quality defines how closely to attempt to match the
    /// logical-font attributes to those of an actual physical font. It MUST be
    /// one of the values in the FontQuality enumeration ([MS-WMF] section
    /// 2.1.1.10).
    ///
    /// An unknown value is read as `DEFAULT_QUALITY`.
    pub quality: wmf_core::parser::FontQuality,
    /// PitchAndFamily (1 byte): A PitchAndFamily object ([MS-WMF] section
    /// 2.2.2.14) that specifies the pitch and family of the font. Font
    /// families describe the look of a font in a general way. They are
    /// intended for specifying a font when the specified typeface is not
    /// available.
    ///
    /// Unknown values are read as `FF_DONTCARE` and `DEFAULT_PITCH`.
    pub pitch_and_family: wmf_core::parser::PitchAndFamily,
    /// Facename (64 bytes): A string of no more than 32 Unicode characters
    /// that specifies the typeface name of the font. If the length of this
    /// string is less than 32 characters, a terminating NULL MUST be present,
    /// after which the remainder of this field MUST be ignored.
    pub facename: String,
}

impl LogFont {
    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip_all,
        err(level = tracing::Level::ERROR, Display),
    ))]
    pub fn parse<R: crate::Read>(
        buf: &mut R,
    ) -> Result<(Self, usize), crate::parser::ParseError> {
        use strum::IntoEnumIterator;
        use wmf_core::parser::{
            CharacterSet, FamilyFont, FontQuality, OutPrecision,
            PitchAndFamily, PitchFont,
        };

        use crate::parser::records::{read_array_field, read_field};

        let mut consumed_bytes: usize = 0;
        let height = read_field(buf, &mut consumed_bytes)?;
        let width = read_field(buf, &mut consumed_bytes)?;
        let escapement = read_field(buf, &mut consumed_bytes)?;
        let orientation = read_field(buf, &mut consumed_bytes)?;
        let weight = read_field(buf, &mut consumed_bytes)?;
        // GDI takes every value but zero for a set flag.
        let flags: [u8; 3] = read_array_field(buf, &mut consumed_bytes)?;
        let [italic, underline, strike_out] = flags.map(|v| v != 0x00);
        // GDI chooses a physical font also for the values that it does not
        // know.
        let charset =
            CharacterSet::from_repr(read_field(buf, &mut consumed_bytes)?)
                .unwrap_or(CharacterSet::DEFAULT_CHARSET);
        let out_precision =
            OutPrecision::from_repr(read_field(buf, &mut consumed_bytes)?)
                .unwrap_or(OutPrecision::OUT_DEFAULT_PRECIS);

        let clip_precision = {
            let v: u8 = read_field(buf, &mut consumed_bytes)?;

            wmf_core::parser::ClipPrecision::iter()
                .filter(|c| v & (*c as u8) == (*c as u8))
                .collect()
        };

        let quality =
            FontQuality::from_repr(read_field(buf, &mut consumed_bytes)?)
                .unwrap_or(FontQuality::DEFAULT_QUALITY);
        let pitch_and_family = {
            let v: u8 = read_field(buf, &mut consumed_bytes)?;

            PitchAndFamily {
                family: FamilyFont::from_repr(v >> 4)
                    .unwrap_or(FamilyFont::FF_DONTCARE),
                pitch: PitchFont::from_repr(v & 0x03)
                    .unwrap_or(PitchFont::DEFAULT_PITCH),
            }
        };

        let facename = {
            let v: [u8; 64] = read_array_field(buf, &mut consumed_bytes)?;
            crate::parser::null_terminated_utf16le_string(&v)?
        };

        Ok((
            Self {
                height,
                width,
                escapement,
                orientation,
                weight,
                italic,
                underline,
                strike_out,
                charset,
                out_precision,
                clip_precision,
                quality,
                pitch_and_family,
                facename,
            },
            consumed_bytes,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_value_stands_for_the_default() {
        // (CharSet, OutPrecision, Quality and PitchAndFamily, font)
        let cases = [
            (
                [0x80, 7, 5, 0x31],
                (
                    wmf_core::parser::CharacterSet::SHIFTJIS_CHARSET,
                    wmf_core::parser::OutPrecision::OUT_TT_ONLY_PRECIS,
                    wmf_core::parser::FontQuality::CLEARTYPE_QUALITY,
                    wmf_core::parser::FamilyFont::FF_MODERN,
                    wmf_core::parser::PitchFont::FIXED_PITCH,
                ),
            ),
            // Windows defines CLEARTYPE_NATURAL_QUALITY as 6.
            (
                [3, 11, 6, 0x63],
                (
                    wmf_core::parser::CharacterSet::DEFAULT_CHARSET,
                    wmf_core::parser::OutPrecision::OUT_DEFAULT_PRECIS,
                    wmf_core::parser::FontQuality::DEFAULT_QUALITY,
                    wmf_core::parser::FamilyFont::FF_DONTCARE,
                    wmf_core::parser::PitchFont::DEFAULT_PITCH,
                ),
            ),
        ];

        for ([charset, out_precision, quality, pitch_and_family], expected) in
            cases
        {
            let mut data = [0; 92];
            data[23] = charset;
            data[24] = out_precision;
            data[26] = quality;
            data[27] = pitch_and_family;

            let (font, consumed_bytes) =
                LogFont::parse(&mut &data[..]).unwrap();

            assert_eq!(
                (
                    font.charset,
                    font.out_precision,
                    font.quality,
                    font.pitch_and_family.family,
                    font.pitch_and_family.pitch,
                ),
                expected,
            );
            assert_eq!(consumed_bytes, 92);
        }
    }

    #[test]
    fn every_value_but_zero_sets_a_flag() {
        // (Italic, Underline and StrikeOut, whether they are set)
        let cases = [
            ([0; 3], [false; 3]),
            ([1; 3], [true; 3]),
            ([2; 3], [true; 3]),
            ([255; 3], [true; 3]),
            ([1, 0, 0], [true, false, false]),
            ([0, 1, 0], [false, true, false]),
            ([0, 0, 1], [false, false, true]),
        ];

        for (values, expected) in cases {
            let mut data = [0; 92];
            data[20..23].copy_from_slice(&values);

            let (font, _) = LogFont::parse(&mut &data[..]).unwrap();

            assert_eq!(
                [font.italic, font.underline, font.strike_out],
                expected,
                "{values:?}",
            );
        }
    }

    #[test]
    fn half_of_a_surrogate_pair_does_not_make_a_name_unusable() {
        let mut data = [0; 92];
        for (i, unit) in [0x41, 0xD83D, 0x42].into_iter().enumerate() {
            data[28 + 2 * i..][..2].copy_from_slice(&u16::to_le_bytes(unit));
        }

        let (font, consumed_bytes) = LogFont::parse(&mut &data[..]).unwrap();

        assert_eq!(font.facename, "A\u{FFFD}B");
        assert_eq!(consumed_bytes, 92);
    }
}
