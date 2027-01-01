use crate::imports::*;

/// The LogFontExDv object specifies the design vector for an extended logical
/// font.
#[derive(Clone, Debug)]
pub struct LogFontExDv {
    /// LogFontEx (348 bytes): A LogFontEx object that specifies the extended
    /// attributes of the logical font.
    pub log_font_ex: crate::parser::LogFontEx,
    /// DesignVector (variable): A DesignVector object. This field MUST NOT be
    /// longer than 72 bytes.
    ///
    /// A design vector SHOULD be specified only for a multiple master OpenType
    /// font.
    pub design_vector: crate::parser::DesignVector,
}

impl LogFontExDv {
    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip_all,
        err(level = tracing::Level::DEBUG, Display),
    ))]
    pub fn parse<R: crate::Read>(
        buf: &mut R,
    ) -> Result<(Self, usize), crate::parser::ParseError> {
        use crate::parser::records::read_with;

        let mut consumed_bytes: usize = 0;
        let log_font_ex = read_with(
            buf,
            &mut consumed_bytes,
            crate::parser::LogFontEx::parse,
        )?;

        let design_vector = read_with(
            buf,
            &mut consumed_bytes,
            crate::parser::DesignVector::parse,
        )?;

        Ok((Self { log_font_ex, design_vector }, consumed_bytes))
    }
}

impl From<crate::parser::LogFontPanose> for LogFontExDv {
    fn from(v: crate::parser::LogFontPanose) -> Self {
        Self {
            log_font_ex: crate::parser::LogFontEx {
                log_font: v.log_font,
                full_name: v.full_name,
                style: v.style,
                script: String::new(),
            },
            design_vector: crate::parser::DesignVector::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::LogFontPanose;

    #[test]
    fn a_design_vector_follows_the_font() {
        let mut data = vec![0; 348];
        data[92] = b'A'; // FullName
        for value in [0x0800_7664_u32, 1, 7] {
            data.extend(value.to_le_bytes());
        }

        let (font, consumed_bytes) =
            LogFontExDv::parse(&mut data.as_slice()).unwrap();

        assert_eq!(font.log_font_ex.full_name, "A");
        assert_eq!(font.design_vector.values, [7]);
        assert_eq!(consumed_bytes, 360);
    }

    #[test]
    fn a_log_font_panose_object_becomes_a_font_without_axes() {
        let mut data = [0; 320];
        data[28] = b'A'; // Facename
        data[92] = b'B'; // FullName
        data[220] = b'C'; // Style
        let (font, _) = LogFontPanose::parse(&mut &data[..]).unwrap();

        let LogFontExDv { log_font_ex, design_vector } = font.into();

        assert_eq!(log_font_ex.log_font.facename, "A");
        assert_eq!(log_font_ex.full_name, "B");
        assert_eq!(log_font_ex.style, "C");
        assert_eq!(log_font_ex.script, "");
        assert_eq!(design_vector.signature, 0x0800_7664);
        assert_eq!(design_vector.num_axes, 0);
        assert!(design_vector.values.is_empty());
    }
}
