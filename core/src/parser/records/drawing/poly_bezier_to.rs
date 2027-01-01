use crate::imports::*;

/// The EMR_POLYBEZIERTO record specifies one or more Bezier curves based upon
/// the current drawing position.
#[derive(Clone, Debug)]
pub struct EMR_POLYBEZIERTO {
    /// Type (4 bytes): An unsigned integer that identifies this record type as
    /// EMR_POLYBEZIERTO. This value is 0x00000005.
    pub record_type: crate::parser::RecordType,
    /// Size (4 bytes): An unsigned integer that specifies the size of this
    /// record in bytes.
    pub size: crate::parser::Size,
    /// Bounds (16 bytes): A RectL object ([MS-WMF] section 2.2.2.19) that
    /// specifies the bounding rectangle in logical units.
    pub bounds: wmf_core::parser::RectL,
    /// Count (4 bytes): An unsigned integer that specifies the number of
    /// points in the aPoints array. The first curve MUST be drawn from the
    /// current position to the third point by using the first two points as
    /// control points. For each subsequent curve, exactly three more points
    /// MUST be specified, and the ending point of the previous curve MUST be
    /// used as the starting point for the next.
    ///
    /// | Line width | Device supports wideline | Maximum points allowed |
    /// |:-|:-|:-|
    /// | `1` | `n/a` | `16K` |
    /// | `> 1` | `yes` | `16K` |
    /// | `> 1` | `no` | `1360` |
    ///
    /// Any extra points MUST be ignored.
    pub count: u32,
    /// aPoints (variable): An array of PointL objects ([MS-WMF] section
    /// 2.2.2.15), which specify the endpoints and control points of the Bezier
    /// curves in logical units.
    pub a_points: Vec<wmf_core::parser::PointL>,
}

impl EMR_POLYBEZIERTO {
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
            read_field, read_with,
        };

        crate::parser::ParseError::expect_eq(
            "record_type",
            record_type as u32,
            crate::parser::RecordType::EMR_POLYBEZIERTO as u32,
        )?;

        let bounds = read_with(buf, &mut size, wmf_core::parser::RectL::parse)?;
        let count = read_field(buf, &mut size)?;

        check_total_points(count)?;

        let a_points = {
            let mut entries = bounded_vec(count as usize);

            for _ in 0..count {
                entries.push(read_with(
                    buf,
                    &mut size,
                    wmf_core::parser::PointL::parse,
                )?);
            }

            entries
        };

        consume_remaining_bytes(buf, size.remaining_bytes())?;

        Ok(Self { record_type, size, bounds, count, a_points })
    }
}
