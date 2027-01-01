//! Implementation of the definitions in Section 2.3 of the EMF specifications.

mod bitmap;
mod clipping;
mod comment;
mod control;
mod drawing;
mod escape;
mod object_creation;
mod object_manipulation;
mod open_gl;
mod path_bracket;
mod state;
mod transform;

pub use self::{
    bitmap::*, clipping::*, comment::*, control::*, drawing::*, escape::*,
    object_creation::*, object_manipulation::*, open_gl::*, path_bracket::*,
    state::*, transform::*,
};

/// Upper bound on the total number of points per drawing record.
///
/// Derived from `MAX_RECORD_BYTES` divided by the smallest plausible
/// per-point size (`sizeof(PointS) = 4`). At 16 Mi points the bound is
/// far above any realistic figure (a 50,000-vertex map outline is
/// typical even for atlases) yet still rejects crafted inputs that
/// would drive the read loops into hundreds of megabytes.
pub(crate) const MAX_TOTAL_POINTS: u32 = 16 * 1024 * 1024;

/// Guards a record's reported total point count against
/// `MAX_TOTAL_POINTS`. Call immediately after reading the `count`
/// field, before iterating the points array.
pub(crate) fn check_total_points(
    count: u32,
) -> Result<(), crate::parser::ParseError> {
    crate::parser::ParseError::expect_le(
        "total point count",
        count,
        MAX_TOTAL_POINTS,
    )
}

/// Validates that the sum of `polygon_point_count` does not overflow
/// `u32` and does not exceed the declared total `count`. Without this
/// guard, a crafted multi-polygon record could declare per-polygon
/// counts whose sum overflows or wraps `count`, steering the
/// points-array allocation toward an oversized state.
pub(crate) fn check_polygon_point_count_sum(
    polygon_point_count: &[u32],
    count: u32,
) -> Result<(), crate::parser::ParseError> {
    let mut sum: u32 = 0;
    for entry in polygon_point_count {
        sum = sum.checked_add(*entry).ok_or_else(|| {
            crate::parser::ParseError::UnexpectedPattern {
                cause: alloc::format!(
                    "polygon_point_count sum overflow at entry {entry:#010X}",
                )
                .into(),
            }
        })?;
    }
    crate::parser::ParseError::expect_le("polygon_point_count sum", sum, count)
}

/// Rejects a record that is shorter than its fields, which take up `len`
/// bytes. GDI does not look at what follows the fields of a longer one.
pub(crate) fn check_fixed_size(
    size: &crate::parser::Size,
    len: u32,
) -> Result<(), crate::parser::ParseError> {
    let byte_count = size.byte_count() as u32;

    crate::parser::ParseError::expect_eq("size field", byte_count.min(len), len)
}

/// Creates the vector for `count` elements that are about to be read.
///
/// `count` comes from the file, and an element can take far more memory
/// than its encoded form, so the capacity reserved up front is limited
/// to `MAX_UNVERIFIED_ALLOCATION` bytes. A longer array grows as its
/// elements are pushed, which requires the file to contain them.
pub(crate) fn bounded_vec<T>(count: usize) -> crate::imports::Vec<T> {
    let max_elements = crate::parser::MAX_UNVERIFIED_ALLOCATION
        / core::mem::size_of::<T>().max(1);

    crate::imports::Vec::with_capacity(count.min(max_elements))
}

/// Read a fixed-width little-endian integer field, advance the `tracker`
/// by the number of bytes consumed, and return the value.
///
/// Collapses the recurring three-step pattern in record parsers
/// (call `read_<ty>_from_le_bytes`, capture both value and byte count,
/// then advance the byte counter) so the byte-count bookkeeping cannot
/// drift from the actual read. The tracker can be either a `Size`
/// (record parsers) or a plain `usize` counter (object parsers).
/// The output type is selected via type inference from the binding,
/// e.g. `let v: u32 = read_field(...)?;`.
#[inline]
pub(crate) fn read_field<R, T>(
    buf: &mut R,
    tracker: &mut impl crate::parser::ConsumeTracker,
) -> Result<T, crate::parser::ParseError>
where
    R: crate::Read,
    T: crate::parser::ReadLeField,
{
    let (v, c) = T::read_le(buf)?;
    tracker.track(c);
    Ok(v)
}

/// Run a composite parser that returns `(value, consumed_bytes)` and
/// advance the `tracker` accordingly. Used for sub-object parsers
/// (e.g. `RectL::parse`, `RecordType::parse`) that already follow the
/// `(T, usize)` convention but cannot satisfy the `ReadLeField` bound.
#[inline]
pub(crate) fn read_with<R, T, F, E>(
    buf: &mut R,
    tracker: &mut impl crate::parser::ConsumeTracker,
    parser: F,
) -> Result<T, crate::parser::ParseError>
where
    R: crate::Read,
    F: FnOnce(&mut R) -> Result<(T, usize), E>,
    crate::parser::ParseError: From<E>,
{
    let (v, c) = parser(buf)?;
    tracker.track(c);
    Ok(v)
}

/// Read a field of 4 bytes whose enumeration takes up 2 bytes in [MS-WMF],
/// and advance the `tracker`. `name` is the one of the enumeration, and
/// `from_repr` looks up the value.
pub(crate) fn read_wide_enum<R, T>(
    buf: &mut R,
    tracker: &mut impl crate::parser::ConsumeTracker,
    name: &str,
    from_repr: fn(u16) -> Option<T>,
) -> Result<T, crate::parser::ParseError>
where
    R: crate::Read,
{
    let value: u32 = read_field(buf, tracker)?;

    u16::try_from(value).ok().and_then(from_repr).ok_or_else(|| {
        crate::parser::ParseError::UnexpectedEnumValue {
            cause: alloc::format!("unexpected value as {name}: {value:#010X}")
                .into(),
        }
    })
}

/// Read a fixed-size byte array `[u8; N]` directly and advance the
/// `tracker`. The compile-time `N` removes the runtime length check
/// that `Vec::try_into::<[u8; N]>()` would otherwise need, eliminating
/// the `.expect("should be N bytes")` panic site for fixed-length
/// fields (e.g. `dwLayerMask`, `Reserved`, ...). The byte array lives
/// on the stack, so this avoids the intermediate `Vec` allocation that
/// `read_bytes_field` performs.
#[inline]
pub(in crate::parser) fn read_array_field<R, const N: usize>(
    buf: &mut R,
    tracker: &mut impl crate::parser::ConsumeTracker,
) -> Result<[u8; N], crate::parser::ParseError>
where
    R: crate::Read,
{
    let (bytes, c) = crate::parser::read::<R, N>(buf)?;
    tracker.track(c);
    Ok(bytes)
}

/// Read a variable-length byte buffer of `len` bytes and advance the
/// `tracker` accordingly.
#[inline]
pub(in crate::parser) fn read_bytes_field<R>(
    buf: &mut R,
    tracker: &mut impl crate::parser::ConsumeTracker,
    len: usize,
) -> Result<crate::imports::Vec<u8>, crate::parser::ParseError>
where
    R: crate::Read,
{
    let (v, c) = crate::parser::read_variable(buf, len)?;
    tracker.track(c);
    Ok(v)
}

/// Drains exactly `len` bytes from `buf` without materializing them as
/// a `Vec<u8>`, advancing the `tracker` once the read succeeds.
///
/// Mirrors `read_bytes_field` for call sites that only need to skip
/// over a region (e.g. the `UndefinedSpace` ahead of `BmiSrc` /
/// `BitsSrc` in bitmap records). The buffer of discarded bytes lives
/// on the stack as a fixed 4 KiB chunk, so a malformed record reporting
/// a multi-MiB offset cannot drive an allocation just to throw the
/// result away.
#[inline]
pub(in crate::parser) fn discard_bytes_field<R, T>(
    buf: &mut R,
    tracker: &mut T,
    len: usize,
) -> Result<(), crate::parser::ParseError>
where
    R: crate::Read,
    T: crate::parser::ConsumeTracker,
{
    if len == 0 {
        return Ok(());
    }

    discard_bytes(buf, len)?;
    tracker.track(len);
    Ok(())
}

/// Reads the DIB that a record locates by offsets from its start: the
/// BmiSrc header at `off_bmi` and `cb_bits` bytes of BitsSrc at
/// `off_bits`, each of which can follow undefined space.
///
/// Returns the header, what follows it as far as it can be a color table,
/// and the pixels.
pub(crate) fn read_dib<R: crate::Read>(
    buf: &mut R,
    size: &mut crate::parser::Size,
    off_bmi: u32,
    off_bits: u32,
    cb_bits: u32,
) -> Result<
    (
        wmf_core::parser::BitmapInfoHeader,
        crate::imports::Vec<u8>,
        crate::imports::Vec<u8>,
    ),
    crate::parser::ParseError,
> {
    // 256 colors of 4 bytes each, which is the largest table that pixels
    // can refer to.
    const MAX_COLOR_TABLE_BYTES: usize = 1024;

    let undef_space_bmi = size.checked_offset(off_bmi)?;
    discard_bytes_field(buf, size, undef_space_bmi)?;
    let bmi_src =
        read_with(buf, size, wmf_core::parser::BitmapInfoHeader::parse)?;

    let color_table_bytes =
        size.checked_offset(off_bits)?.min(MAX_COLOR_TABLE_BYTES);
    let color_table = read_bytes_field(buf, size, color_table_bytes)?;

    let undef_space_bits = size.checked_offset(off_bits)?;
    discard_bytes_field(buf, size, undef_space_bits)?;
    let bits_src = read_bytes_field(buf, size, cb_bits as usize)?;

    Ok((bmi_src, color_table, bits_src))
}

/// Reads the colors of a pattern brush from the color table that
/// `read_dib` returned.
///
/// A table that is cut short does not make the record invalid: other
/// records can still be drawn, and a monochrome brush does without it.
pub(crate) fn parse_brush_colors(
    color_table: &[u8],
    usage: crate::parser::DIBColors,
    bmi_src: &wmf_core::parser::BitmapInfoHeader,
) -> wmf_core::parser::Colors {
    wmf_core::parser::Colors::parse(
        &mut &color_table[..],
        usage.into(),
        bmi_src,
    )
    .map_or(wmf_core::parser::Colors::Null, |(colors, _)| colors)
}

/// Reads cbName, cbData and the Data field, which holds the name of a
/// color profile and its content back to back.
///
/// The sum of the two lengths saturates because it can exceed a 32-bit
/// `usize`.
pub(crate) fn read_color_profile<R: crate::Read>(
    buf: &mut R,
    size: &mut crate::parser::Size,
) -> Result<(u32, u32, crate::imports::Vec<u8>), crate::parser::ParseError> {
    let cb_name: u32 = read_field(buf, size)?;
    let cb_data: u32 = read_field(buf, size)?;
    let data = read_bytes_field(
        buf,
        size,
        (cb_name as usize).saturating_add(cb_data as usize),
    )?;

    Ok((cb_name, cb_data, data))
}

/// Reads the RgnData field, which takes `rgn_data_size` bytes.
///
/// It holds one region, or none when it is empty. GDI creates no region from
/// a header whose size is too small, but plays the record without one.
pub(crate) fn read_region_data<R: crate::Read>(
    buf: &mut R,
    size: &mut crate::parser::Size,
    rgn_data_size: u32,
) -> Result<
    crate::imports::Vec<crate::parser::RegionData>,
    crate::parser::ParseError,
> {
    crate::parser::ParseError::expect_le(
        "rgn_data_size",
        rgn_data_size,
        crate::parser::MAX_RECORD_BYTES,
    )?;

    let bytes = read_bytes_field(buf, size, rgn_data_size as usize)?;

    if bytes.is_empty() {
        return Ok(vec![]);
    }

    match crate::parser::RegionData::parse(&mut &bytes[..]) {
        Ok((region, _)) => Ok(vec![region]),
        Err(crate::parser::ParseError::MismatchedField { .. }) => Ok(vec![]),
        Err(err) => Err(err),
    }
}

pub(crate) fn consume_remaining_bytes<R: crate::Read>(
    buf: &mut R,
    remaining_bytes: usize,
) -> Result<(), crate::parser::ParseError> {
    discard_bytes(buf, remaining_bytes)
}

/// Reads and discards `len` bytes from `buf` using a fixed 4 KiB
/// stack chunk. Shared by `consume_remaining_bytes` and
/// `discard_bytes_field`; allocating a single `Vec<u8>` of `len`
/// would let a malformed record drive a multi-megabyte allocation
/// just to throw the data away.
fn discard_bytes<R: crate::Read>(
    buf: &mut R,
    len: usize,
) -> Result<(), crate::parser::ParseError> {
    if len == 0 {
        return Ok(());
    }

    let mut discarded = 0;
    let mut chunk = [0_u8; 4096];

    while discarded < len {
        let to_read = core::cmp::min(len - discarded, chunk.len());
        crate::parser::read_exact(buf, &mut chunk[..to_read])?;
        discarded += to_read;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use alloc::string::ToString;

    use super::*;

    #[test]
    fn check_total_points_accepts_at_max() {
        assert!(check_total_points(MAX_TOTAL_POINTS).is_ok());
    }

    #[test]
    fn check_total_points_rejects_over_max() {
        let err = check_total_points(MAX_TOTAL_POINTS + 1).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("total point count"), "msg = {msg}");
    }

    #[test]
    fn check_fixed_size_rejects_a_shorter_record() {
        for (byte_count, is_accepted) in [(11, false), (12, true), (13, true)] {
            let size = crate::parser::Size::from(byte_count);

            assert_eq!(
                check_fixed_size(&size, 12).is_ok(),
                is_accepted,
                "{byte_count}",
            );
        }
    }

    #[test]
    fn bounded_vec_limits_the_reserved_bytes() {
        const LIMIT: usize = crate::parser::MAX_UNVERIFIED_ALLOCATION;

        assert_eq!(bounded_vec::<u32>(0).capacity(), 0);
        assert_eq!(bounded_vec::<u32>(3).capacity(), 3);
        assert_eq!(bounded_vec::<u32>(LIMIT).capacity(), LIMIT / 4);
        assert_eq!(bounded_vec::<[u8; 96]>(usize::MAX).capacity(), LIMIT / 96);
    }

    /// Encodes the fields that follow Type and Size.
    fn payload(fields: &[u32]) -> crate::imports::Vec<u8> {
        fields.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    /// The `Size` that a record parser receives for `payload`, with the
    /// Type and Size fields already consumed.
    fn record_size(payload: &[u8]) -> crate::parser::Size {
        let mut size = crate::parser::Size::from(
            u32::try_from(8 + payload.len()).unwrap(),
        );
        size.consume(8);
        size
    }

    #[test]
    fn color_profile_records_read_the_name_and_the_profile() {
        // cbName = 2 and cbData = 3, followed by 3 bytes of padding.
        let tail = [1, 2, 3, 4, 5, 0, 0, 0];

        let mut body = payload(&[0, 2, 3]);
        body.extend_from_slice(&tail);
        let mut reader = body.as_slice();
        let record = EMR_SETICMPROFILEA::parse(
            &mut reader,
            crate::parser::RecordType::EMR_SETICMPROFILEA,
            record_size(&body),
        )
        .unwrap();
        assert_eq!((record.cb_name, record.cb_data), (2, 3));
        assert_eq!(record.data, [1, 2, 3, 4, 5]);
        assert!(reader.is_empty());

        let mut reader = body.as_slice();
        let record = EMR_SETICMPROFILEW::parse(
            &mut reader,
            crate::parser::RecordType::EMR_SETICMPROFILEW,
            record_size(&body),
        )
        .unwrap();
        assert_eq!((record.cb_name, record.cb_data), (2, 3));
        assert_eq!(record.data, [1, 2, 3, 4, 5]);
        assert!(reader.is_empty());

        let mut body = payload(&[1, 0, 2, 3]);
        body.extend_from_slice(&tail);
        let mut reader = body.as_slice();
        let record = EMR_COLORMATCHTOTARGETW::parse(
            &mut reader,
            crate::parser::RecordType::EMR_COLORMATCHTOTARGETW,
            record_size(&body),
        )
        .unwrap();
        assert_eq!((record.cb_name, record.cb_data), (2, 3));
        assert_eq!(record.data, [1, 2, 3, 4, 5]);
        assert!(reader.is_empty());
    }

    #[test]
    fn region_records_read_the_region_by_its_size_in_bytes() {
        use crate::parser::{ParseError, RecordType};

        type Regions = crate::imports::Vec<crate::parser::RegionData>;
        type Parser =
            fn(&mut &[u8], crate::parser::Size) -> Result<Regions, ParseError>;
        type Record<'a> = (&'a str, &'a [u32], &'a [u32], Parser);
        type Case<'a> = (&'a str, u32, &'a [u32], Option<&'a [&'a [i32]]>);

        // (record, fields before and after RgnDataSize, parser)
        let records: [Record; 5] = [
            ("fill", &[0, 0, 9, 9], &[1], |buf, size| {
                EMR_FILLRGN::parse(buf, RecordType::EMR_FILLRGN, size)
                    .map(|v| v.rgn_data)
            }),
            ("frame", &[0, 0, 9, 9], &[1, 2, 3], |buf, size| {
                EMR_FRAMERGN::parse(buf, RecordType::EMR_FRAMERGN, size)
                    .map(|v| v.rgn_data)
            }),
            ("invert", &[0, 0, 9, 9], &[], |buf, size| {
                EMR_INVERTRGN::parse(buf, RecordType::EMR_INVERTRGN, size)
                    .map(|v| v.rgn_data)
            }),
            ("paint", &[0, 0, 9, 9], &[], |buf, size| {
                EMR_PAINTRGN::parse(buf, RecordType::EMR_PAINTRGN, size)
                    .map(|v| v.rgn_data)
            }),
            ("select", &[], &[5], |buf, size| {
                EMR_EXTSELECTCLIPRGN::parse(
                    buf,
                    RecordType::EMR_EXTSELECTCLIPRGN,
                    size,
                )
                .map(|v| v.rgn_data)
            }),
        ];

        let header = |count: u32| [32, 1, count, 16 * count, 0, 0, 9, 9];
        let one = [&header(1)[..], &[1, 2, 3, 4]].concat();
        let two = [&header(2)[..], &[1, 2, 3, 4, 5, 6, 7, 8]].concat();
        let padded = [&one[..], &[0]].concat();
        let max = crate::parser::MAX_RECORD_BYTES;

        // (description, RgnDataSize, RgnData, left edges of the rectangles
        // of each region or None for an error)
        let cases: [Case; 8] = [
            ("no region", 0, &[], Some(&[])),
            ("no rectangle", 32, &header(0), Some(&[&[]])),
            ("one rectangle", 48, &one, Some(&[&[1]])),
            ("two rectangles", 64, &two, Some(&[&[1, 5]])),
            ("trailing bytes", 48, &padded, Some(&[&[1]])),
            ("size cuts the rectangle off", 40, &one, None),
            ("size exceeds the data", 64, &one, None),
            ("size exceeds the limit", max + 1, &one, None),
        ];

        for (record, before, after, parse) in records {
            for (desc, rgn_data_size, region, expected) in cases {
                let body = payload(
                    &[before, &[rgn_data_size], after, region].concat(),
                );
                let mut reader = body.as_slice();
                let result = parse(&mut reader, record_size(&body));

                let Some(expected) = expected else {
                    assert!(result.is_err(), "{record}, {desc}");
                    continue;
                };
                let lefts: crate::imports::Vec<crate::imports::Vec<i32>> =
                    result
                        .unwrap_or_else(|err| panic!("{record}, {desc}: {err}"))
                        .iter()
                        .map(|v| v.data.iter().map(|r| r.left).collect())
                        .collect();

                assert_eq!(lefts, expected, "{record}, {desc}");
                assert!(reader.is_empty(), "{record}, {desc}");
            }
        }
    }

    #[test]
    fn dib_records_skip_the_undefined_space_before_each_part() {
        use crate::parser::ParseError;

        const SRCCOPY: u32 = 0x00CC_0020;

        type Dib = Option<(usize, crate::imports::Vec<u8>)>;
        type Parser = fn([u32; 3]) -> Result<Dib, ParseError>;

        // Appends a gap of 4 bytes, a 40-byte BitmapInfoHeader (7 x 1
        // pixels, 1 bit each), another gap of 4 bytes, 3 bytes of
        // BitsSrc and 1 byte of padding.
        fn append_dib(body: &mut crate::imports::Vec<u8>) {
            body.extend_from_slice(&[0xEE; 4]);
            body.extend(payload(&[40, 7, 1, 1 | (1 << 16), 0, 0, 0, 0, 0, 0]));
            body.extend_from_slice(&[0xEE; 4]);
            body.extend_from_slice(&[1, 2, 3, 0]);
        }

        fn mono_brush(offsets: [u32; 3]) -> Result<Dib, ParseError> {
            let [off_bmi, cb_bmi, off_bits] = offsets;
            let mut body = payload(&[1, 0, off_bmi, cb_bmi, off_bits, 3]);
            append_dib(&mut body);
            let mut reader = body.as_slice();
            let record = EMR_CREATEMONOBRUSH::parse(
                &mut reader,
                crate::parser::RecordType::EMR_CREATEMONOBRUSH,
                record_size(&body),
            )?;
            assert!(reader.is_empty());

            Ok(Some((record.bmi_src.width(), record.bits_src)))
        }

        fn pattern_brush(offsets: [u32; 3]) -> Result<Dib, ParseError> {
            let [off_bmi, cb_bmi, off_bits] = offsets;
            let mut body = payload(&[1, 0, off_bmi, cb_bmi, off_bits, 3]);
            append_dib(&mut body);
            let mut reader = body.as_slice();
            let record = EMR_CREATEDIBPATTERNBRUSHPT::parse(
                &mut reader,
                crate::parser::RecordType::EMR_CREATEDIBPATTERNBRUSHPT,
                record_size(&body),
            )?;
            assert!(reader.is_empty());

            Ok(Some((record.bmi_src.width(), record.bits_src)))
        }

        fn pen(offsets: [u32; 3]) -> Result<Dib, ParseError> {
            let [off_bmi, cb_bmi, off_bits] = offsets;
            let mut body = payload(&[
                1, off_bmi, cb_bmi, off_bits, 3, // up to cbBits
                0, 1, 0, 0, 0, 0, // LogPenEx without style entries
            ]);
            append_dib(&mut body);
            let mut reader = body.as_slice();
            let record = EMR_EXTCREATEPEN::parse(
                &mut reader,
                crate::parser::RecordType::EMR_EXTCREATEPEN,
                record_size(&body),
            )?;
            assert!(reader.is_empty());

            Ok(record.bmi_src.map(|v| v.width()).zip(record.bits_src))
        }

        /// The width in a header that is not parsed yet.
        fn width(bmi: &[u8]) -> usize {
            usize::from(bmi[4])
        }

        fn bit_blt(offsets: [u32; 3]) -> Result<Dib, ParseError> {
            let [off_bmi, cb_bmi, off_bits] = offsets;
            let mut body = payload(&[
                0, 0, 9, 9, 0, 0, 7, 1, SRCCOPY, 0, 0, // up to ySrc
                0, 0, 0, 0, 0, 0, 0, 0, // XformSrc to UsageSrc
                off_bmi, cb_bmi, off_bits, 3,
            ]);
            append_dib(&mut body);
            let mut reader = body.as_slice();
            let record = EMR_BITBLT::parse(
                &mut reader,
                crate::parser::RecordType::EMR_BITBLT,
                record_size(&body),
            )?;
            assert!(reader.is_empty());

            Ok(Some((width(&record.bmi_src), record.bits_src)))
        }

        fn stretch_blt(offsets: [u32; 3]) -> Result<Dib, ParseError> {
            let [off_bmi, cb_bmi, off_bits] = offsets;
            let mut body = payload(&[
                0, 0, 9, 9, 0, 0, 7, 1, SRCCOPY, 0, 0, // up to ySrc
                0, 0, 0, 0, 0, 0, 0, 0, // XformSrc to UsageSrc
                off_bmi, cb_bmi, off_bits, 3, 7, 1,
            ]);
            append_dib(&mut body);
            let mut reader = body.as_slice();
            let record = EMR_STRETCHBLT::parse(
                &mut reader,
                crate::parser::RecordType::EMR_STRETCHBLT,
                record_size(&body),
            )?;
            assert!(reader.is_empty());

            Ok(Some((width(&record.bmi_src), record.bits_src)))
        }

        fn stretch_dibits(offsets: [u32; 3]) -> Result<Dib, ParseError> {
            let [off_bmi, cb_bmi, off_bits] = offsets;
            let mut body = payload(&[
                0, 0, 9, 9, 0, 0, 0, 0, 7, 1, // up to cySrc
                off_bmi, cb_bmi, off_bits, 3, 0, SRCCOPY, 7, 1,
            ]);
            append_dib(&mut body);
            let mut reader = body.as_slice();
            let record = EMR_STRETCHDIBITS::parse(
                &mut reader,
                crate::parser::RecordType::EMR_STRETCHDIBITS,
                record_size(&body),
            )?;
            assert!(reader.is_empty());

            Ok(Some((width(&record.bmi_src), record.bits_src)))
        }

        let dib = || Some((7, vec![1, 2, 3]));
        // (parser, [offBmi, cbBmi, offBits], expected or None for an error)
        let cases: [(&str, Parser, [u32; 3], Option<Dib>); 20] = [
            ("mono brush", mono_brush, [36, 40, 80], Some(dib())),
            ("mono brush, early BmiSrc", mono_brush, [31, 40, 80], None),
            ("mono brush, early BitsSrc", mono_brush, [36, 40, 75], None),
            ("pattern brush", pattern_brush, [36, 40, 80], Some(dib())),
            ("pattern brush, early BmiSrc", pattern_brush, [31, 40, 80], None),
            ("pattern brush, early BitsSrc", pattern_brush, [36, 40, 75], None),
            ("pen", pen, [56, 40, 100], Some(dib())),
            ("pen, early BmiSrc", pen, [51, 40, 100], Some(None)),
            ("pen, early BitsSrc", pen, [56, 40, 95], Some(None)),
            ("pen without offBmi", pen, [0, 40, 100], Some(None)),
            ("pen without cbBmi", pen, [56, 0, 100], Some(None)),
            ("block transfer", bit_blt, [104, 40, 148], Some(dib())),
            ("block transfer, early BmiSrc", bit_blt, [99, 40, 148], None),
            ("block transfer, early BitsSrc", bit_blt, [104, 40, 143], None),
            ("stretched block", stretch_blt, [112, 40, 156], Some(dib())),
            (
                "stretched block, early BmiSrc",
                stretch_blt,
                [107, 40, 156],
                None,
            ),
            (
                "stretched block, early BitsSrc",
                stretch_blt,
                [112, 40, 151],
                None,
            ),
            ("stretched DIB", stretch_dibits, [84, 40, 128], Some(dib())),
            (
                "stretched DIB, early BmiSrc",
                stretch_dibits,
                [79, 40, 128],
                None,
            ),
            (
                "stretched DIB, early BitsSrc",
                stretch_dibits,
                [84, 40, 123],
                None,
            ),
        ];

        for (desc, parse, offsets, expected) in cases {
            match (parse(offsets), expected) {
                (Ok(dib), Some(expected)) => {
                    assert_eq!(dib, expected, "{desc}");
                }
                // Undefined bytes would fail to parse as well, so make
                // sure that it is the offset that is rejected.
                (Err(err), None) => assert!(
                    err.to_string().contains("is less than consumed bytes"),
                    "{desc}: {err}",
                ),
                (result, _) => panic!("{desc}: unexpected {result:?}"),
            }
        }
    }

    #[test]
    fn read_field_advances_size_tracker() {
        let data = 0x12345678_u32.to_le_bytes();
        let mut reader = &data[..];
        let mut size = crate::parser::Size::from(8);
        size.consume(2);

        let v: u32 = read_field(&mut reader, &mut size).unwrap();
        assert_eq!(v, 0x12345678);
        assert_eq!(size.consumed_bytes(), 2 + 4);
    }

    #[test]
    fn read_field_advances_usize_tracker() {
        let data = 0xABCD_u16.to_le_bytes();
        let mut reader = &data[..];
        let mut consumed: usize = 5;

        let v: u16 = read_field(&mut reader, &mut consumed).unwrap();
        assert_eq!(v, 0xABCD);
        assert_eq!(consumed, 5 + 2);
    }

    #[test]
    fn consume_remaining_bytes_zero_is_noop() {
        let mut empty: &[u8] = &[];
        assert!(consume_remaining_bytes(&mut empty, 0).is_ok());
    }

    #[test]
    fn consume_remaining_bytes_drains_input() {
        let data = vec![0_u8; 8192];
        let mut reader = &data[..];
        // Drain a length larger than the 4 KiB chunk to exercise the
        // loop boundary.
        assert!(consume_remaining_bytes(&mut reader, 5000).is_ok());
        assert_eq!(reader.len(), 8192 - 5000);
    }

    #[test]
    fn consume_remaining_bytes_short_input_errors() {
        let data = [0_u8; 100];
        let mut reader = &data[..];
        assert!(consume_remaining_bytes(&mut reader, 200).is_err());
    }

    #[test]
    fn discard_bytes_field_zero_len_does_not_advance_tracker() {
        let mut empty: &[u8] = &[];
        let mut size = crate::parser::Size::from(16);
        size.consume(4);

        discard_bytes_field(&mut empty, &mut size, 0).unwrap();
        // No bytes consumed; the tracker must stay where it was.
        assert_eq!(size.consumed_bytes(), 4);
    }

    #[test]
    fn discard_bytes_field_advances_tracker_across_chunk_boundary() {
        let data = vec![0xAA_u8; 8192];
        let mut reader = &data[..];
        let mut size = crate::parser::Size::from(8192);

        // 5000 bytes spans the 4 KiB chunk boundary inside the helper.
        discard_bytes_field(&mut reader, &mut size, 5000).unwrap();
        assert_eq!(size.consumed_bytes(), 5000);
        assert_eq!(reader.len(), 8192 - 5000);
    }

    #[test]
    fn discard_bytes_field_does_not_track_on_short_input() {
        let data = [0_u8; 100];
        let mut reader = &data[..];
        let mut size = crate::parser::Size::from(1024);

        // Underlying read fails before the tracker advances; size must
        // not pretend the bytes were consumed.
        assert!(discard_bytes_field(&mut reader, &mut size, 200).is_err());
        assert_eq!(size.consumed_bytes(), 0);
    }
}
