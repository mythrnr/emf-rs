use crate::imports::*;

/// The EMR_HEADER record is the starting point of an EMF metafile. It specifies
/// properties of the device on which the image in the metafile was recorded;
/// this information in the header record makes it possible for EMF metafiles to
/// be independent of any specific output device.
#[derive(Clone, Debug)]
pub struct EMR_HEADER {
    /// Type (4 bytes): An unsigned integer that identifies this record type as
    /// EMR_HEADER. This value is 0x00000001.
    pub record_type: crate::parser::RecordType,
    /// Size (4 bytes): An unsigned integer that specifies the size in bytes of
    /// this record in the metafile. This value MUST be a multiple of 4 bytes.
    pub size: crate::parser::Size,
    /// EmfHeader (80 bytes): A Header object, which contains information about
    /// the content and structure of the metafile.
    pub emf_header: crate::parser::Header,
    /// EmfHeaderRecordBuffer (variable, optional): An array of bytes that
    /// contains the remainder of the EMF header record.
    pub emf_header_record_buffer: Option<EmfHeaderRecordBuffer>,
}

impl EMR_HEADER {
    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip_all,
        err(level = tracing::Level::DEBUG, Display),
    ))]
    pub fn parse<R: crate::Read>(
        buf: &mut R,
    ) -> Result<Self, crate::parser::ParseError> {
        use crate::parser::records::{
            consume_remaining_bytes, read_field, read_with,
        };

        // The frame size is reconstructed from the inline `Type` and `Size`
        // fields here; downstream readers receive the resulting `Size`
        // already advanced past those two fields.
        let mut header_bytes: usize = 0;
        let record_type = read_with(
            buf,
            &mut header_bytes,
            crate::parser::RecordType::parse,
        )?;
        let size_value = read_field(buf, &mut header_bytes)?;

        crate::parser::ParseError::expect_eq(
            "record_type",
            record_type as u32,
            crate::parser::RecordType::EMR_HEADER as u32,
        )?;

        // Validate the raw size up front so downstream `byte_count()`
        // consumers cannot be steered into oversized allocations.
        let mut size = crate::parser::Size::parse(size_value)?;
        size.consume(header_bytes);

        let emf_header =
            read_with(buf, &mut size, crate::parser::Header::parse)?;

        let (emf_header_record_buffer, size) =
            EmfHeaderRecordBuffer::parse(buf, &emf_header, size)?;

        consume_remaining_bytes(buf, size.remaining_bytes())?;

        Ok(Self { record_type, size, emf_header, emf_header_record_buffer })
    }
}

#[derive(Clone, Debug)]
pub enum EmfHeaderRecordBuffer {
    /// The EmfMetafileHeader record is the header record used in the original
    /// version of EMF metafiles.
    EmfMetafileHeader {
        /// EmfDescription (variable): A null-terminated Unicode UTF16-LE
        /// string of arbitrary length and content. Its location in the record
        /// and number of characters are specified by the offDescription and
        /// nDescription fields, respectively, in EmfHeader. If the value of
        /// either field is zero, no description string is present.
        emf_description: Option<String>,
    },
    /// The EmfMetafileHeaderExtension1 record is the header record used in the
    /// first extension to EMF metafiles. Following the EmfHeaderExtension1
    /// field, the remaining fields are optional and can be present in any
    /// order.
    EmfMetafileHeaderExtension1 {
        /// EmfHeaderExtension1 (12 bytes): A HeaderExtension1 object, which
        /// specifies additional information about the image in the metafile.
        emf_header_extension_1: crate::parser::HeaderExtension1,
        /// EmfDescription (variable): A null-terminated Unicode UTF16-LE
        /// string of arbitrary length and content. Its location in the record
        /// and number of characters are specified by the offDescription and
        /// nDescription fields, respectively, in EmfHeader. If the value of
        /// either field is zero, no description string is present.
        emf_description: Option<String>,
        /// EmfPixelFormat (40 bytes): A PixelFormatDescriptor object, which
        /// specifies the pixel format that was defined when the metafile was
        /// recorded. Its size and location in the record are specified by the
        /// cbPixelFormat and offPixelFormat fields, respectively, in
        /// EmfHeaderExtension1. If the value of either field is zero, no pixel
        /// format descriptor is present.
        emf_pixel_format: Option<crate::parser::PixelFormatDescriptor>,
    },
    EmfMetafileHeaderExtension2 {
        /// EmfHeaderExtension1 (12 bytes): A HeaderExtension1 object, which
        /// specifies additional information about the image in the metafile.
        emf_header_extension_1: crate::parser::HeaderExtension1,
        /// EmfHeaderExtension2 (8 bytes): A HeaderExtension2 object, which
        /// specifies additional information about the image in the metafile.
        emf_header_extension_2: crate::parser::HeaderExtension2,
        /// EmfDescription (variable): A null-terminated Unicode UTF16-LE
        /// string of arbitrary length and content. Its location in the record
        /// and number of characters are specified by the offDescription and
        /// nDescription fields, respectively, in EmfHeader. If the value of
        /// either field is zero, no description string is present.
        emf_description: Option<String>,
        /// EmfPixelFormat (40 bytes): A PixelFormatDescriptor object that
        /// specifies the last pixel format that was defined when the metafile
        /// was recorded. Its size and location in the record are specified by
        /// the cbPixelFormat and offPixelFormat fields, respectively, in
        /// EmfHeaderExtension1. If the value of either field is zero, no pixel
        /// format descriptor is present.
        emf_pixel_format: Option<crate::parser::PixelFormatDescriptor>,
    },
}

impl EmfHeaderRecordBuffer {
    /// End of the HeaderExtension1 object.
    const EXTENSION_1_END: u32 = 100;
    /// End of the HeaderExtension2 object.
    const EXTENSION_2_END: u32 = 108;
    /// End of the Header object, which follows Type and Size.
    const HEADER_END: u32 = 88;

    fn parse<R: crate::Read>(
        buf: &mut R,
        emf_header: &crate::parser::Header,
        mut size: crate::parser::Size,
    ) -> Result<(Option<Self>, crate::parser::Size), crate::parser::ParseError>
    {
        use crate::parser::records::read_with;

        // Valid header record size?
        if size.byte_count() < Self::HEADER_END as usize {
            return Ok((None, size));
        }

        // Initialize HeaderSize to minimum
        // Set HeaderSize to header record size
        let mut header_size = size.byte_count() as u32;

        // Valid description values?
        // Computed in u64 because the sum can exceed u32.
        let description_end = u64::from(emf_header.off_description)
            + u64::from(emf_header.n_description) * 2;

        if emf_header.off_description >= Self::HEADER_END
            && description_end <= size.byte_count() as u64
        {
            // Set HeaderSize to description offset
            header_size = emf_header.off_description;
        }

        // Header big enough to contain extension?
        if header_size < Self::EXTENSION_1_END {
            return Self::parse_as_emf_file_header(buf, emf_header, size);
        }

        let emf_header_extension_1 =
            read_with(buf, &mut size, crate::parser::HeaderExtension1::parse)?;

        // Valid pixel format values?
        let pixel_format_end =
            u64::from(emf_header_extension_1.off_pixel_format)
                + u64::from(emf_header_extension_1.cb_pixel_format);

        if emf_header_extension_1.off_pixel_format >= Self::EXTENSION_1_END
            && pixel_format_end <= size.byte_count() as u64
            // Pixel format before description?
            && emf_header_extension_1.off_pixel_format < header_size
        {
            // Set HeaderSize to pixel format offset
            header_size = emf_header_extension_1.off_pixel_format;
        }

        if header_size < Self::EXTENSION_2_END {
            Self::parse_as_emf_file_header_extension_1(
                buf,
                emf_header,
                emf_header_extension_1,
                size,
            )
        } else {
            Self::parse_as_emf_file_header_extension_2(
                buf,
                emf_header,
                emf_header_extension_1,
                size,
            )
        }
    }

    fn parse_as_emf_file_header<R: crate::Read>(
        buf: &mut R,
        emf_header: &crate::parser::Header,
        mut size: crate::parser::Size,
    ) -> Result<(Option<Self>, crate::parser::Size), crate::parser::ParseError>
    {
        let emf_description =
            Self::parse_description(buf, emf_header, &mut size)?;

        Ok((Some(Self::EmfMetafileHeader { emf_description }), size))
    }

    fn parse_as_emf_file_header_extension_1<R: crate::Read>(
        buf: &mut R,
        emf_header: &crate::parser::Header,
        emf_header_extension_1: crate::parser::HeaderExtension1,
        mut size: crate::parser::Size,
    ) -> Result<(Option<Self>, crate::parser::Size), crate::parser::ParseError>
    {
        let (emf_description, emf_pixel_format) = Self::parse_optional_parts(
            buf,
            emf_header,
            &emf_header_extension_1,
            &mut size,
        )?;

        Ok((
            Some(Self::EmfMetafileHeaderExtension1 {
                emf_header_extension_1,
                emf_description,
                emf_pixel_format,
            }),
            size,
        ))
    }

    fn parse_as_emf_file_header_extension_2<R: crate::Read>(
        buf: &mut R,
        emf_header: &crate::parser::Header,
        emf_header_extension_1: crate::parser::HeaderExtension1,
        mut size: crate::parser::Size,
    ) -> Result<(Option<Self>, crate::parser::Size), crate::parser::ParseError>
    {
        use crate::parser::records::read_with;

        let emf_header_extension_2 =
            read_with(buf, &mut size, crate::parser::HeaderExtension2::parse)?;

        let (emf_description, emf_pixel_format) = Self::parse_optional_parts(
            buf,
            emf_header,
            &emf_header_extension_1,
            &mut size,
        )?;

        Ok((
            Some(Self::EmfMetafileHeaderExtension2 {
                emf_header_extension_1,
                emf_header_extension_2,
                emf_description,
                emf_pixel_format,
            }),
            size,
        ))
    }

    /// Reads the description and the pixel format in the order in which
    /// the record stores them, because the input cannot be rewound.
    fn parse_optional_parts<R: crate::Read>(
        buf: &mut R,
        emf_header: &crate::parser::Header,
        emf_header_extension_1: &crate::parser::HeaderExtension1,
        size: &mut crate::parser::Size,
    ) -> Result<
        (Option<String>, Option<crate::parser::PixelFormatDescriptor>),
        crate::parser::ParseError,
    > {
        if emf_header_extension_1.off_pixel_format < emf_header.off_description
        {
            let pixel_format =
                Self::parse_pixel_format(buf, emf_header_extension_1, size)?;
            let description = Self::parse_description(buf, emf_header, size)?;

            Ok((description, pixel_format))
        } else {
            let description = Self::parse_description(buf, emf_header, size)?;
            let pixel_format =
                Self::parse_pixel_format(buf, emf_header_extension_1, size)?;

            Ok((description, pixel_format))
        }
    }

    fn parse_description<R: crate::Read>(
        buf: &mut R,
        emf_header: &crate::parser::Header,
        size: &mut crate::parser::Size,
    ) -> Result<Option<String>, crate::parser::ParseError> {
        use crate::parser::records::{discard_bytes_field, read_bytes_field};

        if emf_header.off_description == 0 || emf_header.n_description == 0 {
            return Ok(None);
        }

        let undef_offset = size.checked_offset(emf_header.off_description)?;
        discard_bytes_field(buf, size, undef_offset)?;

        let b = read_bytes_field(
            buf,
            size,
            (emf_header.n_description as usize).saturating_mul(2),
        )?;

        Ok(Some(crate::parser::utf16le_bytes_to_string(&b)?))
    }

    fn parse_pixel_format<R: crate::Read>(
        buf: &mut R,
        emf_header_extension_1: &crate::parser::HeaderExtension1,
        size: &mut crate::parser::Size,
    ) -> Result<
        Option<crate::parser::PixelFormatDescriptor>,
        crate::parser::ParseError,
    > {
        use crate::parser::records::{discard_bytes_field, read_with};

        if emf_header_extension_1.cb_pixel_format == 0
            || emf_header_extension_1.off_pixel_format == 0
        {
            return Ok(None);
        }

        let undef_offset =
            size.checked_offset(emf_header_extension_1.off_pixel_format)?;
        discard_bytes_field(buf, size, undef_offset)?;
        let pixel_format =
            read_with(buf, size, crate::parser::PixelFormatDescriptor::parse)?;

        Ok(Some(pixel_format))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fields of EMR_HEADER that locate its optional parts.
    #[derive(Clone, Copy, Default)]
    struct Layout {
        size: u32,
        off_description: u32,
        n_description: u32,
        off_pixel_format: u32,
        cb_pixel_format: u32,
    }

    /// Builds an EMR_HEADER of `layout.size` bytes. Undefined space is
    /// filled with 0xEE, and `description` and `pixel_format` place the
    /// parts at the given offsets.
    fn header_record(
        layout: Layout,
        description: Option<usize>,
        pixel_format: Option<usize>,
    ) -> Vec<u8> {
        let mut data = vec![0xEE_u8; layout.size as usize];
        let mut put = |offset: usize, bytes: &[u8]| {
            if let Some(slot) = data.get_mut(offset..offset + bytes.len()) {
                slot.copy_from_slice(bytes);
            }
        };

        put(0, &1_u32.to_le_bytes());
        put(4, &layout.size.to_le_bytes());
        put(8, &[0; 32]); // Bounds and Frame
        put(40, &0x464D_4520_u32.to_le_bytes());
        put(44, &0x0001_0000_u32.to_le_bytes());
        put(48, &[0; 12]); // Bytes, Records, Handles and Reserved
        put(60, &layout.n_description.to_le_bytes());
        put(64, &layout.off_description.to_le_bytes());
        put(68, &[0; 20]); // nPalEntries, Device and Millimeters
        put(88, &layout.cb_pixel_format.to_le_bytes());
        put(92, &layout.off_pixel_format.to_le_bytes());
        put(96, &0_u32.to_le_bytes()); // bOpenGL
        put(100, &11_u32.to_le_bytes()); // MicrometersX
        put(104, &22_u32.to_le_bytes()); // MicrometersY

        if let Some(offset) = description {
            // Pads a longer description with NUL characters.
            put(offset, &vec![0; layout.n_description as usize * 2]);
            put(offset, &[b'H', 0, b'i', 0]);
        }

        if let Some(offset) = pixel_format {
            let mut bytes = [0_u8; 40];
            bytes[0] = 40; // nSize
            bytes[2] = 1; // nVersion
            bytes[9] = 24; // cColorBits
            put(offset, &bytes);
        }

        data
    }

    /// Reduces the parsed optional parts to the name of the variant, the
    /// description and cColorBits of the pixel format.
    fn summarize(
        buffer: Option<EmfHeaderRecordBuffer>,
    ) -> (&'static str, Option<String>, Option<u8>) {
        match buffer {
            None => ("none", None, None),
            Some(EmfHeaderRecordBuffer::EmfMetafileHeader {
                emf_description,
            }) => ("base", emf_description, None),
            Some(EmfHeaderRecordBuffer::EmfMetafileHeaderExtension1 {
                emf_description,
                emf_pixel_format,
                ..
            }) => (
                "extension 1",
                emf_description,
                emf_pixel_format.map(|v| v.c_color_bits),
            ),
            Some(EmfHeaderRecordBuffer::EmfMetafileHeaderExtension2 {
                emf_header_extension_2,
                emf_description,
                emf_pixel_format,
                ..
            }) => {
                assert_eq!(emf_header_extension_2.micrometers_x, 11);
                assert_eq!(emf_header_extension_2.micrometers_y, 22);

                (
                    "extension 2",
                    emf_description,
                    emf_pixel_format.map(|v| v.c_color_bits),
                )
            }
        }
    }

    #[test]
    fn optional_parts_are_read_behind_undefined_space() {
        struct TestCase {
            desc: &'static str,
            layout: Layout,
            expected: (&'static str, Option<&'static str>, Option<u8>),
        }

        let cases = [
            TestCase {
                desc: "Base header without a description",
                layout: Layout { size: 88, ..Layout::default() },
                expected: ("base", None, None),
            },
            TestCase {
                desc: "Base header with a description after a gap",
                layout: Layout {
                    size: 96,
                    off_description: 92,
                    n_description: 2,
                    ..Layout::default()
                },
                expected: ("base", Some("Hi"), None),
            },
            TestCase {
                desc: "Extension 1 with both parts after gaps",
                layout: Layout {
                    size: 147,
                    off_description: 102,
                    n_description: 2,
                    off_pixel_format: 107,
                    cb_pixel_format: 40,
                },
                expected: ("extension 1", Some("Hi"), Some(24)),
            },
            TestCase {
                desc: "Extension 1 without a pixel format",
                layout: Layout {
                    size: 104,
                    off_description: 100,
                    n_description: 2,
                    ..Layout::default()
                },
                expected: ("extension 1", Some("Hi"), None),
            },
            TestCase {
                desc: "Extension 2 with both parts after gaps",
                layout: Layout {
                    size: 160,
                    off_description: 112,
                    n_description: 2,
                    off_pixel_format: 120,
                    cb_pixel_format: 40,
                },
                expected: ("extension 2", Some("Hi"), Some(24)),
            },
            TestCase {
                desc: "Extension 2 without optional parts",
                layout: Layout { size: 108, ..Layout::default() },
                expected: ("extension 2", None, None),
            },
            TestCase {
                desc: "Description that ends with the record",
                layout: Layout {
                    size: 108,
                    off_description: 88,
                    n_description: 10,
                    ..Layout::default()
                },
                expected: ("base", Some("Hi\0\0\0\0\0\0\0\0"), None),
            },
            TestCase {
                desc: "Extension 1 with a pixel format that ends the record",
                layout: Layout {
                    size: 148,
                    off_description: 100,
                    n_description: 2,
                    off_pixel_format: 108,
                    cb_pixel_format: 40,
                },
                expected: ("extension 1", Some("Hi"), Some(24)),
            },
            TestCase {
                desc: "Extension 1 with a pixel format alone",
                layout: Layout {
                    size: 140,
                    off_pixel_format: 100,
                    cb_pixel_format: 40,
                    ..Layout::default()
                },
                expected: ("extension 1", None, Some(24)),
            },
            TestCase {
                desc: "Extension 1 one byte short of extension 2",
                layout: Layout {
                    size: 147,
                    off_pixel_format: 107,
                    cb_pixel_format: 40,
                    ..Layout::default()
                },
                expected: ("extension 1", None, Some(24)),
            },
            TestCase {
                desc: "Extension 1 with the pixel format ahead",
                layout: Layout {
                    size: 160,
                    off_description: 144,
                    n_description: 2,
                    off_pixel_format: 104,
                    cb_pixel_format: 40,
                },
                expected: ("extension 1", Some("Hi"), Some(24)),
            },
            TestCase {
                desc: "Extension 2 with a pixel format alone",
                layout: Layout {
                    size: 148,
                    off_pixel_format: 108,
                    cb_pixel_format: 40,
                    ..Layout::default()
                },
                expected: ("extension 2", None, Some(24)),
            },
            TestCase {
                desc: "Extension 2 with the pixel format ahead",
                layout: Layout {
                    size: 160,
                    off_description: 152,
                    n_description: 2,
                    off_pixel_format: 110,
                    cb_pixel_format: 40,
                },
                expected: ("extension 2", Some("Hi"), Some(24)),
            },
            TestCase {
                desc: "Pixel format range one byte past the record",
                layout: Layout {
                    size: 148,
                    off_description: 100,
                    n_description: 2,
                    off_pixel_format: 108,
                    cb_pixel_format: 41,
                },
                expected: ("extension 1", Some("Hi"), Some(24)),
            },
            TestCase {
                desc: "Pixel format range past u32",
                layout: Layout {
                    size: 148,
                    off_description: 100,
                    n_description: 2,
                    off_pixel_format: 108,
                    cb_pixel_format: u32::MAX - 107,
                },
                expected: ("extension 1", Some("Hi"), Some(24)),
            },
            TestCase {
                desc: "A description needs offDescription",
                layout: Layout {
                    size: 160,
                    n_description: 2,
                    ..Layout::default()
                },
                expected: ("extension 2", None, None),
            },
            TestCase {
                desc: "A description needs nDescription",
                layout: Layout {
                    size: 160,
                    off_description: 112,
                    ..Layout::default()
                },
                expected: ("extension 2", None, None),
            },
            TestCase {
                desc: "A pixel format needs cbPixelFormat",
                layout: Layout {
                    size: 160,
                    off_pixel_format: 120,
                    ..Layout::default()
                },
                expected: ("extension 2", None, None),
            },
            TestCase {
                desc: "A pixel format needs offPixelFormat",
                layout: Layout {
                    size: 160,
                    cb_pixel_format: 40,
                    ..Layout::default()
                },
                expected: ("extension 2", None, None),
            },
        ];

        for (i, case) in cases.into_iter().enumerate() {
            let layout = case.layout;
            let data = header_record(
                layout,
                (layout.off_description > 0)
                    .then_some(layout.off_description as usize),
                (layout.off_pixel_format > 0)
                    .then_some(layout.off_pixel_format as usize),
            );
            let mut reader = data.as_slice();
            let header = EMR_HEADER::parse(&mut reader)
                .unwrap_or_else(|err| panic!("case {i}: {}: {err}", case.desc));
            let (variant, description, color_bits) =
                summarize(header.emf_header_record_buffer);

            assert_eq!(
                (variant, description.as_deref(), color_bits),
                case.expected,
                "case {i}: {}",
                case.desc,
            );
            assert!(reader.is_empty(), "case {i}: {}: data left", case.desc);
        }
    }

    #[test]
    fn parts_that_do_not_fit_the_layout_are_rejected() {
        let cases = [
            // The description ends 2 bytes past the record, so byte 88
            // is taken for Extension 1 and is already read.
            Layout {
                size: 108,
                off_description: 88,
                n_description: 11,
                ..Layout::default()
            },
            // The description ends 1 byte past the record.
            Layout {
                size: 108,
                off_description: 89,
                n_description: 10,
                ..Layout::default()
            },
            // Extension 1 ends at byte 100, and its description at 104.
            Layout {
                size: 160,
                off_description: 100,
                n_description: 2,
                off_pixel_format: 99,
                cb_pixel_format: 40,
            },
            // The pixel format ends 1 byte past the record, so it does not
            // limit the header, and Extension 2 ends at byte 108.
            Layout {
                size: 160,
                off_pixel_format: 107,
                cb_pixel_format: 54,
                ..Layout::default()
            },
        ];

        for (i, layout) in cases.into_iter().enumerate() {
            let data = header_record(layout, None, None);

            // Undefined bytes would fail to parse as well, so make sure that
            // it is the offset that is rejected.
            let err = EMR_HEADER::parse(&mut data.as_slice()).unwrap_err();
            assert!(
                err.to_string().contains("is less than consumed bytes"),
                "case {i}: {err}",
            );
        }
    }

    #[test]
    fn unreadable_parts_are_rejected() {
        let layout = Layout {
            size: 147,
            off_description: 102,
            n_description: 2,
            off_pixel_format: 107,
            cb_pixel_format: 40,
        };
        let data = header_record(layout, Some(102), Some(107));
        assert!(EMR_HEADER::parse(&mut data.as_slice()).is_ok());

        // The file ends ahead of the pixel format, then inside of it.
        for len in [106, 120] {
            let mut reader = &data[..len];

            assert!(
                EMR_HEADER::parse(&mut reader).is_err(),
                "a header cut to {len} bytes must be rejected",
            );
        }

        // A high surrogate without its counterpart is replaced.
        let mut data = data;
        data[102..106].copy_from_slice(&[0x00, 0xD8, b'i', 0]);
        let header = EMR_HEADER::parse(&mut data.as_slice()).unwrap();
        let (_, description, _) = summarize(header.emf_header_record_buffer);
        assert_eq!(description.as_deref(), Some("\u{FFFD}i"));
    }
}
