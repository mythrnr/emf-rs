//! Implementation of the definitions in Section 2.3.1 of the EMF
//! specifications.

mod alpha_blend;
mod bit_blt;
mod mask_blt;
mod plg_blt;
mod set_dibits_to_device;
mod stretch_blt;
mod stretch_dibits;
mod transparent_blt;

pub use self::{
    alpha_blend::*, bit_blt::*, mask_blt::*, plg_blt::*,
    set_dibits_to_device::*, stretch_blt::*, stretch_dibits::*,
    transparent_blt::*,
};

/// Parses a raster operation by the index in its third byte, which is all that
/// GDI looks at. The two bytes below hold a code that follows from the index,
/// and the one above holds flags that decide how a window is copied, not how
/// the pixels are combined.
fn parse_raster_operation<R: crate::Read>(
    buf: &mut R,
) -> Result<
    (wmf_core::parser::TernaryRasterOperation, usize),
    crate::parser::ParseError,
> {
    use strum::IntoEnumIterator;

    let index_of = |value: u32| value.to_le_bytes()[2];
    let mut consumed_bytes: usize = 0;
    let value: u32 =
        crate::parser::records::read_field(buf, &mut consumed_bytes)?;
    let operation = wmf_core::parser::TernaryRasterOperation::iter()
        .find(|operation| index_of(*operation as u32) == index_of(value))
        .ok_or_else(|| crate::parser::ParseError::UnexpectedEnumValue {
            cause: format!(
                "unexpected value as TernaryRasterOperation: {value:#010X}",
            )
            .into(),
        })?;

    Ok((operation, consumed_bytes))
}

/// Reads the field that tells how to interpret the colors of a bitmap, or
/// returns `None` for a value that is not part of the enumeration.
fn read_color_usage<R: crate::Read>(
    buf: &mut R,
    size: &mut crate::parser::Size,
) -> Result<Option<crate::parser::DIBColors>, crate::parser::ParseError> {
    let value: u32 = crate::parser::records::read_field(buf, size)?;

    Ok(crate::parser::DIBColors::from_repr(value))
}

/// Rejects the lengths of parts of bitmaps, given by the names of their
/// fields, that no record can hold.
fn check_bitmap_lengths(
    lengths: &[(&'static str, u32)],
) -> Result<(), crate::parser::ParseError> {
    lengths.iter().try_for_each(|(field, len)| {
        crate::parser::ParseError::expect_le(
            field,
            *len,
            crate::parser::MAX_RECORD_BYTES,
        )
    })
}

/// Reads the header with the colors and the pixels of a bitmap, each of which
/// is given by its offset from the start of the record and its length. Returns
/// them behind the usage of the colors that the record holds.
///
/// GDI creates no bitmap without a known `usage`. Such a bitmap counts as
/// left out, and its data is empty. The record then holds `DIB_RGB_COLORS`,
/// which stands for nothing without a bitmap.
fn read_optional_bitmap<R: crate::Read>(
    buf: &mut R,
    size: &mut crate::parser::Size,
    usage: Option<crate::parser::DIBColors>,
    (off_bmi, cb_bmi): (u32, u32),
    (off_bits, cb_bits): (u32, u32),
) -> Result<
    (
        crate::parser::DIBColors,
        crate::imports::Vec<u8>,
        crate::imports::Vec<u8>,
    ),
    crate::parser::ParseError,
> {
    let Some(usage) = usage else {
        return Ok((crate::parser::DIBColors::DIB_RGB_COLORS, vec![], vec![]));
    };

    let bmi = read_optional_bytes(buf, size, off_bmi, cb_bmi)?;
    let bits = read_optional_bytes(buf, size, off_bits, cb_bits)?;

    Ok((usage, bmi, bits))
}

/// Reads `len` bytes at `offset` from the start of the record, and skips the
/// undefined space ahead of them. The data is left out, and empty, when one
/// of the two fields is zero.
fn read_optional_bytes<R: crate::Read>(
    buf: &mut R,
    size: &mut crate::parser::Size,
    offset: u32,
    len: u32,
) -> Result<crate::imports::Vec<u8>, crate::parser::ParseError> {
    if offset == 0 || len == 0 {
        return Ok(vec![]);
    }

    let undefined_space = size.checked_offset(offset)?;
    crate::parser::records::discard_bytes_field(buf, size, undefined_space)?;

    crate::parser::records::read_bytes_field(buf, size, len as usize)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{DIBColors, RecordType};

    const SRCCOPY: u32 = 0x00CC_0020;

    /// Parses a record with `data` behind its fields, which take up `len`
    /// bytes. All of them are zero, except for those that are given by their
    /// offsets from the start of the record.
    macro_rules! parse {
        ($record:ident, $len:expr, $fields:expr, $data:expr) => {{
            let mut bytes = vec![0; $len];
            for (offset, value) in $fields {
                bytes[offset..][..4].copy_from_slice(&u32::to_le_bytes(value));
            }
            bytes.extend($data);

            let mut size = crate::parser::Size::from(bytes.len() as u32);
            size.consume(8);

            $record::parse(&mut &bytes[8..], RecordType::$record, size)
        }};
    }

    #[test]
    fn a_bitmap_with_an_unknown_usage_is_left_out() {
        // (UsageSrc, cbBmiSrc, UsageSrc in the parsed record, header, pixels)
        let cases = [
            (0, 3, DIBColors::DIB_RGB_COLORS, &[1, 2, 3][..], &[4, 5][..]),
            (1, 3, DIBColors::DIB_PAL_COLORS, &[1, 2, 3], &[4, 5]),
            (2, 3, DIBColors::DIB_PAL_INDICES, &[1, 2, 3], &[4, 5]),
            (3, 3, DIBColors::DIB_RGB_COLORS, &[], &[]),
            // It does not matter then that the header exceeds the record.
            (3, 4096, DIBColors::DIB_RGB_COLORS, &[], &[]),
        ];

        // The length of the fields, and the offsets of UsageSrc, offBmiSrc
        // and the raster operation, which has to be a known one.
        macro_rules! check {
            ($record:ident, $len:expr, $usage:expr, $bmi:expr, $rop:expr) => {
                for (usage, cb_bmi, expected_usage, bmi, bits) in cases {
                    let record = parse!(
                        $record,
                        $len,
                        [
                            ($usage, usage),
                            ($bmi, $len),
                            ($bmi + 4, cb_bmi),
                            ($bmi + 8, $len + 3),
                            ($bmi + 12, 2),
                            ($rop, SRCCOPY),
                        ],
                        [1, 2, 3, 4, 5]
                    )
                    .unwrap();

                    assert_eq!(
                        (record.usage_src, &*record.bmi_src, &*record.bits_src),
                        (expected_usage, bmi, bits),
                        "{}, UsageSrc {usage}",
                        stringify!($record),
                    );
                }
            };
        }

        // Those without a raster operation have another field there.
        check!(EMR_ALPHABLEND, 108, 80, 84, 40);
        check!(EMR_BITBLT, 100, 80, 84, 40);
        check!(EMR_SETDIBITSTODEVICE, 76, 64, 48, 40);
        check!(EMR_STRETCHBLT, 108, 80, 84, 40);
        check!(EMR_STRETCHDIBITS, 80, 64, 48, 68);
        check!(EMR_TRANSPARENTBLT, 108, 80, 84, 40);
    }

    #[test]
    fn a_bitmap_and_its_mask_are_left_out_on_their_own() {
        let no_bitmap = (DIBColors::DIB_RGB_COLORS, &[][..], &[][..]);
        let source = (DIBColors::DIB_PAL_COLORS, &[1, 2][..], &[3][..]);
        let mask = (DIBColors::DIB_PAL_INDICES, &[4, 5][..], &[6][..]);

        // (UsageSrc, UsageMask, bitmap, mask)
        let cases = [
            (1, 2, source, mask),
            (1, 3, source, no_bitmap),
            (3, 2, no_bitmap, mask),
            (3, 3, no_bitmap, no_bitmap),
        ];

        // The length of the fields, and the offsets of UsageSrc and
        // UsageMask, which the locations of the data follow.
        macro_rules! check {
            ($record:ident, $len:expr, $usage_src:expr, $usage_mask:expr) => {
                for (usage_src, usage_mask, source, mask) in cases {
                    let record = parse!(
                        $record,
                        $len,
                        [
                            ($usage_src, usage_src),
                            ($usage_src + 4, $len),
                            ($usage_src + 8, 2),
                            ($usage_src + 12, $len + 2),
                            ($usage_src + 16, 1),
                            ($usage_mask, usage_mask),
                            ($usage_mask + 4, $len + 3),
                            ($usage_mask + 8, 2),
                            ($usage_mask + 12, $len + 5),
                            ($usage_mask + 16, 1),
                        ],
                        [1, 2, 3, 4, 5, 6]
                    )
                    .unwrap();
                    let desc = stringify!($record);

                    assert_eq!(
                        (record.usage_src, &*record.bmi_src, &*record.bits_src),
                        source,
                        "bitmap of {desc}, {usage_src} and {usage_mask}",
                    );
                    assert_eq!(
                        (
                            record.usage_mask,
                            &*record.bmi_mask,
                            &*record.bits_mask,
                        ),
                        mask,
                        "mask of {desc}, {usage_src} and {usage_mask}",
                    );
                }
            };
        }

        check!(EMR_MASKBLT, 128, 80, 108);
        check!(EMR_PLGBLT, 140, 92, 120);
    }

    #[test]
    fn a_misplaced_bitmap_is_rejected() {
        // (position in the location of the bitmap, value there, whether the
        // bitmap lies within the data)
        let cases = [
            (4, 3, true),
            (0, 8, false),     // offBmi within the fields
            (4, 4096, false),  // cbBmi beyond the data
            (8, 8, false),     // offBits within the fields
            (12, 4096, false), // cbBits beyond the data
        ];

        // The length of the fields, and the offsets of the location, which
        // starts with offBmi, and of the raster operation.
        macro_rules! check {
            ($record:ident, $len:expr, $bmi:expr, $rop:expr) => {
                for (position, value, is_valid) in cases {
                    let result = parse!(
                        $record,
                        $len,
                        [
                            ($bmi, $len),
                            ($bmi + 4, 3),
                            ($bmi + 8, $len + 3),
                            ($bmi + 12, 2),
                            ($rop, SRCCOPY),
                            ($bmi + position, value),
                        ],
                        [1, 2, 3, 4, 5]
                    );

                    assert_eq!(
                        result.is_ok(),
                        is_valid,
                        "{}, {value} at {}: {result:?}",
                        stringify!($record),
                        $bmi + position,
                    );
                }
            };
        }

        check!(EMR_ALPHABLEND, 108, 84, 40);
        check!(EMR_BITBLT, 100, 84, 40);
        check!(EMR_MASKBLT, 128, 84, 40);
        check!(EMR_MASKBLT, 128, 112, 40); // The mask
        check!(EMR_PLGBLT, 140, 96, 40);
        check!(EMR_PLGBLT, 140, 124, 40); // The mask
        check!(EMR_SETDIBITSTODEVICE, 76, 48, 40);
        check!(EMR_STRETCHBLT, 108, 84, 40);
        check!(EMR_STRETCHDIBITS, 80, 48, 68);
        check!(EMR_TRANSPARENTBLT, 108, 84, 40);
    }

    #[test]
    fn a_bitmap_beyond_the_limit_of_a_record_is_rejected() {
        const MAX: u32 = crate::parser::MAX_RECORD_BYTES;

        // (position in the location of the bitmap, value there, whether the
        // record is accepted)
        let cases = [
            (4, MAX, true),
            (4, MAX + 1, false), // cbBmi
            (12, MAX, true),
            (12, MAX + 1, false), // cbBits
        ];

        // The length of the fields, and the offsets of the usage, of the
        // location, which starts with offBmi, and of the raster operation.
        // The usage is unknown, so that only the limit rejects the bitmap.
        macro_rules! check {
            ($record:ident, $len:expr, $usage:expr, $bmi:expr, $rop:expr) => {
                for (position, value, is_valid) in cases {
                    let result = parse!(
                        $record,
                        $len,
                        [
                            ($usage, 3),
                            ($rop, SRCCOPY),
                            ($bmi + position, value),
                        ],
                        [0; 0]
                    );

                    assert_eq!(
                        result.is_ok(),
                        is_valid,
                        "{}, {value} at {}: {result:?}",
                        stringify!($record),
                        $bmi + position,
                    );
                }
            };
        }

        check!(EMR_ALPHABLEND, 108, 80, 84, 40);
        check!(EMR_BITBLT, 100, 80, 84, 40);
        check!(EMR_MASKBLT, 128, 80, 84, 40);
        check!(EMR_MASKBLT, 128, 108, 112, 40); // The mask
        check!(EMR_PLGBLT, 140, 92, 96, 40);
        check!(EMR_PLGBLT, 140, 120, 124, 40); // The mask
        check!(EMR_SETDIBITSTODEVICE, 76, 64, 48, 40);
        check!(EMR_STRETCHBLT, 108, 80, 84, 40);
        check!(EMR_STRETCHDIBITS, 80, 64, 48, 68);
        check!(EMR_TRANSPARENTBLT, 108, 80, 84, 40);
    }
}
