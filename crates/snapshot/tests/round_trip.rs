use snapshot::{Reader, SnapshotError, Writer};

const KIND: u32 = 7;

fn sample() -> Result<Vec<u8>, SnapshotError> {
    let mut writer = Writer::new(KIND, 1);
    writer.u8(3);
    writer.u16(500);
    writer.u32(70_000);
    writer.u64(1 << 40);
    writer.i64(-9);
    writer.bool(true);
    writer.finish()
}

#[test]
fn fields_come_back_as_written() -> Result<(), SnapshotError> {
    let bytes = sample()?;
    let mut reader = Reader::open(&bytes, KIND, 1, 1024)?;
    assert_eq!(reader.version(), 1);
    assert_eq!(
        (
            reader.u8()?,
            reader.u16()?,
            reader.u32()?,
            reader.u64()?,
            reader.i64()?,
            reader.bool()?
        ),
        (3, 500, 70_000, 1 << 40, -9, true)
    );
    reader.end()
}

#[test]
fn a_damaged_or_foreign_record_is_refused_before_any_field() -> Result<(), SnapshotError> {
    let bytes = sample()?;
    let mut flipped = bytes.clone();
    if let Some(last) = flipped.last_mut() {
        *last ^= 1;
    }
    let refusal =
        |bytes: &[u8], kind, newest, limit| Reader::open(bytes, kind, newest, limit).err();
    assert_eq!(
        refusal(&flipped, KIND, 1, 1024),
        Some(SnapshotError::Damaged)
    );
    assert_eq!(
        refusal(&bytes, KIND + 1, 1, 1024),
        Some(SnapshotError::WrongKind)
    );
    assert_eq!(refusal(&bytes, KIND, 1, 8), Some(SnapshotError::TooLarge));
    assert_eq!(
        refusal(&bytes[..bytes.len() - 1], KIND, 1, 1024),
        Some(SnapshotError::Truncated)
    );
    assert_eq!(
        refusal(&bytes[1..], KIND, 1, 1024),
        Some(SnapshotError::BadMagic)
    );
    let mut newer = Writer::new(KIND, 2);
    newer.u8(1);
    assert_eq!(
        refusal(&newer.finish()?, KIND, 1, 1024),
        Some(SnapshotError::Version)
    );
    Ok(())
}

#[test]
fn fields_past_the_end_and_leftovers_are_refused() -> Result<(), SnapshotError> {
    let mut writer = Writer::new(KIND, 1);
    writer.u8(1);
    let bytes = writer.finish()?;
    let mut reader = Reader::open(&bytes, KIND, 1, 1024)?;
    assert_eq!(reader.u32(), Err(SnapshotError::Truncated));
    let reader = Reader::open(&bytes, KIND, 1, 1024)?;
    assert_eq!(reader.end(), Err(SnapshotError::Trailing));
    Ok(())
}
