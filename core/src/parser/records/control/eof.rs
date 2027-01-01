use crate::imports::*;

/// The EMR_EOF record contains arbitrary private data.
#[derive(Clone, Debug)]
pub struct EMR_EOF {
    /// Type (4 bytes): An unsigned integer that identifies this record type as
    /// EMR_EOF. This value is 0x0000000E.
    pub record_type: crate::parser::RecordType,
    /// Size (4 bytes): An unsigned integer that specifies the size in bytes of
    /// this record in the metafile. This value MUST be a multiple of 4 bytes.
    pub size: crate::parser::Size,
    /// nPalEntries (4 bytes): An unsigned integer that specifies the number of
    /// palette entries.
    pub n_pal_entries: u32,
    /// offPalEntries (4 bytes): An unsigned integer that specifies the offset
    /// to the palette entries from the start of this record.
    pub off_pal_entries: u32,
    /// PaletteBuffer (variable, optional): An array of bytes that contains
    /// palette data, which is not required to be contiguous with the
    /// fixed-length portion of the EMR_EOF record. Thus, fields in this buffer
    /// that are labeled "UndefinedSpace" are optional and MUST be ignored.
    ///
    /// PaletteEntries (variable): An array of LogPaletteEntry objects that
    /// specifies the palette data.
    pub palette_buffer: Vec<crate::parser::LogPaletteEntry>,
    /// SizeLast (4 bytes): An unsigned integer that MUST be the same as Size
    /// and MUST be the last field of the record and hence the metafile.
    /// LogPaletteEntry objects, if they exist, MUST precede this field.
    pub size_last: u32,
}

impl EMR_EOF {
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
            bounded_vec, check_total_points, consume_remaining_bytes,
            discard_bytes_field, read_field, read_with,
        };

        crate::parser::ParseError::expect_eq(
            "record_type",
            record_type as u32,
            crate::parser::RecordType::EMR_EOF as u32,
        )?;

        let n_pal_entries: u32 = read_field(buf, &mut size)?;
        let off_pal_entries: u32 = read_field(buf, &mut size)?;

        // `n_pal_entries` is unbounded in the spec; cap it before
        // driving the read loop.
        check_total_points(n_pal_entries)?;

        let palette_buffer = if off_pal_entries > 0 {
            let undef_offset = size.checked_offset(off_pal_entries)?;
            discard_bytes_field(buf, &mut size, undef_offset)?;

            let palette_buffer = {
                let mut entries = bounded_vec(n_pal_entries as usize);

                for _ in 0..n_pal_entries {
                    entries.push(read_with(
                        buf,
                        &mut size,
                        crate::parser::LogPaletteEntry::parse,
                    )?);
                }

                entries
            };

            // SizeLast occupies the last 4 bytes of the record.
            let trailing =
                size.remaining_bytes().checked_sub(4).ok_or_else(|| {
                    crate::parser::ParseError::UnexpectedPattern {
                        cause: "EMR_EOF has no room for SizeLast after the \
                                palette"
                            .into(),
                    }
                })?;
            discard_bytes_field(buf, &mut size, trailing)?;

            palette_buffer
        } else {
            vec![]
        };

        // Some producers omit SizeLast when the EOF record has no palette and
        // emit a 16-byte record. Treat the declared record size as SizeLast in
        // that narrow case so otherwise usable metafiles can still be played.
        let size_last = if size.remaining_bytes() == 0
            && n_pal_entries == 0
            && off_pal_entries == 0
        {
            warn!(
                "EMR_EOF SizeLast is missing; using the declared record size"
            );
            u32::from(size)
        } else {
            read_field(buf, &mut size)?
        };

        // if size.byte_count() as u32 != size_last {
        //     warn!(
        //         size = %size.byte_count(),
        //         %size_last,
        //         "size and size_last must be same value",
        //     );
        // }

        consume_remaining_bytes(buf, size.remaining_bytes())?;

        Ok(Self {
            record_type,
            size,
            n_pal_entries,
            off_pal_entries,
            palette_buffer,
            size_last,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_last_is_read_from_the_end_of_the_record() {
        let mut data = vec![];
        for value in [
            1_u32,       // nPalEntries
            16,          // offPalEntries
            0x0011_2233, // one LogPaletteEntry
            0xEEEE_EEEE, // undefined space
            28,          // SizeLast
        ] {
            data.extend(value.to_le_bytes());
        }

        let mut size = crate::parser::Size::from(28);
        size.consume(8);
        let mut reader = data.as_slice();
        let record = EMR_EOF::parse(
            &mut reader,
            crate::parser::RecordType::EMR_EOF,
            size,
        )
        .unwrap();

        assert_eq!(record.palette_buffer.len(), 1);
        assert_eq!(record.size_last, 28);
        assert!(reader.is_empty());
    }
}
