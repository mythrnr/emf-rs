use crate::imports::*;

/// The EmrText object contains values for text output.
///
/// If the Options field of the EmrText object contains the ETO_PDY flag, then
/// this buffer contains twice as many values as there are characters in the
/// output string, one horizontal and one vertical offset for each, in that
/// order.
///
/// If ETO_RTLREADING is specified, characters are laid right to left instead of
/// left to right. No other options affect the interpretation of this field.
///
/// The size and encoding of the characters in the OutputString is determined by
/// the type of record that contains this object, as follows:
///
/// - EMR_EXTTEXTOUTA and EMR_POLYTEXTOUTA records: 8-bit ASCII characters.
/// - EMR_EXTTEXTOUTW and EMR_POLYTEXTOUTW records: 16-bit Unicode UTF16-LE
///   characters.
#[derive(Clone, Debug)]
pub struct EmrText {
    /// Reference (8 bytes): A PointL object ([MS-WMF] section 2.2.2.15) that
    /// specifies the coordinates of the reference point used to position the
    /// string. The reference point is defined by the last EMR_SETTEXTALIGN
    /// record. If no such record has been set, the default alignment is
    /// (TA_LEFT, TA_TOP), which is specified using TextAlignmentMode flags
    /// ([MS-WMF] section 2.1.2.3).
    pub reference: wmf_core::parser::PointL,
    /// Chars (4 bytes): An unsigned integer that specifies the number of
    /// characters in the string.
    pub chars: u32,
    /// offString (4 bytes): An unsigned integer that specifies the offset to
    /// the output string in bytes, from the start of the record in which this
    /// object is contained. This value is 8- or 16-bit aligned, according to
    /// the character format.
    pub off_string: u32,
    /// Options (4 bytes): An unsigned integer that specifies how to use the
    /// rectangle specified in the Rectangle field. This field can be a
    /// combination of more than one ExtTextOutOptions enumeration values.
    pub options: crate::parser::ExtTextOutOptionsFlags,
    /// Rectangle (16 bytes, optional): A RectL object ([MS-WMF] section
    /// 2.2.2.19) that defines a clipping and/or opaquing rectangle in logical
    /// units. This rectangle is applied to the text output performed by the
    /// containing record.(In Windows implementations, this is the clipping
    /// and/or opaquing rectangle that is passed to GDI methods ExtTextOutA and
    /// ExtTextOutW.)
    pub rectangle: Option<wmf_core::parser::RectL>,
    /// offDx (4 bytes): An unsigned integer that specifies the offset to an
    /// intercharacter spacing array in bytes, from the start of the record in
    /// which this object is contained. This value is 32-bit aligned.
    pub off_dx: u32,
    /// StringBuffer (variable): The character string buffer.
    ///
    /// OutputString (variable): An array of characters that specify the string
    /// to output. The location of this field is specified by the value of
    /// offString in bytes from the start of this record. The number of
    /// characters is specified by the value of Chars.
    ///
    /// 8-bit characters are decoded as Windows-1252, because the record does
    /// not tell their character set. See [`EmrText::decode`].
    pub string_buffer: String,
    /// The bytes of a string of 8-bit characters. Empty for a Unicode string.
    pub ansi_string: Vec<u8>,
    /// DxBuffer (variable, optional): The character spacing buffer.
    ///
    /// OutputDx (variable): An array of 32-bit unsigned integers that specify
    /// the output spacing between the origins of adjacent character cells in
    /// logical units. The location of this field is specified by the value of
    /// offDx in bytes from the start of this record. If spacing is defined,
    /// this field contains the same number of values as characters in the
    /// output string.
    pub dx_buffer: Vec<u32>,
}

impl EmrText {
    /// Returns the string. 8-bit characters are decoded with `charset`, the
    /// character set of the selected font.
    pub fn decode(&self, charset: wmf_core::parser::CharacterSet) -> String {
        if self.ansi_string.is_empty() {
            return self.string_buffer.clone();
        }

        decode_ansi(&self.ansi_string, charset)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip_all,
        err(level = tracing::Level::ERROR, Display),
    ))]
    pub fn parse<R: crate::Read>(
        buf: &mut R,
        record_type: &crate::parser::RecordType,
        offset: usize,
    ) -> Result<(Self, usize), crate::parser::ParseError> {
        use crate::parser::records::{
            bounded_vec, check_total_points, discard_bytes_field,
            read_bytes_field, read_field, read_with,
        };

        const RECTANGLE_AND_OFF_DX_BYTES: usize = 16 + 4;

        let mut consumed_bytes: usize = 0;
        let reference = read_with(
            buf,
            &mut consumed_bytes,
            wmf_core::parser::PointL::parse,
        )?;
        let chars: u32 = read_field(buf, &mut consumed_bytes)?;

        // `chars` is unbounded in the spec; cap it at 16 Mi before
        // it drives the string read (`chars * 2` bytes for UTF-16)
        // and the dx_buffer read loop (`length = chars * {1, 2}`).
        check_total_points(chars)?;

        let off_string: u32 = read_field(buf, &mut consumed_bytes)?;

        let options = crate::parser::ExtTextOutOptionsFlags::from_raw(
            read_field(buf, &mut consumed_bytes)?,
        );

        // Rectangle is read when the space ahead of the string holds it
        // together with offDx. ETO_NO_RECT is not consulted, so a record
        // that sets it and has as much undefined space is misread.
        let space_before_string =
            crate::parser::checked_gap(off_string, offset + consumed_bytes)?;
        let rectangle = if space_before_string >= RECTANGLE_AND_OFF_DX_BYTES {
            Some(read_with(
                buf,
                &mut consumed_bytes,
                wmf_core::parser::RectL::parse,
            )?)
        } else {
            None
        };
        let off_dx: u32 = read_field(buf, &mut consumed_bytes)?;

        let undefined_space1_len =
            crate::parser::checked_gap(off_string, offset + consumed_bytes)?;
        discard_bytes_field(buf, &mut consumed_bytes, undefined_space1_len)?;

        let mut ansi_string = vec![];
        let string_buffer = match record_type {
            crate::parser::RecordType::EMR_EXTTEXTOUTA
            | crate::parser::RecordType::EMR_POLYTEXTOUTA => {
                ansi_string =
                    read_bytes_field(buf, &mut consumed_bytes, chars as usize)?;

                decode_ansi(
                    &ansi_string,
                    wmf_core::parser::CharacterSet::ANSI_CHARSET,
                )
            }
            crate::parser::RecordType::EMR_EXTTEXTOUTW
            | crate::parser::RecordType::EMR_POLYTEXTOUTW => {
                // Multiply in usize so a crafted `chars` close to
                // u32::MAX cannot overflow before being passed to
                // `read_bytes_field`. usize is at least 32-bit on every
                // supported target so the conversion is lossless.
                let buffer = read_bytes_field(
                    buf,
                    &mut consumed_bytes,
                    (chars as usize) * 2,
                )?;

                crate::parser::utf16le_bytes_to_string(&buffer)?
            }
            _ => {
                return Err(crate::parser::ParseError::UnexpectedPattern {
                    cause: format!(
                        "EmrText object is expected to be included in \
                         following RecordType: `EMR_EXTTEXTOUTA`, \
                         `EMR_POLYTEXTOUTA`, `EMR_EXTTEXTOUTW`, \
                         `EMR_POLYTEXTOUTW`. But record_type is \
                         {record_type:?}."
                    )
                    .into(),
                });
            }
        };

        let undefined_space2_len =
            crate::parser::checked_gap(off_dx, offset + consumed_bytes)?;
        discard_bytes_field(buf, &mut consumed_bytes, undefined_space2_len)?;

        let dx_buffer = {
            // Compute in usize to avoid the u32-multiplication
            // overflow that would let a crafted `chars` near
            // MAX_TOTAL_POINTS wrap when ETO_PDY doubles the count.
            let length = (chars as usize)
                * if options.contains(crate::parser::ExtTextOutOptions::ETO_PDY)
                {
                    2
                } else {
                    1
                };

            let mut values: Vec<u32> = bounded_vec(length);

            for _ in 0..length {
                values.push(read_field(buf, &mut consumed_bytes)?);
            }

            values
        };

        Ok((
            Self {
                reference,
                chars,
                off_string,
                options,
                rectangle,
                off_dx,
                string_buffer,
                ansi_string,
                dx_buffer,
            },
            consumed_bytes,
        ))
    }

    /// Parses the `count` objects of an EMR_POLYTEXTOUTA or
    /// EMR_POLYTEXTOUTW record from `data`, the rest of the record, which
    /// starts at `offset`.
    ///
    /// The fixed parts of all objects come first. Rectangle is always
    /// present there, as each object is an EMRTEXT structure of the Windows
    /// API. The strings and spacing arrays follow in any order.
    pub(crate) fn parse_array(
        data: &[u8],
        offset: usize,
        count: u32,
        is_unicode: bool,
    ) -> Result<Vec<Self>, crate::parser::ParseError> {
        use crate::parser::records::{
            bounded_vec, check_total_points, read_field, read_with,
        };

        const FIXED_BYTES: usize = 40;

        check_total_points(count)?;

        let fixed_bytes = count as usize * FIXED_BYTES;
        let Some((mut fixed, variable)) = data.split_at_checked(fixed_bytes)
        else {
            return Err(crate::parser::ParseError::UnexpectedPattern {
                cause: format!("the record has no room for {count} strings")
                    .into(),
            });
        };
        // Objects can point to the same bytes. The limit keeps a small
        // record from expanding into many copies of one long string.
        let mut available = variable.len();
        let mut read_at = |field_offset: u32, len: usize| {
            if len == 0 {
                return Ok(&[][..]);
            }

            let start =
                crate::parser::checked_gap(field_offset, offset + fixed_bytes)?;
            let bytes = start
                .checked_add(len)
                .and_then(|end| variable.get(start..end))
                .filter(|_| len <= available)
                .ok_or_else(|| {
                    crate::parser::ParseError::UnexpectedPattern {
                        cause: format!(
                            "{len} bytes at offset {field_offset:#010X} \
                             exceed the record",
                        )
                        .into(),
                    }
                })?;

            available -= len;

            Ok::<_, crate::parser::ParseError>(bytes)
        };
        let mut objects = bounded_vec(count as usize);

        for _ in 0..count {
            let buf = &mut fixed;
            let mut consumed_bytes: usize = 0;
            let reference = read_with(
                buf,
                &mut consumed_bytes,
                wmf_core::parser::PointL::parse,
            )?;
            let chars: u32 = read_field(buf, &mut consumed_bytes)?;
            check_total_points(chars)?;
            let off_string = read_field(buf, &mut consumed_bytes)?;
            let options = crate::parser::ExtTextOutOptionsFlags::from_raw(
                read_field(buf, &mut consumed_bytes)?,
            );
            let rectangle = read_with(
                buf,
                &mut consumed_bytes,
                wmf_core::parser::RectL::parse,
            )?;
            let off_dx = read_field(buf, &mut consumed_bytes)?;

            let char_bytes = if is_unicode { 2 } else { 1 };
            let string = read_at(off_string, chars as usize * char_bytes)?;
            let (string_buffer, ansi_string) = if is_unicode {
                (crate::parser::utf16le_bytes_to_string(string)?, vec![])
            } else {
                let charset = wmf_core::parser::CharacterSet::ANSI_CHARSET;

                (decode_ansi(string, charset), string.to_vec())
            };

            let distances = if options
                .contains(crate::parser::ExtTextOutOptions::ETO_PDY)
            {
                2
            } else {
                1
            };
            let dx_buffer = read_at(off_dx, chars as usize * distances * 4)?
                .chunks_exact(4)
                .map(|v| u32::from_le_bytes([v[0], v[1], v[2], v[3]]))
                .collect();

            objects.push(Self {
                reference,
                chars,
                off_string,
                options,
                rectangle: Some(rectangle),
                off_dx,
                string_buffer,
                ansi_string,
                dx_buffer,
            });
        }

        Ok(objects)
    }
}

/// Decodes 8-bit characters. Invalid ones are replaced.
///
/// Character sets without an encoding fall back to Windows-1252. One of them
/// is SYMBOL_CHARSET, whose characters are numbers of glyphs in the font.
fn decode_ansi(
    bytes: &[u8],
    charset: wmf_core::parser::CharacterSet,
) -> String {
    let encoding: &'static encoding_rs::Encoding = charset.into();
    let encoding = if encoding == encoding_rs::REPLACEMENT {
        encoding_rs::WINDOWS_1252
    } else {
        encoding
    };

    encoding.decode_without_bom_handling(bytes).0.into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Position of the object in EMR_EXTTEXTOUTA / EMR_EXTTEXTOUTW.
    const OBJECT_OFFSET: usize = 36;
    const OFF_DX: u32 = 80;

    /// Encodes the text "Hi" in 8-bit characters. Undefined space is
    /// filled with 0xEE.
    fn encode(off_string: u32, rectangle: Option<[u32; 4]>) -> Vec<u8> {
        let mut data = vec![];
        // Reference, Chars, offString, Options.
        for value in [7, 9, 2, off_string, 0]
            .into_iter()
            .chain(rectangle.into_iter().flatten())
            .chain([OFF_DX])
        {
            data.extend(value.to_le_bytes());
        }

        data.resize(off_string as usize - OBJECT_OFFSET, 0xEE);
        data.extend(b"Hi");
        data.resize(OFF_DX as usize - OBJECT_OFFSET, 0xEE);
        data.extend(5_u32.to_le_bytes());
        data.extend(6_u32.to_le_bytes());

        data
    }

    #[test]
    fn parts_are_read_from_their_offsets() {
        // The space from byte 56 up to the string holds offDx, and also
        // Rectangle when it has at least 20 bytes.
        let rectangle = Some([1, 2, 3, 4]);
        let cases = [(60, None), (75, None), (76, rectangle), (77, rectangle)];

        for (off_string, rectangle) in cases {
            let data = encode(off_string, rectangle);
            let (text, consumed_bytes) = EmrText::parse(
                &mut data.as_slice(),
                &crate::parser::RecordType::EMR_EXTTEXTOUTA,
                OBJECT_OFFSET,
            )
            .unwrap_or_else(|err| panic!("offString {off_string}: {err}"));

            assert_eq!(
                text.rectangle.map(|v| {
                    [v.left, v.top, v.right, v.bottom].map(i32::cast_unsigned)
                }),
                rectangle,
                "offString {off_string}",
            );
            assert_eq!(text.string_buffer, "Hi", "offString {off_string}");
            assert_eq!(text.dx_buffer, [5, 6], "offString {off_string}");
            assert_eq!(consumed_bytes, 52, "offString {off_string}");
        }
    }

    #[test]
    fn ansi_strings_are_decoded_with_the_character_set() {
        use wmf_core::parser::CharacterSet;

        // (bytes, character set, expected)
        let cases: [(&[u8], CharacterSet, &str); 8] = [
            (b"Hi", CharacterSet::ANSI_CHARSET, "Hi"),
            (b"\xE9\x80", CharacterSet::ANSI_CHARSET, "\u{E9}\u{20AC}"),
            (b"\xE9", CharacterSet::DEFAULT_CHARSET, "\u{E9}"),
            (b"\xE9", CharacterSet::RUSSIAN_CHARSET, "\u{439}"),
            (b"\x82\xA0", CharacterSet::SHIFTJIS_CHARSET, "\u{3042}"),
            // The second byte of the character is missing.
            (b"A\x82", CharacterSet::SHIFTJIS_CHARSET, "A\u{FFFD}"),
            (b"a\xB7", CharacterSet::SYMBOL_CHARSET, "a\u{B7}"),
            // The byte order mark of UTF-8 is no mark in this encoding.
            (b"\xEF\xBB\xBF", CharacterSet::ANSI_CHARSET, "\u{EF}\u{BB}\u{BF}"),
        ];

        for (bytes, charset, expected) in cases {
            assert_eq!(
                decode_ansi(bytes, charset),
                expected,
                "{bytes:X?} in {charset:?}",
            );
        }
    }
}
