//! Reassembly of continued EmfPlusObject records (MS-EMFPLUS 2.3.5.1).
//!
//! An object definition larger than 64 KB spans a series of
//! EmfPlusObject records. Every record of the series carries the C
//! flag except the final one, and the object data of every record in
//! the series (including the final one) starts with the 4-byte
//! TotalObjectSize field. This matches the behavior of GDI+ output and
//! of the LibreOffice reader; the specification text is ambiguous
//! about the final record but its C flag definition ("never set in the
//! final record") settles the termination rule.

use crate::{
    imports::*,
    parser::emf_plus::{
        objects::{EmfPlusGraphicsVersion, EmfPlusObjectData},
        records::EmfPlusObject,
    },
};

/// A continued object under reassembly.
#[derive(Clone, Debug)]
struct PendingObject {
    object_type: crate::parser::emf_plus::ObjectType,
    object_id: u8,
    total_object_size: usize,
    data: Vec<u8>,
}

/// Combines EmfPlusObject records into typed object data, reassembling
/// continued objects along the way.
///
/// Feed every EmfPlusObject record to [`push`](Self::push) in stream
/// order; a returned pair is the object table index and the completed
/// object for that slot.
#[derive(Clone, Debug, Default)]
pub struct EmfPlusObjectAssembler {
    pending: Option<PendingObject>,
    // The TotalObjectSize of the discarded objects by their type and index.
    // The rest of their fragments can still come.
    discarded: BTreeMap<(crate::parser::emf_plus::ObjectType, u8), usize>,
}

impl EmfPlusObjectAssembler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether `record` is one of the remaining fragments of a discarded
    /// object. The first fragment, which starts with the version of the
    /// object, begins a new series instead.
    fn belongs_to_discarded(&self, record: &EmfPlusObject) -> bool {
        let key = (record.object_type, record.object_id);
        let Some(discarded_size) = self.discarded.get(&key) else {
            return false;
        };

        strip_total_object_size(&record.object_data).is_ok_and(
            |(total_object_size, fragment)| {
                let is_first =
                    EmfPlusGraphicsVersion::parse(&mut &fragment[..])
                        .is_ok_and(|(v, _)| v.validate_signature().is_ok());

                total_object_size == *discarded_size && !is_first
            },
        )
    }

    /// Drops the fragments of an incomplete object. Call it for every
    /// other EMF+ record, because the records of a continued object have
    /// to be contiguous.
    pub fn discard_pending(&mut self) {
        if let Some(pending) = self.pending.take() {
            warn!(
                object_type = ?pending.object_type,
                object_id = pending.object_id,
                "incomplete continued EMF+ object is discarded",
            );
            self.discarded.insert(
                (pending.object_type, pending.object_id),
                pending.total_object_size,
            );
        }
    }

    /// Whether a continued object is still waiting for its final
    /// fragment. If the stream ends in this state, the object is
    /// incomplete and its table slot keeps its previous content.
    pub fn is_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// Consumes one EmfPlusObject record. Returns the completed typed
    /// object and its table index, or `None` when the record is a
    /// non-final fragment of a continued object or any fragment of a
    /// discarded one.
    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip_all,
        err(level = tracing::Level::ERROR, Display),
    ))]
    pub fn push(
        &mut self,
        record: &EmfPlusObject,
    ) -> Result<Option<(u8, EmfPlusObjectData)>, crate::parser::ParseError>
    {
        // The specification requires the records of a continued object to
        // be contiguous, so another object abandons the series.
        if self.pending.as_ref().is_some_and(|pending| {
            pending.object_type != record.object_type
                || pending.object_id != record.object_id
        }) {
            self.discard_pending();
        }

        if self.pending.is_none() && self.belongs_to_discarded(record) {
            return Ok(None);
        }

        if record.continuable {
            self.push_fragment(record)?;

            return Ok(None);
        }

        let Some(pending) = self.pending.take() else {
            // The common case: a self-contained object record.
            let object_data = EmfPlusObjectData::parse(
                record.object_type,
                &record.object_data,
            )?;

            return Ok(Some((record.object_id, object_data)));
        };

        // The final fragment also starts with TotalObjectSize.
        let mut data = pending.data;
        data.extend_from_slice(strip_total_object_size(&record.object_data)?.1);

        // A series that ends short of the declared size lost at least
        // one fragment; typing the partial buffer would hand a
        // silently corrupted object to the consumer.
        if data.len() < pending.total_object_size {
            return Err(crate::parser::ParseError::UnexpectedPattern {
                cause: alloc::format!(
                    "continued EMF+ object is incomplete: {} of {} bytes",
                    data.len(),
                    pending.total_object_size,
                )
                .into(),
            });
        }

        // Alignment padding of the fragment records can leave the
        // accumulated buffer slightly larger than the declared size.
        data.truncate(pending.total_object_size);

        let object_data = EmfPlusObjectData::parse(pending.object_type, &data)?;

        Ok(Some((pending.object_id, object_data)))
    }

    /// Accumulates a C-flagged fragment. A pending series is one of the
    /// same object.
    fn push_fragment(
        &mut self,
        record: &EmfPlusObject,
    ) -> Result<(), crate::parser::ParseError> {
        let (total_object_size, fragment) =
            strip_total_object_size(&record.object_data)?;

        if let Some(pending) = &mut self.pending {
            pending.data.extend_from_slice(fragment);

            // The declared total bounds the accumulation even if a
            // crafted stream repeats fragments indefinitely. The
            // fragment payloads are exact (padding lives outside
            // DataSize), so only the trailing 32-bit alignment of
            // the final fragment can overshoot the total.
            return crate::parser::ParseError::expect_le(
                "accumulated continued object size",
                pending.data.len() as u64,
                (pending.total_object_size as u64).saturating_add(3),
            );
        }

        self.pending = Some(PendingObject {
            object_type: record.object_type,
            object_id: record.object_id,
            total_object_size,
            data: fragment.to_vec(),
        });

        Ok(())
    }
}

/// Splits the leading TotalObjectSize field off a continued-object
/// fragment and validates it against the allocation bound.
fn strip_total_object_size(
    object_data: &[u8],
) -> Result<(usize, &[u8]), crate::parser::ParseError> {
    let Some(prefix) = object_data.get(..4) else {
        return Err(crate::parser::ParseError::UnexpectedPattern {
            cause: Cow::from(
                "continued EMF+ object record has no room for TotalObjectSize",
            ),
        });
    };

    let total =
        u32::from_le_bytes([prefix[0], prefix[1], prefix[2], prefix[3]]);

    crate::parser::ParseError::expect_le(
        "TotalObjectSize",
        total,
        crate::parser::MAX_RECORD_BYTES,
    )?;

    Ok((total as usize, &object_data[4..]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::emf_plus::{ObjectType, objects};

    /// A minimal EmfPlusImage carrying compressed (raw passthrough)
    /// content, easy to split into fragments.
    fn image_object_bytes(payload: &[u8]) -> Vec<u8> {
        let mut data = vec![];
        data.extend(0xDBC0_1002_u32.to_le_bytes());
        data.extend(1_u32.to_le_bytes()); // ImageDataTypeBitmap
        data.extend(0_i32.to_le_bytes());
        data.extend(0_i32.to_le_bytes());
        data.extend(0_i32.to_le_bytes());
        data.extend(0_u32.to_le_bytes());
        data.extend(1_u32.to_le_bytes()); // BitmapDataTypeCompressed
        data.extend(payload);
        data
    }

    fn object_record(continuable: bool, object_data: Vec<u8>) -> EmfPlusObject {
        let object_id = 3_u8;
        let flags = if continuable { 0x8000_u16 } else { 0 }
            | (ObjectType::ObjectTypeImage as u16) << 8
            | u16::from(object_id);

        EmfPlusObject {
            record_type: crate::parser::emf_plus::RecordType::EmfPlusObject,
            flags,
            continuable,
            object_type: ObjectType::ObjectTypeImage,
            object_id,
            size: u32::try_from(object_data.len()).unwrap() + 12,
            data_size: crate::parser::Size::from(
                u32::try_from(object_data.len()).unwrap(),
            ),
            object_data,
        }
    }

    #[test]
    fn passes_through_self_contained_objects() {
        let mut assembler = EmfPlusObjectAssembler::new();
        let record = object_record(false, image_object_bytes(b"PNG!"));

        let (id, object_data) = assembler.push(&record).unwrap().unwrap();

        assert_eq!(id, 3);
        assert!(!assembler.is_pending());

        let objects::EmfPlusObjectData::Image(image) = object_data else {
            panic!("expected image object data");
        };
        let objects::EmfPlusImageData::Bitmap(bitmap) = image.image_data else {
            panic!("expected bitmap image data");
        };
        let objects::EmfPlusBitmapContent::Compressed {
            compressed_image_data,
            ..
        } = bitmap.bitmap_data
        else {
            panic!("expected compressed content");
        };
        assert_eq!(compressed_image_data, b"PNG!");
    }

    #[test]
    fn reassembles_continued_objects() {
        let whole = image_object_bytes(b"0123456789");
        let total = whole.len() as u32;
        let (first, second) = whole.split_at(whole.len() / 2);

        let mut fragment_1 = total.to_le_bytes().to_vec();
        fragment_1.extend_from_slice(first);
        let mut fragment_2 = total.to_le_bytes().to_vec();
        fragment_2.extend_from_slice(second);

        let mut assembler = EmfPlusObjectAssembler::new();

        assert!(
            assembler.push(&object_record(true, fragment_1)).unwrap().is_none()
        );
        assert!(assembler.is_pending());

        let (id, object_data) =
            assembler.push(&object_record(false, fragment_2)).unwrap().unwrap();

        assert_eq!(id, 3);
        assert!(!assembler.is_pending());

        let objects::EmfPlusObjectData::Image(image) = object_data else {
            panic!("expected image object data");
        };
        let objects::EmfPlusImageData::Bitmap(bitmap) = image.image_data else {
            panic!("expected bitmap image data");
        };
        let objects::EmfPlusBitmapContent::Compressed {
            compressed_image_data,
            ..
        } = bitmap.bitmap_data
        else {
            panic!("expected compressed content");
        };
        assert_eq!(compressed_image_data, b"0123456789");
    }

    #[test]
    fn discards_pending_series_on_unrelated_record() {
        let whole = image_object_bytes(b"abcdef");
        let total = whole.len() as u32;
        let mut fragment = total.to_le_bytes().to_vec();
        fragment.extend_from_slice(&whole[..3]);

        // (type of the pending object, slot of the other one)
        let cases = [
            (ObjectType::ObjectTypeImage, 9),
            (ObjectType::ObjectTypeBrush, 3),
        ];

        for (object_type, object_id) in cases {
            let mut pending = object_record(true, fragment.clone());
            pending.object_type = object_type;

            let mut assembler = EmfPlusObjectAssembler::new();
            assembler.push(&pending).unwrap();

            // A self-contained record for a different slot, or of a
            // different type, arrives before the series completes.
            let mut other = object_record(false, image_object_bytes(b"x"));
            other.object_id = object_id;

            let (id, _) = assembler.push(&other).unwrap().unwrap();

            assert_eq!(id, object_id);
            assert!(!assembler.is_pending());
        }
    }

    #[test]
    fn the_rest_of_a_discarded_object_is_skipped() {
        let whole = image_object_bytes(b"0123456789");
        let total = u32::try_from(whole.len()).unwrap().to_le_bytes();
        let fragment = |object_id, continuable, part: &[u8]| {
            let mut record =
                object_record(continuable, [&total, part].concat());
            record.object_id = object_id;
            Some(record)
        };
        let first = |id| fragment(id, true, &whole[..10]);
        let second = |id| fragment(id, true, &whole[10..20]);
        let last = |id| fragment(id, false, &whole[20..]);
        let complete = || Some(object_record(false, whole.clone()));

        // (description, records or `None` for one of another type, slots of
        // the completed objects)
        let cases = [
            ("Two fragments", vec![first(3), None, last(3)], &[][..]),
            ("Three fragments", vec![first(3), None, second(3), last(3)], &[]),
            (
                "A rest that is too short for a version",
                vec![first(3), None, fragment(3, false, &whole[35..])],
                &[],
            ),
            (
                "A complete object behind them",
                vec![first(3), None, last(3), complete()],
                &[3],
            ),
            (
                "The same series again",
                vec![first(3), None, first(3), second(3), last(3)],
                &[3],
            ),
            (
                "Fragments of two objects in turns",
                vec![
                    first(3),
                    first(9),
                    second(3),
                    second(9),
                    last(3),
                    last(9),
                ],
                &[],
            ),
            (
                "Another object in between",
                vec![first(3), None, first(9), second(9), last(9), last(3)],
                &[9],
            ),
        ];

        for (desc, records, expected) in cases {
            let mut assembler = EmfPlusObjectAssembler::new();
            let mut completed = vec![];

            for record in records {
                let Some(record) = record else {
                    assembler.discard_pending();
                    continue;
                };
                let object = assembler
                    .push(&record)
                    .unwrap_or_else(|err| panic!("{desc}: {err}"));
                completed.extend(object.map(|(id, _)| id));
            }

            assert_eq!(completed, expected, "{desc}");
            assert!(!assembler.is_pending(), "{desc}");
        }

        // The rest of another object starts a series of its own.
        let mut other_size = second(3).unwrap();
        other_size.object_data[0] += 1;
        let mut other_type = second(3).unwrap();
        other_type.object_type = ObjectType::ObjectTypeBrush;

        for (desc, record) in [
            ("size", other_size),
            ("type", other_type),
            ("slot", second(9).unwrap()),
        ] {
            let mut assembler = EmfPlusObjectAssembler::new();
            assembler.push(&first(3).unwrap()).unwrap();
            assembler.discard_pending();
            assembler.push(&record).unwrap();

            assert!(assembler.is_pending(), "another {desc}");
        }
    }

    #[test]
    fn reassembles_more_than_two_fragments() {
        let whole = image_object_bytes(b"0123456789");
        let total = u32::try_from(whole.len()).unwrap().to_le_bytes();
        let mut assembler = EmfPlusObjectAssembler::new();

        for part in [&whole[..10], &whole[10..31]] {
            let record = object_record(true, [&total, part].concat());

            assert!(assembler.push(&record).unwrap().is_none());
        }

        let last = object_record(false, [&total, &whole[31..]].concat());
        let (_, object_data) = assembler.push(&last).unwrap().unwrap();

        let objects::EmfPlusObjectData::Image(image) = object_data else {
            panic!("expected image object data");
        };
        let objects::EmfPlusImageData::Bitmap(bitmap) = image.image_data else {
            panic!("expected bitmap image data");
        };
        assert!(matches!(
            bitmap.bitmap_data,
            objects::EmfPlusBitmapContent::Compressed {
                compressed_image_data,
                ..
            } if compressed_image_data == b"0123456789",
        ));
    }

    #[test]
    fn fragments_exceed_the_total_size_only_by_their_alignment() {
        for (excess, is_accepted) in [(3, true), (4, false)] {
            let fragment = |len: usize| {
                [&10_u32.to_le_bytes()[..], &vec![0; len]].concat()
            };
            let mut assembler = EmfPlusObjectAssembler::new();
            assembler.push(&object_record(true, fragment(10))).unwrap();

            let result = assembler.push(&object_record(true, fragment(excess)));

            assert_eq!(result.is_ok(), is_accepted, "{excess} bytes");
        }
    }

    #[test]
    fn a_fragment_of_another_object_starts_a_new_series() {
        let fragments = |payload: &[u8]| {
            let whole = image_object_bytes(payload);
            let total = u32::try_from(whole.len()).unwrap().to_le_bytes();
            let (first, second) = whole.split_at(whole.len() / 2);

            ([&total, first].concat(), [&total, second].concat())
        };
        let (abandoned, _) = fragments(b"abandoned");
        let (first, second) = fragments(b"0123456789");
        let push =
            |assembler: &mut EmfPlusObjectAssembler, continuable, data| {
                let mut record = object_record(continuable, data);
                record.object_id = 9;
                assembler.push(&record).unwrap()
            };

        let mut assembler = EmfPlusObjectAssembler::new();
        assembler.push(&object_record(true, abandoned)).unwrap();

        assert!(push(&mut assembler, true, first).is_none());
        let (id, object_data) = push(&mut assembler, false, second).unwrap();

        assert_eq!(id, 9);
        assert!(!assembler.is_pending());

        let objects::EmfPlusObjectData::Image(image) = object_data else {
            panic!("expected image object data");
        };
        let objects::EmfPlusImageData::Bitmap(bitmap) = image.image_data else {
            panic!("expected bitmap image data");
        };
        assert!(matches!(
            bitmap.bitmap_data,
            objects::EmfPlusBitmapContent::Compressed {
                compressed_image_data,
                ..
            } if compressed_image_data == b"0123456789",
        ));
    }

    #[test]
    fn rejects_truncated_continued_object() {
        let whole = image_object_bytes(b"0123456789");
        let total = u32::try_from(whole.len()).unwrap();
        let half = whole.len() / 2;

        let mut fragment_1 = total.to_le_bytes().to_vec();
        fragment_1.extend_from_slice(&whole[..half]);
        // The final fragment is 3 bytes short of the declared total.
        let mut fragment_2 = total.to_le_bytes().to_vec();
        fragment_2.extend_from_slice(&whole[half..whole.len() - 3]);

        let mut assembler = EmfPlusObjectAssembler::new();
        assembler.push(&object_record(true, fragment_1)).unwrap();

        assert!(assembler.push(&object_record(false, fragment_2)).is_err());
    }

    #[test]
    fn rejects_fragment_without_total_object_size() {
        let mut assembler = EmfPlusObjectAssembler::new();
        let record = object_record(true, vec![0x01, 0x02]);

        assert!(assembler.push(&record).is_err());
    }
}
