//! Implementation of the definitions in Section 2.3.6 of the EMF
//! specifications.

mod draw_escape;
mod ext_escape;
mod named_escape;

pub use self::{draw_escape::*, ext_escape::*, named_escape::*};

#[cfg(test)]
mod tests {
    use wmf_core::parser::MetafileEscapes;

    use super::*;
    use crate::parser::{ParseError, RecordType, Size};

    /// Returns a `Size` whose `byte_count` matches the full record
    /// length and whose consumed counter is already advanced past the
    /// 8-byte `Type` + `Size` header (matching the converter's actual
    /// flow).
    fn record_size(byte_count: u32) -> Size {
        let mut size = Size::from(byte_count);
        size.consume(8);
        size
    }

    /// Parses a record of the 32-bit `fields` and the bytes behind them.
    macro_rules! parse {
        ($record:ident, $fields:expr, $rest:expr) => {{
            let mut bytes: crate::imports::Vec<u8> =
                $fields.into_iter().flat_map(u32::to_le_bytes).collect();
            bytes.extend($rest);
            let size = record_size(8 + bytes.len() as u32);

            $record::parse(&mut bytes.as_slice(), RecordType::$record, size)
        }};
    }

    #[test]
    fn escapes_hold_data_for_the_printer() {
        // (data, bytes behind it)
        let cases: [(&[u8], &[u8]); 3] =
            [(&[], &[]), (&[1, 2, 3, 4], &[]), (&[1, 2, 3], &[0xEE])];

        macro_rules! check {
            ($record:ident) => {
                for (data, padding) in cases {
                    let record = parse!(
                        $record,
                        [0x1013, data.len() as u32],
                        [data, padding].concat()
                    )
                    .unwrap();

                    assert_eq!(
                        record.i_escape,
                        MetafileEscapes::POSTSCRIPT_PASSTHROUGH,
                    );
                    assert_eq!(record.cj_in as usize, data.len());
                    assert_eq!(record.data, data);
                }
            };
        }

        check!(EMR_DRAWESCAPE);
        check!(EMR_EXTESCAPE);
    }

    #[test]
    fn a_named_escape_holds_the_name_of_the_driver() {
        // (bytes of the name, name)
        let cases: [(&[u8], &str); 4] = [
            (&[], ""),
            (&[0, 0], ""),
            (&[b'A', 0, 0x42, 0x30, 0, 0], "A\u{3042}"),
            // What follows the terminator is still a part of the field.
            (&[b'A', 0, 0, 0, b'B', 0], "A"),
        ];

        for (name, expected) in cases {
            let record = parse!(
                EMR_NAMEDESCAPE,
                [1, name.len() as u32, 3],
                [name, &[1, 2, 3], &[0xEE]].concat()
            )
            .unwrap();

            assert_eq!(record.i_escape, MetafileEscapes::NEWFRAME);
            assert_eq!(record.cj_driver as usize, name.len());
            assert_eq!(record.driver_name, expected);
            assert_eq!(record.data, [1, 2, 3], "{expected}");
        }
    }

    #[test]
    fn an_unknown_escape_is_rejected() {
        // The lower half of the last one is NEWFRAME.
        for escape in [0, 0x0024, 0xFFFF, 0x0001_0001] {
            let errors = [
                parse!(EMR_DRAWESCAPE, [escape, 1], [0]).err(),
                parse!(EMR_EXTESCAPE, [escape, 1], [0]).err(),
                parse!(EMR_NAMEDESCAPE, [escape, 0, 1], [0]).err(),
            ];

            for error in errors {
                assert!(
                    matches!(
                        error,
                        Some(ParseError::UnexpectedEnumValue { .. })
                    ),
                    "{escape:#X}: {error:?}",
                );
            }
        }
    }

    #[test]
    fn invalid_lengths_are_rejected() {
        // (description, whether the record is rejected)
        let cases = [
            (
                "EMR_DRAWESCAPE, data beyond the record",
                parse!(EMR_DRAWESCAPE, [1, 5], [0; 4]).is_err(),
            ),
            (
                "EMR_EXTESCAPE, data beyond the record",
                parse!(EMR_EXTESCAPE, [1, 5], [0; 4]).is_err(),
            ),
            (
                "EMR_NAMEDESCAPE, name beyond the record",
                parse!(EMR_NAMEDESCAPE, [1, 6, 0], [0; 4]).is_err(),
            ),
            (
                "EMR_NAMEDESCAPE, data beyond the record",
                parse!(EMR_NAMEDESCAPE, [1, 2, 3], [0; 4]).is_err(),
            ),
            (
                "EMR_NAMEDESCAPE, half a character in the name",
                parse!(EMR_NAMEDESCAPE, [1, 3, 0], [b'A', 0, 0, 0]).is_err(),
            ),
        ];

        for (desc, is_rejected) in cases {
            assert!(is_rejected, "{desc}");
        }
    }
}
