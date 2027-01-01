use crate::imports::*;

/// The EMR_PAINTRGN record paints the specified region by using the current
/// brush. The current clipping regions used by this record are maintained in a
/// Regions state element in the playback device context.
#[derive(Clone, Debug)]
pub struct EMR_PAINTRGN {
    /// Type (4 bytes): An unsigned integer that identifies this record type as
    /// EMR_PAINTRGN. This value is 0x0000004A.
    pub record_type: crate::parser::RecordType,
    /// Size (4 bytes): An unsigned integer that specifies the size of this
    /// record in bytes.
    pub size: crate::parser::Size,
    /// Bounds (16 bytes): A RectL object ([MS-WMF] section 2.2.2.19) that
    /// specifies the destination bounding rectangle in logical coordinates. If
    /// the intersection of this rectangle with the current clipping region is
    /// empty, this record has no effect.
    pub bounds: wmf_core::parser::RectL,
    /// RgnDataSize (4 bytes): An unsigned integer that specifies the size of
    /// the RgnData field data in bytes.
    pub rgn_data_size: u32,
    /// RgnData (variable): An array of bytes that specifies the output region
    /// in a RegionData object. The bounds specified by the RegionDataHeader
    /// field of that object MAY(The Windows playback implementation computes
    /// the bounding region from the sum of all the rectangles specified by the
    /// RgnData field.) be used as the bounding rectangle of the region when
    /// this record is processed.
    ///
    /// It holds one object, or none when RgnDataSize is zero, or when the
    /// Size field of its RegionDataHeader is too small.
    pub rgn_data: Vec<crate::parser::RegionData>,
}

impl EMR_PAINTRGN {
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
            consume_remaining_bytes, read_field, read_region_data, read_with,
        };

        crate::parser::ParseError::expect_eq(
            "record_type",
            record_type as u32,
            crate::parser::RecordType::EMR_PAINTRGN as u32,
        )?;

        let bounds = read_with(buf, &mut size, wmf_core::parser::RectL::parse)?;
        let rgn_data_size: u32 = read_field(buf, &mut size)?;

        let rgn_data = read_region_data(buf, &mut size, rgn_data_size)?;

        consume_remaining_bytes(buf, size.remaining_bytes())?;

        Ok(Self { record_type, size, bounds, rgn_data_size, rgn_data })
    }
}
