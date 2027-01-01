# AGENTS.md

## Checks

- `make ci-suite` runs all checks of CI, `make udeps`, and the WASM builds.
  It needs Docker for the spell check, and it modifies files through
  `cargo fix`. It only checks the formatting, so run `make fmt` first.
- Run tests with `make test`: `cargo test --all-targets` alone skips the
  doctests.
- Run `make compare samples="<dir>..."` for every change that can affect
  the SVG output. It converts real EMF files with `master` and the working
  tree and reports how the SVGs differ (see `scripts/compare/README.md`).
- Add new EMF terms that the spell check rejects to the `words` list of
  `.vscode/cspell.json`.

## Conventions

- English only, not even temporarily during refactors, for all source
  comments (in `.rs`, `.toml`, shell scripts, etc.), log messages, error
  messages, and identifiers.
- Downstream crates (including emf-cli and emf-wasm) use wmf-core through
  the re-export `emf_core::wmf_core`. A direct dependency can resolve to
  another 0.x version, whose `Player` trait is a different type.
- Rustdoc of EMF+ records is transcribed verbatim from the MS-EMFPLUS
  record sections.
- Parsers log their errors with the level `DEBUG`, because a caller can skip
  the record. The converter logs those that fail the conversion as `ERROR`.
- Window and viewport extents are signed values that `SizeL` stores as
  `u32`: a negative one flips the axis.

## Hardening of emf-core

When adding or changing a parser or a player method:

- A length or count field must not allocate more than
  `MAX_UNVERIFIED_ALLOCATION` before the data has been read. Read bytes
  with `read_bytes_field`, and create arrays with `bounded_vec` instead of
  `Vec::with_capacity`. The exception is the object table, which is
  allocated in full because the 16-bit Handles field already bounds it.
- Skip undefined space with `discard_bytes_field` and the trailing record
  area with `consume_remaining_bytes`, which do not allocate.
- Turn offsets into gaps with `Size::checked_offset`, or `checked_gap` in
  object parsers, which reject an offset behind the read position.
- Check point counts with `check_total_points` before iterating, and the
  counts of multi-polygon records also with
  `check_polygon_point_count_sum`. Check EMF+ count fields with
  `check_element_count`.
- Bitmap records check `cb_bmi_src` / `cb_bits_src` (and the mask
  variants) with `check_bitmap_lengths`, which rejects values above
  `MAX_RECORD_BYTES`, before they reach `read_bytes_field`.
- The time and memory that `SVGPlayer` spends on a record must be
  proportional to the size of that record, or to state that the record
  consumes: the records that draw a path emit it once and clear it.
  `EMR_SAVEDC` has to copy the path, so `MAX_SAVED_PATH_BYTES` bounds all
  copies of a metafile together.
  Share objects of variable length via `Arc` instead of copying them on
  selection, append path data in place, write repeated patterns and
  bitmaps once, and emit no element for sub-shapes that draw nothing.

## Releases

Read "Releasing" in `README.md` before changing the version.
