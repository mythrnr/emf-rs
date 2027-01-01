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
    pub fn decode(
        &self,
        charset: wmf_core::parser::CharacterSet,
    ) -> Cow<'_, str> {
        if self.ansi_string.is_empty() {
            return Cow::Borrowed(&self.string_buffer);
        }

        Cow::Owned(Self::decode_ansi(&self.ansi_string, charset))
    }

    /// Decodes 8-bit characters. Invalid ones are replaced.
    fn decode_ansi(
        bytes: &[u8],
        charset: wmf_core::parser::CharacterSet,
    ) -> String {
        Self::encoding(charset)
            .decode_without_bom_handling(bytes)
            .0
            .into_owned()
    }

    /// Returns StringBuffer and the bytes of a string of 8-bit characters,
    /// whose character set is only known when it is drawn.
    fn decode_default(bytes: Vec<u8>) -> (String, Vec<u8>) {
        let charset = wmf_core::parser::CharacterSet::ANSI_CHARSET;

        (Self::decode_ansi(&bytes, charset), bytes)
    }

    /// The number of values in OutputDx, or `None` without that array. Some
    /// programs write an offDx of zero for a string without spacing.
    fn dx_count(
        off_dx: u32,
        chars: u32,
        options: crate::parser::ExtTextOutOptionsFlags,
    ) -> Option<usize> {
        if off_dx == 0 {
            return None;
        }

        // Compute in usize to avoid the u32-multiplication
        // overflow that would let a crafted `chars` near
        // MAX_TOTAL_POINTS wrap when ETO_PDY doubles the count.
        Some(chars as usize * Self::values_per_char(options))
    }

    /// Returns the encoding of 8-bit characters.
    ///
    /// Character sets without one fall back to Windows-1252. One of them is
    /// SYMBOL_CHARSET, whose characters are numbers of glyphs in the font.
    fn encoding(
        charset: wmf_core::parser::CharacterSet,
    ) -> &'static encoding_rs::Encoding {
        let encoding: &'static encoding_rs::Encoding = charset.into();

        if encoding == encoding_rs::REPLACEMENT {
            encoding_rs::WINDOWS_1252
        } else {
            encoding
        }
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip_all,
        err(level = tracing::Level::DEBUG, Display),
    ))]
    pub fn parse<R: crate::Read>(
        buf: &mut R,
        record_type: &crate::parser::RecordType,
        offset: usize,
    ) -> Result<(Self, usize), crate::parser::ParseError> {
        use crate::parser::records::{
            bounded_vec, discard_bytes_field, read_bytes_field, read_field,
            read_with,
        };

        const RECTANGLE_AND_OFF_DX_BYTES: usize = 16 + 4;

        let mut consumed_bytes: usize = 0;
        let (reference, chars, off_string, options) =
            Self::parse_head(buf, &mut consumed_bytes)?;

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

        let (string_buffer, ansi_string) = match record_type {
            crate::parser::RecordType::EMR_EXTTEXTOUTA
            | crate::parser::RecordType::EMR_POLYTEXTOUTA => {
                Self::decode_default(read_bytes_field(
                    buf,
                    &mut consumed_bytes,
                    chars as usize,
                )?)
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

                (crate::parser::utf16le_bytes_to_string(&buffer)?, vec![])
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

        let mut dx_buffer: Vec<u32> = vec![];

        if let Some(length) = Self::dx_count(off_dx, chars, options) {
            let undefined_space2_len =
                crate::parser::checked_gap(off_dx, offset + consumed_bytes)?;
            discard_bytes_field(
                buf,
                &mut consumed_bytes,
                undefined_space2_len,
            )?;

            dx_buffer = bounded_vec(length);

            for _ in 0..length {
                dx_buffer.push(read_field(buf, &mut consumed_bytes)?);
            }
        }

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
            let (reference, chars, off_string, options) =
                Self::parse_head(buf, &mut consumed_bytes)?;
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
                Self::decode_default(string.to_vec())
            };

            let length =
                Self::dx_count(off_dx, chars, options).unwrap_or_default();
            let dx_buffer = read_at(off_dx, length * 4)?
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

    /// Parses Reference, Chars, offString and Options, which every object
    /// starts with.
    fn parse_head<R: crate::Read>(
        buf: &mut R,
        consumed_bytes: &mut usize,
    ) -> Result<
        (
            wmf_core::parser::PointL,
            u32,
            u32,
            crate::parser::ExtTextOutOptionsFlags,
        ),
        crate::parser::ParseError,
    > {
        use crate::parser::records::{
            check_total_points, read_field, read_with,
        };

        let reference =
            read_with(buf, consumed_bytes, wmf_core::parser::PointL::parse)?;
        let chars = read_field(buf, consumed_bytes)?;

        // `chars` is unbounded in the spec; cap it at 16 Mi before
        // it drives the string read (`chars * 2` bytes for UTF-16)
        // and the dx_buffer read loop (`length = chars * {1, 2}`).
        check_total_points(chars)?;

        let off_string = read_field(buf, consumed_bytes)?;
        let options = crate::parser::ExtTextOutOptionsFlags::from_raw(
            read_field(buf, consumed_bytes)?,
        );

        Ok((reference, chars, off_string, options))
    }

    /// Returns where OutputDx puts each character that `decode` returns, and
    /// behind them the end of the string: how far along the baseline, and how
    /// far above it, seen from the first character. Empty without OutputDx.
    pub(crate) fn places(
        &self,
        charset: wmf_core::parser::CharacterSet,
    ) -> Vec<(f64, f64)> {
        if self.dx_buffer.is_empty() {
            return vec![];
        }

        // ETO_RTLREADING is not consulted, so a string that sets it goes
        // from left to right as well.
        //
        // GDI takes the values as signed ones, although the specification
        // calls them unsigned.
        let signed = |value: &u32| f64::from(value.cast_signed());
        let mut end = (0.0, 0.0);
        // There is a value for each byte of an 8-bit string, and for each
        // 16 bits of a Unicode string.
        let mut starts = self
            .dx_buffer
            .chunks(Self::values_per_char(self.options))
            .map(|values| {
                let start = end;

                end.0 += values.first().map_or(0.0, signed);
                end.1 += values.get(1).map_or(0.0, signed);

                start
            });
        let mut places = if self.ansi_string.is_empty() {
            let mut places = vec![];

            for c in self.string_buffer.chars() {
                places.extend(starts.next());

                for _ in 1..c.len_utf16() {
                    starts.next();
                }
            }

            places
        } else {
            Self::places_of_ansi(&self.ansi_string, charset, starts)
        };

        places.push(end);

        places
    }

    /// Returns where each character of `bytes` starts, given where each byte
    /// does.
    fn places_of_ansi(
        bytes: &[u8],
        charset: wmf_core::parser::CharacterSet,
        starts: impl Iterator<Item = (f64, f64)>,
    ) -> Vec<(f64, f64)> {
        let mut decoder =
            Self::encoding(charset).new_decoder_without_bom_handling();
        let mut decoded = String::new();
        let mut start_of_first_byte = None;
        let mut places = vec![];

        for (index, (byte, start)) in bytes.iter().zip(starts).enumerate() {
            decoded.clear();
            decoded
                .reserve(decoder.max_utf8_buffer_length(1).unwrap_or_default());
            let _ = decoder.decode_to_string(
                core::slice::from_ref(byte),
                &mut decoded,
                index + 1 == bytes.len(),
            );

            if decoded.is_empty() {
                start_of_first_byte.get_or_insert(start);
            }

            // A byte that does not belong behind the former one ends that
            // character, and is another one itself.
            for _ in decoded.chars() {
                places.push(start_of_first_byte.take().unwrap_or(start));
            }
        }

        places
    }

    /// The number of values in OutputDx for each character. With ETO_PDY, a
    /// vertical one follows each horizontal one.
    fn values_per_char(
        options: crate::parser::ExtTextOutOptionsFlags,
    ) -> usize {
        if options.contains(crate::parser::ExtTextOutOptions::ETO_PDY) {
            2
        } else {
            1
        }
    }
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
    fn arrays_are_read_from_their_offsets() {
        const ETO_PDY: u32 = 0x2000;
        const OFFSET: usize = 40;

        // (Options, whether the string is Unicode, OutputDx)
        let cases = [
            (0, false, vec![5, 6]),
            (0, true, vec![5, 6]),
            (ETO_PDY, false, vec![5, 6, 7, 8]),
            (ETO_PDY, true, vec![5, 6, 7, 8]),
        ];

        for (options, is_unicode, dx) in cases {
            let desc = format!("Options {options:#X}, Unicode {is_unicode}");
            let string = if is_unicode { b"H\0i\0" } else { b"Hi\0\0" };
            // The spacing array is ahead of the string.
            let off_dx = 80_u32;
            let off_string = off_dx + 4 * dx.len() as u32;
            let data = [7, 9, 2, off_string, options, 1, 2, 3, 4, off_dx]
                .into_iter()
                .chain(dx.iter().copied())
                .flat_map(u32::to_le_bytes)
                .chain(string.iter().copied())
                .collect::<Vec<_>>();

            let texts = EmrText::parse_array(&data, OFFSET, 1, is_unicode)
                .unwrap_or_else(|err| panic!("{desc}: {err}"));
            let [text] = &texts[..] else {
                panic!("{desc}: one object is expected");
            };
            let ansi_string: &[u8] = if is_unicode { b"" } else { b"Hi" };

            assert_eq!((text.reference.x, text.reference.y), (7, 9), "{desc}");
            assert_eq!(text.chars, 2, "{desc}");
            assert_eq!(text.off_string, off_string, "{desc}");
            assert_eq!(text.options.raw(), options, "{desc}");
            assert_eq!(text.off_dx, off_dx, "{desc}");
            assert_eq!(text.string_buffer, "Hi", "{desc}");
            assert_eq!(text.ansi_string, ansi_string, "{desc}");
            assert_eq!(text.dx_buffer, dx, "{desc}");
            assert_eq!(
                text.rectangle
                    .as_ref()
                    .map(|v| [v.left, v.top, v.right, v.bottom]),
                Some([1, 2, 3, 4]),
                "{desc}",
            );
        }
    }

    #[test]
    fn all_records_have_the_same_default_character_set() {
        const STRING: [u8; 2] = *b"\xE9\x80";

        let mut data = encode(60, None);
        data[60 - OBJECT_OFFSET..][..2].copy_from_slice(&STRING);
        let (text, _) = EmrText::parse(
            &mut data.as_slice(),
            &crate::parser::RecordType::EMR_EXTTEXTOUTA,
            OBJECT_OFFSET,
        )
        .unwrap();

        // The object ends at byte 80, and the spacing array at byte 88.
        let mut data = [7, 9, 2, 88, 0, 1, 2, 3, 4, 80, 5, 6]
            .map(u32::to_le_bytes)
            .concat();
        data.extend(STRING);
        let texts = EmrText::parse_array(&data, 40, 1, false).unwrap();

        for text in [&text, &texts[0]] {
            assert_eq!(text.string_buffer, "\u{E9}\u{20AC}");
            assert_eq!(text.ansi_string, STRING);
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
                EmrText::decode_ansi(bytes, charset),
                expected,
                "{bytes:X?} in {charset:?}",
            );
        }
    }

    /// Builds a text object of a Unicode string or of 8-bit characters.
    fn spaced_text(
        string: &str,
        bytes: &[u8],
        options: u32,
        dx: &[i32],
    ) -> EmrText {
        EmrText {
            reference: wmf_core::parser::PointL { x: 0, y: 0 },
            chars: 0,
            off_string: 0,
            options: crate::parser::ExtTextOutOptionsFlags::from_raw(options),
            rectangle: None,
            off_dx: 0,
            string_buffer: string.to_owned(),
            ansi_string: bytes.to_vec(),
            dx_buffer: dx.iter().map(|v| v.cast_unsigned()).collect(),
        }
    }

    #[test]
    fn spacing_gives_a_place_to_each_character() {
        use wmf_core::parser::CharacterSet::{
            ANSI_CHARSET, GB2312_CHARSET, SHIFTJIS_CHARSET, SYMBOL_CHARSET,
        };

        const ETO_PDY: u32 = 0x2000;

        let unicode = |string, options, dx| {
            (spaced_text(string, b"", options, dx), ANSI_CHARSET)
        };
        let ansi = |bytes, charset, options, dx| {
            (spaced_text("", bytes, options, dx), charset)
        };
        // (text and character set, how far along and above the baseline)
        let cases = [
            (unicode("Hi", 0, &[5, 6]), vec![(0, 0), (5, 0), (11, 0)]),
            (unicode("Hi", 0, &[-5, 6]), vec![(0, 0), (-5, 0), (1, 0)]),
            (unicode("Hi", ETO_PDY, &[5, 1, 6, -2]), vec![
                (0, 0),
                (5, 1),
                (11, -1),
            ]),
            // The values belong to units of 16 bits, and this character has
            // two of them.
            (unicode("\u{1F600}a", 0, &[5, 6, 7]), vec![
                (0, 0),
                (11, 0),
                (18, 0),
            ]),
            // The ones of 8-bit characters belong to bytes.
            (ansi(b"H\xE9", ANSI_CHARSET, 0, &[5, 6]), vec![
                (0, 0),
                (5, 0),
                (11, 0),
            ]),
            (ansi(b"a\xB7", SYMBOL_CHARSET, 0, &[5, 6]), vec![
                (0, 0),
                (5, 0),
                (11, 0),
            ]),
            (ansi(b"\x82\xA0", ANSI_CHARSET, 0, &[5, 6]), vec![
                (0, 0),
                (5, 0),
                (11, 0),
            ]),
            (ansi(b"\x82\xA0A", SHIFTJIS_CHARSET, 0, &[5, 6, 7]), vec![
                (0, 0),
                (11, 0),
                (18, 0),
            ]),
            (
                ansi(b"\x82\xA0A", SHIFTJIS_CHARSET, ETO_PDY, &[
                    5, 1, 6, 2, 7, 3,
                ]),
                vec![(0, 0), (11, 3), (18, 6)],
            ),
            (
                ansi(b"A\x81\x30\x81\x30B", GB2312_CHARSET, 0, &[
                    5, 6, 7, 8, 9, 10,
                ]),
                vec![(0, 0), (5, 0), (35, 0), (45, 0)],
            ),
            // These bytes are characters, and no mark of another encoding.
            (ansi(b"\xEF\xBB\xBF", ANSI_CHARSET, 0, &[5, 6, 7]), vec![
                (0, 0),
                (5, 0),
                (11, 0),
                (18, 0),
            ]),
            // The second byte of a character is invalid, which makes it a
            // character of its own, or missing.
            (ansi(b"\x82 A", SHIFTJIS_CHARSET, 0, &[5, 6, 7]), vec![
                (0, 0),
                (5, 0),
                (11, 0),
                (18, 0),
            ]),
            (ansi(b"A\x82", SHIFTJIS_CHARSET, 0, &[5, 6]), vec![
                (0, 0),
                (5, 0),
                (11, 0),
            ]),
        ];

        for ((text, charset), expected) in cases {
            let expected: Vec<_> = expected
                .into_iter()
                .map(|(along, above)| (f64::from(along), f64::from(above)))
                .collect();
            let string = text.decode(charset);

            assert_eq!(text.places(charset), expected, "{text:?}");
            assert_eq!(string.chars().count() + 1, expected.len(), "{text:?}");
        }
    }

    #[test]
    fn text_without_spacing_gives_no_places() {
        for (string, bytes) in [("Hi", &b""[..]), ("", b"Hi"), ("", b"")] {
            let text = spaced_text(string, bytes, 0, &[]);
            let places =
                text.places(wmf_core::parser::CharacterSet::ANSI_CHARSET);

            assert!(places.is_empty(), "{text:?}");
        }
    }
}
