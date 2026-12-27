//! Builders for synthesized EMF binaries shared by the test suites.

pub const EMR_EOF: u32 = 0x0000_000E;
pub const EMR_RECTANGLE: u32 = 0x0000_002B;

/// Builds a minimal 88-byte EMR_HEADER whose bounds and frame span
/// `width` x `height`, so each test case can focus on the records that
/// follow it. The Bytes field is patched by `emf_binary` once the total
/// metafile size is known.
pub fn emf_header(width: i32, height: i32) -> Vec<u8> {
    let mut data = Vec::new();
    data.extend_from_slice(&0x0000_0001_u32.to_le_bytes()); // Type: EMR_HEADER
    data.extend_from_slice(&88_u32.to_le_bytes()); // Size

    // Bounds and Frame share the same extent here.
    for value in [0_i32, 0, width, height, 0, 0, width, height] {
        data.extend_from_slice(&value.to_le_bytes());
    }

    data.extend_from_slice(&0x464D_4520_u32.to_le_bytes()); // Signature " EMF"
    data.extend_from_slice(&0x0001_0000_u32.to_le_bytes()); // Version
    data.extend_from_slice(&0_u32.to_le_bytes()); // Bytes (patched later)
    data.extend_from_slice(&0_u32.to_le_bytes()); // Records
    data.extend_from_slice(&1_u16.to_le_bytes()); // Handles
    data.extend_from_slice(&0_u16.to_le_bytes()); // Reserved
    data.extend_from_slice(&0_u32.to_le_bytes()); // nDescription
    data.extend_from_slice(&0_u32.to_le_bytes()); // offDescription
    data.extend_from_slice(&0_u32.to_le_bytes()); // nPalEntries

    // Device and Millimeters describe the reference device; they do not
    // affect playback under the default MM_TEXT mapping mode.
    for value in [100_u32, 100, 100, 100] {
        data.extend_from_slice(&value.to_le_bytes());
    }

    data
}

/// Encodes a record as Type + Size + 4-byte params, with the size
/// derived from the parameter count so cases stay consistent.
pub fn record(record_type: u32, params: &[i32]) -> Vec<u8> {
    let size = u32::try_from(8 + params.len() * 4).expect("too many params");
    let mut data = Vec::new();
    data.extend_from_slice(&record_type.to_le_bytes());
    data.extend_from_slice(&size.to_le_bytes());

    for param in params {
        data.extend_from_slice(&param.to_le_bytes());
    }

    data
}

pub fn emf_binary(width: i32, height: i32, records: &[Vec<u8>]) -> Vec<u8> {
    let mut data = emf_header(width, height);

    for r in records {
        data.extend_from_slice(r);
    }

    // The header's Bytes field must reflect the total metafile size.
    let total = u32::try_from(data.len()).expect("EMF should fit u32");
    data[48..52].copy_from_slice(&total.to_le_bytes());
    data
}
