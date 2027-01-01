use crate::imports::*;

/// The LogFontPanose object specifies the PANOSE characteristics of a logical
/// font.
#[derive(Clone, Debug)]
pub struct LogFontPanose {
    /// LogFont (92 bytes): A LogFont object that specifies the basic
    /// attributes of the logical font.
    pub log_font: crate::parser::LogFont,
    /// FullName (128 bytes): A string of 64 Unicode characters that defines
    /// the font's full name. If the length of this string is less than 64
    /// characters, a terminating NULL MUST be present, after which the
    /// remainder of this field MUST be ignored.
    pub full_name: String,
    /// Style (64 bytes): A string of 32 Unicode characters that defines the
    /// font's style. If the length of this string is less than 32 characters,
    /// a terminating NULL MUST be present, after which the remainder of this
    /// field MUST be ignored.
    pub style: String,
    /// Version (4 bytes): This field MUST be ignored.
    pub version: [u8; 4],
    /// StyleSize (4 bytes): An unsigned integer that specifies the point size
    /// at which font hinting is performed. If set to zero, font hinting is
    /// performed at the point size corresponding to the Height field in the
    /// LogFont object in the LogFont field.
    pub style_size: u32,
    /// Match (4 bytes): This field MUST be ignored.
    _match: [u8; 4],
    /// Reserved (4 bytes): An unsigned integer that MUST be set to zero and
    /// MUST be ignored.
    pub reserved: u32,
    /// VendorId (4 bytes): This field MUST be ignored.
    pub vendor_id: [u8; 4],
    /// Culture (4 bytes): An unsigned integer that MUST be set to zero and
    /// MUST be ignored.
    pub culture: u32,
    /// Panose (10 bytes): A Panose object that specifies the PANOSE
    /// characteristics of the logical font. If all fields of this object are
    /// zero, it MUST be ignored. It is also read like this when one of its
    /// fields has an unknown value.
    pub panose: crate::parser::Panose,
    /// Padding (2 bytes): A field that exists only to ensure 32-bit alignment
    /// of this structure. It MUST be ignored.
    pub padding: [u8; 2],
}

impl LogFontPanose {
    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip_all,
        err(level = tracing::Level::ERROR, Display),
    ))]
    pub fn parse<R: crate::Read>(
        buf: &mut R,
    ) -> Result<(Self, usize), crate::parser::ParseError> {
        use crate::parser::records::{read_array_field, read_field, read_with};

        /// The size of a Panose object.
        const PANOSE_BYTES: usize = 10;

        let mut consumed_bytes: usize = 0;
        let log_font =
            read_with(buf, &mut consumed_bytes, crate::parser::LogFont::parse)?;

        let full_name_bytes: [u8; 128] =
            read_array_field(buf, &mut consumed_bytes)?;
        let style_bytes: [u8; 64] = read_array_field(buf, &mut consumed_bytes)?;
        let version: [u8; 4] = read_array_field(buf, &mut consumed_bytes)?;
        let style_size = read_field(buf, &mut consumed_bytes)?;
        let _match: [u8; 4] = read_array_field(buf, &mut consumed_bytes)?;
        let reserved = read_field(buf, &mut consumed_bytes)?;
        let vendor_id: [u8; 4] = read_array_field(buf, &mut consumed_bytes)?;
        let culture = read_field(buf, &mut consumed_bytes)?;
        let panose_bytes: [u8; PANOSE_BYTES] =
            read_array_field(buf, &mut consumed_bytes)?;
        // GDI creates the font without looking at its Panose object, and one
        // of zeros stands for none.
        let (panose, _) = crate::parser::Panose::parse(&mut &panose_bytes[..])
            .or_else(|_| {
                crate::parser::Panose::parse(&mut &[0; PANOSE_BYTES][..])
            })?;
        let padding: [u8; 2] = read_array_field(buf, &mut consumed_bytes)?;

        let full_name =
            crate::parser::null_terminated_utf16le_string(&full_name_bytes)?;
        let style =
            crate::parser::null_terminated_utf16le_string(&style_bytes)?;

        Ok((
            Self {
                log_font,
                full_name,
                style,
                version,
                style_size,
                _match,
                reserved,
                vendor_id,
                culture,
                panose,
                padding,
            },
            consumed_bytes,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_follows_the_end_of_a_name_is_ignored() {
        // The first half of a surrogate pair, which is no text.
        const REST: [u8; 2] = 0xD800_u16.to_le_bytes();

        let mut data = [0; 320];
        data[92..94].copy_from_slice(&[b'A', 0]);
        data[96..98].copy_from_slice(&REST);
        data[220..222].copy_from_slice(&[b'B', 0]);
        data[224..226].copy_from_slice(&REST);

        let (font, consumed_bytes) =
            LogFontPanose::parse(&mut &data[..]).unwrap();

        assert_eq!(font.full_name, "A");
        assert_eq!(font.style, "B");
        assert_eq!(consumed_bytes, 320);
    }

    #[test]
    fn an_unknown_panose_value_stands_for_no_panose_object() {
        // (Weight, FamilyType and Weight of the font)
        let cases = [(11, (2, 11)), (12, (0, 0)), (0xFF, (0, 0))];

        for (weight, expected) in cases {
            let mut data = [0; 320];
            data[308] = 2; // FamilyType
            data[310] = weight;
            data[318..].copy_from_slice(&[3, 4]); // Padding

            let (font, _) = LogFontPanose::parse(&mut &data[..])
                .unwrap_or_else(|err| panic!("Weight {weight}: {err}"));

            assert_eq!(
                (font.panose.family_type as u8, font.panose.weight as u8),
                expected,
                "Weight {weight}",
            );
            assert_eq!(font.padding, [3, 4], "Weight {weight}");
        }
    }
}
