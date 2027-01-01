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

/// Parses a raster operation without the flags that GDI accepts along with
/// it: `CAPTUREBLT` and `NOMIRRORBITMAP` decide how a window is copied, not
/// how the pixels are combined, and the enumeration does not know them.
fn parse_raster_operation<R: crate::Read>(
    buf: &mut R,
) -> Result<
    (wmf_core::parser::TernaryRasterOperation, usize),
    crate::parser::ParseError,
> {
    const CAPTUREBLT: u32 = 0x4000_0000;
    const NOMIRRORBITMAP: u32 = 0x8000_0000;

    let mut consumed_bytes: usize = 0;
    let value: u32 =
        crate::parser::records::read_field(buf, &mut consumed_bytes)?;
    let value = value & !(CAPTUREBLT | NOMIRRORBITMAP);
    let (operation, _) = wmf_core::parser::TernaryRasterOperation::parse(
        &mut &value.to_le_bytes()[..],
    )?;

    Ok((operation, consumed_bytes))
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
