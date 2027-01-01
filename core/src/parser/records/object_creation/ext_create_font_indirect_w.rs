use crate::imports::*;

/// The logical font that an [`EMR_EXTCREATEFONTINDIRECTW`] record holds.
#[derive(Clone, Debug)]
pub enum ELW {
    /// The parser returns a single object. Data behind it is ignored. The
    /// font has no axes when its design vector is missing or invalid.
    LogFontExDv(Vec<crate::parser::LogFontExDv>),
    LogFontPanose(crate::parser::LogFontPanose),
}

/// The EMR_EXTCREATEFONTINDIRECTW record defines a logical font for graphics
/// operations.
///
/// The logical font object defined by this record can be selected into the
/// playback device context by an EMR_SELECTOBJECT record, which specifies the
/// logical font to use in subsequent graphics operations.
#[derive(Clone, Debug)]
pub struct EMR_EXTCREATEFONTINDIRECTW {
    /// Type (4 bytes): An unsigned integer that identifies this record type as
    /// EMR_EXTCREATEFONTINDIRECTW. This value is 0x00000052.
    pub record_type: crate::parser::RecordType,
    /// Size (4 bytes): An unsigned integer that specifies the size in bytes of
    /// this record in the metafile. This value MUST be a multiple of 4 bytes.
    pub size: crate::parser::Size,
    /// ihFonts (4 bytes): An unsigned integer that specifies the index of the
    /// logical font object in the EMF object table. This index MUST be saved
    /// so that this object can be reused or modified.
    pub ih_fonts: u32,
    /// elw (variable): A LogFontExDv object, which specifies the logical font.
    /// A LogFont object MAY(Windows NT 3.1, Windows NT 3.5, Windows NT 3.51,
    /// and Windows NT 4.0 metafiles contain a LogFont object in this field.)
    /// be present instead. The process for determining the type of object in
    /// this field is described below.
    ///
    /// The type of logical font object in the elw field of this record is
    /// determined by the following algorithm (all size and length values are
    /// in bytes):
    ///
    /// - First, note that the size in bytes of the static part of this
    ///   record—that is, the sum of the sizes of its Type, Size, and ihFonts
    ///   fields—is 12.
    /// - Next, note that because the size in bytes of the entire record is
    ///   present in its Size field, the size in bytes of the variable-length
    ///   elw field can be computed as follows. `Size - 12`
    /// - The size of the elw field must be equal to or greater than the size
    ///   of a LogFontPanose object.(On Microsoft Windows, if the size of the
    ///   elw field is less than the size of a LogFontPanose object, Windows
    ///   GDI copies the data from the elw field into a zero-initialized
    ///   LogFontPanose object and processes this new LogFontPanose object as
    ///   input instead.)
    /// - If the size of the elw field is equal to the size of a LogFontPanose
    ///   object, elw MUST be treated as a fixed-length LogFontPanose object.
    /// - If the size of the elw field is greater than the size of a
    ///   LogFontPanose object, then elw MUST be treated as a variable-length
    ///   LogFontExDv object.
    pub elw: ELW,
}

impl EMR_EXTCREATEFONTINDIRECTW {
    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip_all,
        fields(record_type = ?record_type),
        err(level = tracing::Level::ERROR, Display),
    ))]
    pub fn parse<R: crate::Read>(
        buf: &mut R,
        record_type: crate::parser::RecordType,
        mut size: crate::parser::Size,
    ) -> Result<Self, crate::parser::ParseError> {
        use crate::parser::{
            DesignVector, LogFontEx, LogFontExDv, LogFontPanose,
            records::{consume_remaining_bytes, read_bytes_field, read_field},
        };

        /// The size of a LogFontPanose object.
        const LOG_FONT_PANOSE_BYTES: usize = 320;
        /// The size of a LogFontExDv object, which starts with a LogFontEx
        /// object of 348 bytes, with the largest number of axes.
        const LOG_FONT_EX_DV_BYTES: usize = 348 + DesignVector::MAX_BYTES;

        crate::parser::ParseError::expect_eq(
            "record_type",
            record_type as u32,
            crate::parser::RecordType::EMR_EXTCREATEFONTINDIRECTW as u32,
        )?;

        let ih_fonts: u32 = read_field(buf, &mut size)?;

        let elw_size = size.remaining_bytes();
        let mut bytes = read_bytes_field(
            buf,
            &mut size,
            elw_size.min(LOG_FONT_EX_DV_BYTES),
        )?;

        // GDI completes a shorter object with zeros, like the LogFont object
        // in the metafiles of Windows NT.
        let elw = if elw_size <= LOG_FONT_PANOSE_BYTES {
            bytes.resize(LOG_FONT_PANOSE_BYTES, 0);

            let (font, _) = LogFontPanose::parse(&mut bytes.as_slice())?;

            ELW::LogFontPanose(font)
        } else {
            bytes.resize(LOG_FONT_EX_DV_BYTES, 0);

            let mut rest = bytes.as_slice();
            let (log_font_ex, _) = LogFontEx::parse(&mut rest)?;
            // GDI creates the font without looking at its design vector.
            let design_vector = DesignVector::parse(&mut rest)
                .map_or_else(|_| DesignVector::default(), |(v, _)| v);

            ELW::LogFontExDv(vec![LogFontExDv { log_font_ex, design_vector }])
        };

        consume_remaining_bytes(buf, size.remaining_bytes())?;

        Ok(Self { record_type, size, ih_fonts, elw })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_font_beyond_a_log_font_panose_object_has_a_design_vector() {
        const SIGNATURE: u32 = 0x0800_7664;

        // (length, Signature, NumAxes, axes of the font)
        let cases = [
            (356, SIGNATURE, 0, &[][..]),
            (364, SIGNATURE, 2, &[1, 2]),
            (420, SIGNATURE, 16, &[
                1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
            ]),
            // An object that is cut short is completed with zeros.
            (355, SIGNATURE, 2, &[0, 0]),
            (360, SIGNATURE, 2, &[1, 0]),
            // GDI uses the font also without a valid design vector.
            (321, SIGNATURE, 2, &[]),
            (364, 0, 2, &[]),
            (424, SIGNATURE, 17, &[]),
        ];

        for (len, signature, num_axes, axes) in cases {
            let mut elw = vec![0; 348];
            elw[28] = b'A'; // Facename
            elw.extend(signature.to_le_bytes());
            elw.extend(u32::to_le_bytes(num_axes));
            elw.extend((1..=17).flat_map(i32::to_le_bytes));

            let mut data = 5_u32.to_le_bytes().to_vec(); // ihFonts
            data.extend(&elw[..len]);

            let mut size = crate::parser::Size::from(8 + data.len() as u32);
            size.consume(8);
            // The next record, which must be left alone.
            data.extend([0x0E, 0, 0, 0]);

            let mut reader = data.as_slice();
            let record = EMR_EXTCREATEFONTINDIRECTW::parse(
                &mut reader,
                crate::parser::RecordType::EMR_EXTCREATEFONTINDIRECTW,
                size,
            );
            let desc = format!("{len} bytes, {signature:#X}, {num_axes} axes");
            let record = record.unwrap_or_else(|err| panic!("{desc}: {err}"));

            let ELW::LogFontExDv(fonts) = record.elw else {
                panic!("{desc}: not a LogFontExDv object");
            };
            let [font] = fonts.as_slice() else {
                panic!("{desc}: {} objects", fonts.len());
            };

            assert_eq!(font.log_font_ex.log_font.facename, "A", "{desc}");
            assert_eq!(font.design_vector.values, axes, "{desc}");
            assert_eq!(
                font.design_vector.num_axes as usize,
                axes.len(),
                "{desc}",
            );
            assert_eq!(reader, [0x0E, 0, 0, 0], "{desc}");
        }
    }

    #[test]
    fn what_follows_a_log_font_ex_dv_object_is_ignored() {
        let mut data = 5_u32.to_le_bytes().to_vec(); // ihFonts
        data.resize(4 + 348, 0);
        data.extend(0x0800_7664_u32.to_le_bytes()); // Signature
        data.extend(0_u32.to_le_bytes()); // NumAxes
        // As long as another object.
        data.resize(data.len() + 356, 0xEE);

        let mut size = crate::parser::Size::from(8 + data.len() as u32);
        size.consume(8);
        // The next record, which must be left alone.
        data.extend([0x0E, 0, 0, 0]);

        let mut reader = data.as_slice();
        let elw = EMR_EXTCREATEFONTINDIRECTW::parse(
            &mut reader,
            crate::parser::RecordType::EMR_EXTCREATEFONTINDIRECTW,
            size,
        )
        .unwrap()
        .elw;

        assert!(matches!(&elw, ELW::LogFontExDv(v) if v.len() == 1), "{elw:?}");
        assert_eq!(reader, [0x0E, 0, 0, 0]);
    }

    #[test]
    fn a_font_that_ends_ahead_of_its_size_is_rejected() {
        // A LogFont object, and objects with a design vector.
        for len in [92, 321, 356, 500] {
            let mut size = crate::parser::Size::from(8 + 4 + len);
            size.consume(8);

            let result = EMR_EXTCREATEFONTINDIRECTW::parse(
                &mut vec![0; 4 + len as usize - 1].as_slice(),
                crate::parser::RecordType::EMR_EXTCREATEFONTINDIRECTW,
                size,
            );

            assert!(result.is_err(), "{len} bytes: {result:?}");
        }
    }

    #[test]
    fn a_short_font_is_completed_with_zeros() {
        // A LogFont object, followed by fields that are not zero.
        let mut elw = vec![];
        for value in [-30_i32, 0, 0, 0, 700, 0, 0] {
            elw.extend(value.to_le_bytes());
        }
        elw.extend([b'B', 0, b'C', 0]);
        elw.resize(92, 0);
        elw.extend([b'D', 0]);
        elw.resize(220, 0);
        elw.extend([b'E', 0]);
        elw.resize(284, 0);
        elw.resize(320, 1);

        // (length, (Height, Weight, Facename, FullName, Style, Padding))
        let cases = [
            (0, (0, 0, "", "", "", [0, 0])),
            (4, (-30, 0, "", "", "", [0, 0])),
            // Ends within the name of the typeface.
            (30, (-30, 700, "B", "", "", [0, 0])),
            // A LogFont object alone.
            (92, (-30, 700, "BC", "", "", [0, 0])),
            (93, (-30, 700, "BC", "D", "", [0, 0])),
            (319, (-30, 700, "BC", "D", "E", [1, 0])),
            (320, (-30, 700, "BC", "D", "E", [1, 1])),
        ];

        for (len, expected) in cases {
            let mut data = 5_u32.to_le_bytes().to_vec(); // ihFonts
            data.extend(&elw[..len]);

            let mut size = crate::parser::Size::from(8 + data.len() as u32);
            size.consume(8);
            // The next record, which must be left alone.
            data.extend([0x0E, 0, 0, 0]);

            let mut reader = data.as_slice();
            let record = EMR_EXTCREATEFONTINDIRECTW::parse(
                &mut reader,
                crate::parser::RecordType::EMR_EXTCREATEFONTINDIRECTW,
                size,
            )
            .unwrap_or_else(|err| panic!("{len} bytes: {err}"));

            let ELW::LogFontPanose(font) = record.elw else {
                panic!("{len} bytes: not a LogFontPanose object");
            };

            assert_eq!(record.ih_fonts, 5, "{len} bytes");
            assert_eq!(
                (
                    font.log_font.height,
                    font.log_font.weight,
                    font.log_font.facename.as_str(),
                    font.full_name.as_str(),
                    font.style.as_str(),
                    font.padding,
                ),
                expected,
                "{len} bytes",
            );
            assert_eq!(reader, [0x0E, 0, 0, 0], "{len} bytes");
        }
    }
}
