use crate::imports::*;

/// The EMR_EXTCREATEPEN record defines an extended logical pen for graphics
/// operations. An optional DIB can be specified to use as the line style.
///
/// The extended logical pen object defined by this record can be selected into
/// the playback device context by an EMR_SELECTOBJECT record, which specifies
/// the logical pen to use in subsequent graphics operations.
#[derive(Clone, Debug)]
pub struct EMR_EXTCREATEPEN {
    /// Type (4 bytes): An unsigned integer that identifies this record type as
    /// EMR_EXTCREATEPEN. This value is 0x0000005F.
    pub record_type: crate::parser::RecordType,
    /// Size (4 bytes): An unsigned integer that specifies the size in bytes of
    /// this record in the metafile. This value MUST be a multiple of 4 bytes.
    pub size: crate::parser::Size,
    /// ihPen (4 bytes): An unsigned integer that specifies the index of the
    /// extended logical pen object in the EMF object table. This index MUST be
    /// saved so that this object can be reused or modified.
    pub ih_pen: u32,
    /// offBmi (4 bytes): An unsigned integer that specifies the offset from
    /// the start of this record to the DIB header if the record contains a
    /// DIB.
    pub off_bmi: u32,
    /// cbBmi (4 bytes): An unsigned integer that specifies the size of the DIB
    /// header if the record contains a DIB.
    pub cb_bmi: u32,
    /// offBits (4 bytes): An unsigned integer that specifies the offset from
    /// the start of this record to the DIB bits if the record contains a DIB.
    pub off_bits: u32,
    /// cbBits (4 bytes): An unsigned integer that specifies the size of the
    /// DIB bits if the record contains a DIB.
    pub cb_bits: u32,
    /// elp (variable): A LogPenEx object that specifies an extended logical
    /// pen with attributes including an optional line style array.
    pub elp: crate::parser::LogPenEx,
    /// BitmapBuffer (variable, optional): An array of bytes containing a
    /// packed DIB in the form of a DeviceIndependentBitmap object ([MS-WMF]
    /// section 2.2.2.9). It is not required to be contiguous with the fixed
    /// portion of this record.
    ///
    /// BmiSrc (variable): The DIB header, which is the DibHeaderInfo field of
    /// a DeviceIndependentBitmap object. Like BitsSrc, it is `None` also when
    /// the header is invalid, or when a part of the DIB lies outside of its
    /// place in the record.
    pub bmi_src: Option<wmf_core::parser::BitmapInfoHeader>,
    /// BitsSrc (variable): The DIB bits, which is the aData field of a
    /// DeviceIndependentBitmap object.
    pub bits_src: Option<Vec<u8>>,
}

impl EMR_EXTCREATEPEN {
    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip_all,
        fields(record_type = ?record_type),
        err(level = tracing::Level::DEBUG, Display),
    ))]
    pub fn parse<R: crate::Read>(
        buf: &mut R,
        record_type: crate::parser::RecordType,
        mut size: crate::parser::Size,
    ) -> Result<Self, crate::parser::ParseError> {
        use crate::parser::records::{
            consume_remaining_bytes, read_dib, read_field, read_with,
        };

        crate::parser::ParseError::expect_eq(
            "record_type",
            record_type as u32,
            crate::parser::RecordType::EMR_EXTCREATEPEN as u32,
        )?;

        let ih_pen = read_field(buf, &mut size)?;
        let off_bmi: u32 = read_field(buf, &mut size)?;
        let cb_bmi: u32 = read_field(buf, &mut size)?;
        let off_bits = read_field(buf, &mut size)?;
        let cb_bits = read_field(buf, &mut size)?;
        let elp = read_with(buf, &mut size, crate::parser::LogPenEx::parse)?;

        let (bmi_src, bits_src) = if off_bmi > 0 && cb_bmi > 0 {
            let mut dib_size = size;
            let mut reader =
                RecordReader { remaining_bytes: size.remaining_bytes(), buf };
            let dib = read_dib(
                &mut reader,
                &mut dib_size,
                off_bmi,
                off_bits,
                cb_bits,
            );
            // `dib_size` lacks what has been read of an unusable header.
            size.consume(size.remaining_bytes() - reader.remaining_bytes);

            match dib {
                Ok((bmi_src, _, bits_src)) => (Some(bmi_src), Some(bits_src)),
                // GDI creates the pen all the same.
                Err(err) => {
                    info!(%err, "the bitmap of a pen is left out");

                    (None, None)
                }
            }
        } else {
            (None, None)
        };

        consume_remaining_bytes(buf, size.remaining_bytes())?;

        Ok(Self {
            record_type,
            size,
            ih_pen,
            off_bmi,
            cb_bmi,
            off_bits,
            cb_bits,
            elp,
            bmi_src,
            bits_src,
        })
    }
}

/// Reads no further than to the end of the record, and keeps track of what
/// is left of it even if a parser fails.
struct RecordReader<'a, R> {
    remaining_bytes: usize,
    buf: &'a mut R,
}

impl<R: crate::Read> embedded_io::ErrorType for RecordReader<'_, R> {
    type Error = R::Error;
}

impl<R: crate::Read> crate::Read for RecordReader<'_, R> {
    fn read(&mut self, out: &mut [u8]) -> Result<usize, Self::Error> {
        let len = out.len().min(self.remaining_bytes);
        let read_bytes = self.buf.read(&mut out[..len])?;
        self.remaining_bytes = self.remaining_bytes.saturating_sub(read_bytes);

        Ok(read_bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the fields of a solid pen up to the size of the header of its
    /// bitmap. The header starts at offset 52, and the bits at 92.
    fn fields(header_size: u32) -> Vec<u8> {
        [1, 52, 40, 92, 0, 0, 1, 0, 0, 0, 0, header_size]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect()
    }

    #[test]
    fn a_pen_that_ends_ahead_of_its_size_is_rejected() {
        let mut size = crate::parser::Size::from(92);
        size.consume(8);

        // Within the fields, and within and behind the size of the header.
        for len in [20, 46, 52, 83] {
            let mut bytes = fields(40);
            bytes.resize(84, 0);

            let result = EMR_EXTCREATEPEN::parse(
                &mut &bytes[..len],
                crate::parser::RecordType::EMR_EXTCREATEPEN,
                size,
            );

            assert!(result.is_err(), "{len} bytes: {result:?}");
        }
    }

    #[test]
    fn an_unusable_header_does_not_affect_the_next_record() {
        // (description, size that the header declares, bytes of the header)
        let cases = [
            ("Cut off by the end of the record", 40, 8),
            ("Of an unknown size", 7, 40),
        ];

        for (desc, header_size, header_bytes) in cases {
            let mut bytes = fields(header_size);
            bytes.resize(44 + header_bytes, 0);
            let mut size = crate::parser::Size::from(8 + bytes.len() as u32);
            size.consume(8);
            bytes.extend([0xEE; 64]);

            let mut buf = bytes.as_slice();
            let pen = EMR_EXTCREATEPEN::parse(
                &mut buf,
                crate::parser::RecordType::EMR_EXTCREATEPEN,
                size,
            )
            .unwrap_or_else(|err| panic!("{desc}: {err}"));

            assert!(pen.bmi_src.is_none(), "{desc}");
            assert!(pen.bits_src.is_none(), "{desc}");
            assert_eq!(buf, [0xEE; 64], "{desc}");
        }
    }
}
