use crate::imports::*;

/// The LogFontEx object specifies the extended attributes of a logical font.
#[derive(Clone, Debug)]
pub struct LogFontEx {
    /// LogFont (92 bytes): A LogFont object that specifies the basic
    /// attributes of the logical font.
    pub log_font: crate::parser::LogFont,
    /// FullName (128 bytes): A string of 64 Unicode characters that contains
    /// the font's full name. If the length of this string is less than 64
    /// characters, a terminating NULL MUST be present, after which the
    /// remainder of this field MUST be ignored.
    pub full_name: String,
    /// Style (64 bytes): A string of 32 Unicode characters that defines the
    /// font's style. If the length of this string is less than 32 characters,
    /// a terminating NULL MUST be present, after which the remainder of this
    /// field MUST be ignored.
    pub style: String,
    /// Script (64 bytes): A string of 32 Unicode characters that defines the
    /// character set of the font. If the length of this string is less than 32
    /// characters, a terminating NULL MUST be present, after which the
    /// remainder of this field MUST be ignored.
    pub script: String,
}

impl LogFontEx {
    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip_all,
        err(level = tracing::Level::ERROR, Display),
    ))]
    pub fn parse<R: crate::Read>(
        buf: &mut R,
    ) -> Result<(Self, usize), crate::parser::ParseError> {
        use crate::parser::records::{read_array_field, read_with};

        let mut consumed_bytes: usize = 0;
        let log_font =
            read_with(buf, &mut consumed_bytes, crate::parser::LogFont::parse)?;
        let full_name: [u8; 128] = read_array_field(buf, &mut consumed_bytes)?;
        let style: [u8; 64] = read_array_field(buf, &mut consumed_bytes)?;
        let script: [u8; 64] = read_array_field(buf, &mut consumed_bytes)?;

        let (full_name, style, script) = (
            crate::parser::null_terminated_utf16le_string(&full_name)?,
            crate::parser::null_terminated_utf16le_string(&style)?,
            crate::parser::null_terminated_utf16le_string(&script)?,
        );

        Ok((Self { log_font, full_name, style, script }, consumed_bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_follows_the_end_of_a_name_is_ignored() {
        let mut data = [0; 348];
        for (offset, name) in [(92, b'A'), (220, b'B'), (284, b'C')] {
            data[offset] = name;
            data[offset + 4] = b'D';
        }

        let (font, consumed_bytes) = LogFontEx::parse(&mut &data[..]).unwrap();

        assert_eq!([&font.full_name, &font.style, &font.script], [
            "A", "B", "C"
        ],);
        assert_eq!(consumed_bytes, 348);
    }
}
