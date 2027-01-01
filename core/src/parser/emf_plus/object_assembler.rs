//! Reassembly of continued EmfPlusObject records (MS-EMFPLUS 2.3.5.1).
//!
//! An object definition larger than 64 KB spans a series of
//! EmfPlusObject records, and the object data of every record in the
//! series (including the final one) starts with the 4-byte
//! TotalObjectSize field. The C flag marks the records of the series.
//! By its definition, it is "never set in the final record", but the
//! files that GDI+ writes set it there as well. The series therefore
//! ends with a record without the flag, or once it holds as many bytes
//! as the TotalObjectSize field declares.

use crate::{
    imports::*,
    parser::emf_plus::{
        objects::{EmfPlusGraphicsVersion, EmfPlusObjectData},
        records::EmfPlusObject,
    },
};

/// Combines EmfPlusObject records into typed object data, reassembling
/// continued objects along the way.
///
/// Feed every EmfPlusObject record to [`push`](Self::push) in stream
/// order; a returned pair is the object table index and the completed
/// object for that slot.
#[derive(Clone, Debug, Default)]
pub struct EmfPlusObjectAssembler {
    pending: Option<PendingObject>,
    // The series that ended, by the type and the index of their objects. More
    // of their fragments can still come.
    ended: BTreeMap<(crate::parser::emf_plus::ObjectType, u8), EndedSeries>,
}

impl EmfPlusObjectAssembler {
    pub fn new() -> Self {
        Self::default()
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
            self.end_series(&pending);
        }
    }

    /// Lets the fragments of `object` that still come be skipped.
    fn end_series(&mut self, object: &PendingObject) {
        self.ended.insert(
            (object.object_type, object.object_id),
            EndedSeries {
                total_object_size: Some(object.total_object_size),
                version: object.data.first_chunk().copied(),
            },
        );
    }

    /// Whether a continued object is still waiting for its final
    /// fragment. If the stream ends in this state, the object is
    /// incomplete and its table slot keeps its previous content.
    pub fn is_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// Consumes one EmfPlusObject record. Returns the completed typed
    /// object and its table index, or `None` when the record is a
    /// non-final fragment of a continued object or any fragment of one
    /// that is discarded or already complete.
    #[cfg_attr(feature = "tracing", tracing::instrument(
        level = tracing::Level::TRACE,
        skip_all,
        err(level = tracing::Level::DEBUG, Display),
    ))]
    pub fn push(
        &mut self,
        record: &EmfPlusObject,
    ) -> Result<Option<(u8, EmfPlusObjectData)>, crate::parser::ParseError>
    {
        // The specification requires the records of a continued object to
        // be contiguous, so another object abandons the series.
        if self
            .pending
            .as_ref()
            .is_some_and(|pending| !pending.is_continued_by(record))
        {
            self.discard_pending();
        }

        let key = (record.object_type, record.object_id);

        if self.pending.is_none()
            && self.ended.get(&key).is_some_and(|ended| ended.contains(record))
        {
            return Ok(None);
        }

        if !record.continuable && self.pending.is_none() {
            // The common case: a self-contained object record.
            let object_data = EmfPlusObjectData::parse(
                record.object_type,
                &record.object_data,
            )?;

            return Ok(Some((record.object_id, object_data)));
        }

        // The final fragment also starts with TotalObjectSize.
        let (total_object_size, fragment) =
            strip_total_object_size(&record.object_data).inspect_err(|_| {
                self.ended.insert(key, EndedSeries {
                    total_object_size: None,
                    version: None,
                });
            })?;
        let mut pending = self.pending.take().unwrap_or(PendingObject {
            object_type: record.object_type,
            object_id: record.object_id,
            total_object_size,
            data: vec![],
        });
        pending.data.extend_from_slice(fragment);

        if record.continuable && pending.data.len() < pending.total_object_size
        {
            self.pending = Some(pending);

            return Ok(None);
        }

        self.end_series(&pending);

        // A series that ends short of the declared size lost at least
        // one fragment; typing the partial buffer would hand a
        // silently corrupted object to the consumer.
        crate::parser::ParseError::expect_le(
            "TotalObjectSize",
            pending.total_object_size,
            pending.data.len(),
        )?;

        // Alignment padding of the fragment records can leave the
        // accumulated buffer slightly larger than the declared size.
        pending.data.truncate(pending.total_object_size);

        let object_data =
            EmfPlusObjectData::parse(pending.object_type, &pending.data)?;

        Ok(Some((pending.object_id, object_data)))
    }
}

/// Identifies the fragments that are left of a series that ended.
#[derive(Clone, Copy, Debug)]
struct EndedSeries {
    /// `None` if the first fragment does not hold a usable one.
    total_object_size: Option<usize>,
    /// The bytes that the object starts with, whether they are valid or not.
    version: Option<[u8; 4]>,
}

impl EndedSeries {
    /// Whether `record`, which has the same object type and index, holds one
    /// of the fragments.
    ///
    /// One with the C flag that starts with the version of an object begins a
    /// new series instead. An invalid version is recognized if the former
    /// series had it as well.
    fn contains(&self, record: &EmfPlusObject) -> bool {
        let starts_with_version = |data: &[u8]| {
            self.version.is_some_and(|version| data.starts_with(&version))
                || EmfPlusGraphicsVersion::parse(&mut &data[..])
                    .is_ok_and(|(v, _)| v.validate_signature().is_ok())
        };
        let fragment = strip_total_object_size(&record.object_data);

        if record.continuable
            && fragment.as_ref().is_ok_and(|(_, v)| starts_with_version(v))
        {
            return false;
        }

        match self.total_object_size {
            Some(size) => fragment.is_ok_and(|(total, _)| total == size),
            // Only its version tells an object in a single record from them.
            None => !starts_with_version(&record.object_data),
        }
    }
}

/// A continued object under reassembly.
#[derive(Clone, Debug)]
struct PendingObject {
    object_type: crate::parser::emf_plus::ObjectType,
    object_id: u8,
    total_object_size: usize,
    data: Vec<u8>,
}

impl PendingObject {
    /// Whether `record` holds the next fragment of the object.
    ///
    /// An object with the same type and index can also follow. One in a
    /// single record starts with its version, which is too large for a
    /// TotalObjectSize. Another series declares its own size. A version behind
    /// that size does not tell another series, because the data of an embedded
    /// metafile holds versions, too. The size in a record without the C flag
    /// is not compared, as no series starts there.
    fn is_continued_by(&self, record: &EmfPlusObject) -> bool {
        self.object_type == record.object_type
            && self.object_id == record.object_id
            && strip_total_object_size(&record.object_data).is_ok_and(
                |(total_object_size, _)| {
                    !record.continuable
                        || total_object_size == self.total_object_size
                },
            )
    }
}

/// Splits the leading TotalObjectSize field off a continued-object
/// fragment and validates it against the allocation bound.
fn strip_total_object_size(
    object_data: &[u8],
) -> Result<(usize, &[u8]), crate::parser::ParseError> {
    let mut fragment = object_data;
    let total: u32 =
        crate::parser::records::read_field(&mut fragment, &mut 0_usize)?;

    crate::parser::ParseError::expect_le(
        "TotalObjectSize",
        total,
        crate::parser::MAX_RECORD_BYTES,
    )?;

    Ok((total as usize, fragment))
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
    fn the_rest_of_a_series_that_ended_is_skipped() {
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
                "A first fragment without the C flag",
                vec![first(3), None, fragment(3, false, &whole[..10])],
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
            (
                "More data behind a complete object",
                vec![
                    first(3),
                    fragment(3, true, &whole[10..]),
                    fragment(3, true, &[7; 8]),
                    fragment(3, false, &[0; 4]),
                ],
                &[3],
            ),
            (
                "The same series behind a complete object",
                vec![
                    first(3),
                    fragment(3, true, &whole[10..]),
                    first(3),
                    fragment(3, true, &whole[10..]),
                ],
                &[3, 3],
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
    fn a_series_ends_once_the_object_is_complete() {
        let whole = image_object_bytes(b"0123456789");
        let total = u32::try_from(whole.len()).unwrap().to_le_bytes();
        // The data behind the object, which is not a part of it.
        let padded = [&whole[..], &[0xEE; 7]].concat();
        let len = whole.len();

        // (description, whether each fragment has the C flag, and its part
        // of the data)
        let cases = [
            ("No C flag at the end", vec![(true, 0..9), (false, 9..len)]),
            ("Only C flags", vec![(true, 0..9), (true, 9..len)]),
            ("A single fragment", vec![(true, 0..len)]),
            ("Padding", vec![(true, 0..9), (true, 9..len + 3)]),
            ("Padding, no C flag", vec![(true, 0..9), (false, 9..len + 3)]),
            ("More data", vec![(true, 0..len - 1), (true, len - 1..len + 7)]),
        ];

        for (desc, fragments) in cases {
            let mut assembler = EmfPlusObjectAssembler::new();
            let count = fragments.len();
            let mut objects = vec![];

            for (continuable, part) in fragments {
                let data = [&total, &padded[part]].concat();
                let record = object_record(continuable, data);
                objects.push(assembler.push(&record).unwrap());
            }

            let object = objects.pop().unwrap();
            assert!(objects.iter().all(Option::is_none), "{desc}");
            assert!(!assembler.is_pending(), "{desc}");

            let Some((3, objects::EmfPlusObjectData::Image(image))) = object
            else {
                panic!("{desc}: no image behind {count} fragments");
            };
            assert!(
                matches!(
                    &image.image_data,
                    objects::EmfPlusImageData::Bitmap(bitmap) if matches!(
                        &bitmap.bitmap_data,
                        objects::EmfPlusBitmapContent::Compressed {
                            compressed_image_data,
                            ..
                        } if compressed_image_data == b"0123456789",
                    ),
                ),
                "{desc}: {image:?}",
            );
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

        // The rest of the data comes too late.
        let mut rest = total.to_le_bytes().to_vec();
        rest.extend_from_slice(&whole[whole.len() - 3..]);
        let object = assembler.push(&object_record(false, rest));

        assert!(matches!(object, Ok(None)), "{object:?}");
    }

    #[test]
    fn rejects_fragment_without_total_object_size() {
        let mut assembler = EmfPlusObjectAssembler::new();
        let record = object_record(true, vec![0x01, 0x02]);

        assert!(assembler.push(&record).is_err());
    }

    #[test]
    fn another_object_ends_a_series_with_the_same_index() {
        let fragment = |whole: &[u8], part: &[u8]| {
            let total = u32::try_from(whole.len()).unwrap();

            [&total.to_le_bytes(), part].concat()
        };
        let abandoned = image_object_bytes(&[b'A'; 30]);
        let first = object_record(true, fragment(&abandoned, &abandoned[..40]));
        let whole = image_object_bytes(&[b'B'; 50]);

        // (description, records of the other object)
        let cases = [
            ("In one record", vec![object_record(false, whole.clone())]),
            ("In several records", vec![
                object_record(true, fragment(&whole, &whole[..44])),
                object_record(true, fragment(&whole, &whole[44..])),
            ]),
        ];

        for (desc, records) in cases {
            let mut assembler = EmfPlusObjectAssembler::new();
            assert!(assembler.push(&first).unwrap().is_none(), "{desc}");

            let objects: Vec<_> = records
                .iter()
                .filter_map(|record| {
                    assembler
                        .push(record)
                        .unwrap_or_else(|err| panic!("{desc}: {err}"))
                })
                .collect();

            let [(3, object)] = objects.as_slice() else {
                panic!("{desc}: {objects:?}");
            };
            let expected =
                EmfPlusObjectData::parse(records[0].object_type, &whole);

            assert_eq!(
                format!("{object:?}"),
                format!("{:?}", expected.unwrap()),
                "{desc}",
            );
        }
    }

    #[test]
    fn a_series_can_follow_another_one_of_the_same_size() {
        // The last two are not versions of GDI+.
        for version in [0xDBC0_1001_u32, 0xDBC0_1002, 1, 0] {
            let image = |payload: &[u8; 6]| {
                let mut whole = image_object_bytes(payload);
                whole[..4].copy_from_slice(&version.to_le_bytes());
                whole
            };
            let fragment = |part: &[u8]| {
                let total = 34_u32.to_le_bytes();
                Some(object_record(true, [&total, part].concat()))
            };
            let (former, latter) = (image(b"former"), image(b"latter"));

            // The former series is complete, or `None` for a record of
            // another type that ends it.
            for end in [fragment(&former[20..]), None] {
                let desc = format!("{version:#X}, {}", end.is_some());
                let count = if end.is_some() { 2 } else { 1 };
                let mut assembler = EmfPlusObjectAssembler::new();
                let mut objects = vec![];

                for record in [
                    fragment(&former[..20]),
                    end,
                    fragment(&latter[..20]),
                    fragment(&latter[20..]),
                ] {
                    if let Some(record) = record {
                        objects.extend(assembler.push(&record).unwrap());
                    } else {
                        assembler.discard_pending();
                    }
                }

                assert_eq!(objects.len(), count, "{desc}");

                let (_, EmfPlusObjectData::Image(image)) = &objects[count - 1]
                else {
                    panic!("{desc}: {objects:?}");
                };
                assert!(
                    matches!(
                        &image.image_data,
                        objects::EmfPlusImageData::Bitmap(bitmap) if matches!(
                            &bitmap.bitmap_data,
                            objects::EmfPlusBitmapContent::Compressed {
                                compressed_image_data,
                                ..
                            } if compressed_image_data == b"latter",
                        ),
                    ),
                    "{desc}: {image:?}",
                );
            }
        }
    }

    #[test]
    fn a_series_without_a_usable_start_is_skipped() {
        let too_large = (crate::parser::MAX_RECORD_BYTES + 1).to_le_bytes();
        let whole = image_object_bytes(b"0123456789");
        let total = u32::try_from(whole.len()).unwrap().to_le_bytes();
        let object = [object_record(false, whole.clone())];
        let series = [
            object_record(true, [&total, &whole[..12]].concat()),
            object_record(false, [&total, &whole[12..]].concat()),
        ];

        // (description, data of the first record, TotalObjectSize of the rest)
        let cases = [
            ("Too large", [&too_large, &whole[..12]].concat(), too_large),
            ("Too short", vec![0; 3], total),
        ];

        for (desc, start, rest_total) in cases {
            for value in [0xFF, 0x01, 0x00] {
                let rest = [&rest_total[..], &[value; 40]].concat();

                // The next object is read again, whatever its records are.
                for next in [&object[..], &series] {
                    let desc = format!("{desc}, {value:#04X}, {}", next.len());
                    let mut assembler = EmfPlusObjectAssembler::new();
                    let start = object_record(true, start.clone());
                    assert!(assembler.push(&start).is_err(), "{desc}");

                    for continuable in [true, false] {
                        let rest = object_record(continuable, rest.clone());
                        let object = assembler.push(&rest);
                        assert!(
                            matches!(object, Ok(None)),
                            "{desc}: {object:?}"
                        );
                    }

                    let objects = next
                        .iter()
                        .filter_map(|record| assembler.push(record).unwrap());
                    assert_eq!(objects.count(), 1, "{desc}");
                }
            }
        }
    }

    #[test]
    fn a_damaged_fragment_ends_the_series() {
        let whole = image_object_bytes(b"0123456789");
        let total = u32::try_from(whole.len()).unwrap();
        let fragment = |data: &[u8]| [&total.to_le_bytes(), data].concat();
        let (first, last) = (&whole[..12], &whole[whole.len() - 4..]);

        for damaged in [vec![0; 3], u32::MAX.to_le_bytes().to_vec()] {
            for continuable in [true, false] {
                let desc = format!("{damaged:?}, {continuable}");
                let mut assembler = EmfPlusObjectAssembler::new();
                let mut push = |continuable, data| {
                    assembler.push(&object_record(continuable, data))
                };

                assert!(push(true, fragment(first)).unwrap().is_none());
                assert!(push(continuable, damaged.clone()).is_err(), "{desc}");
                // The rest of the series does not start another one.
                let rest = push(true, fragment(last)).unwrap();
                assert!(rest.is_none(), "{desc}: {rest:?}");
                // An object of its own is not taken for a fragment.
                let object = push(false, whole.clone());
                assert!(matches!(object, Ok(Some(_))), "{desc}: {object:?}");
            }
        }
    }
}
