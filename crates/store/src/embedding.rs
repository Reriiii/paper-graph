//! Encodes and decodes the fixed-width SQLite BLOB for passage embeddings.

use crate::db::StoreError;

const COMPONENT_BYTES: usize = size_of::<f32>();

/// Number of components in a passage embedding.
pub const EMBEDDING_DIMS: usize = 512;

/// Byte length of a stored passage embedding.
pub const EMBEDDING_BYTES: usize = EMBEDDING_DIMS * COMPONENT_BYTES;

/// The legacy column and other named spaces use the original width.
pub fn dimensions(model: &str) -> usize {
    if matches!(
        model,
        domain::settings::BGE_M3 | domain::settings::BGE_LARGE
    ) {
        1024
    } else {
        EMBEDDING_DIMS
    }
}

/// Encodes a passage embedding as little-endian `f32` components in order.
///
/// # Errors
///
/// Returns [`StoreError::Corrupt`] if the vector has the wrong length or
/// contains a non-finite component.
pub fn encode(values: &[f32]) -> Result<Vec<u8>, StoreError> {
    encode_named("", values)
}

pub(crate) fn encode_named(model: &str, values: &[f32]) -> Result<Vec<u8>, StoreError> {
    let dims = dimensions(model);
    if values.len() != dims {
        return Err(StoreError::Corrupt {
            what: format!("embedding has {} components, expected {dims}", values.len()),
        });
    }

    let mut blob = Vec::with_capacity(dims * COMPONENT_BYTES);
    for (index, value) in values.iter().enumerate() {
        if !value.is_finite() {
            return Err(StoreError::Corrupt {
                what: format!("embedding has a non-finite component at index {index}"),
            });
        }
        blob.extend_from_slice(&value.to_le_bytes());
    }
    Ok(blob)
}

/// Decodes a passage embedding from its little-endian BLOB.
///
/// # Errors
///
/// Returns [`StoreError::Corrupt`] if the BLOB has the wrong length or
/// contains a non-finite component.
pub fn decode(blob: &[u8]) -> Result<Vec<f32>, StoreError> {
    decode_named("", blob)
}

/// Decode a vector in the selected model space.
///
/// # Errors
/// Returns a corruption error for invalid dimensions or non-finite data.
pub fn decode_named(model: &str, blob: &[u8]) -> Result<Vec<f32>, StoreError> {
    let dims = dimensions(model);
    let bytes = dims * COMPONENT_BYTES;
    if blob.len() != bytes {
        return Err(StoreError::Corrupt {
            what: format!("embedding BLOB has {} bytes, expected {bytes}", blob.len()),
        });
    }

    let (chunks, _) = blob.as_chunks::<COMPONENT_BYTES>();
    let mut values = Vec::with_capacity(dims);
    for (index, chunk) in chunks.iter().enumerate() {
        let value = f32::from_le_bytes(*chunk);
        if !value.is_finite() {
            return Err(StoreError::Corrupt {
                what: format!("embedding BLOB has a non-finite component at index {index}"),
            });
        }
        values.push(value);
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_preserves_finite_components_bit_for_bit() -> Result<(), StoreError> {
        let mut values = [0.5; 512];
        let sample = [-1.5, 0.0, -0.0, f32::from_bits(1), f32::MAX, f32::MIN];
        for (component, value) in values.iter_mut().zip(sample) {
            *component = value;
        }

        let blob = encode(&values)?;
        let decoded = decode(&blob)?;

        assert_eq!(blob.len(), 2048);
        assert_eq!(decoded.len(), values.len());
        for (index, (actual, expected)) in decoded.into_iter().zip(values).enumerate() {
            assert_eq!(actual.to_bits(), expected.to_bits(), "component {index}");
        }
        Ok(())
    }

    #[test]
    fn encode_writes_little_endian_bytes() -> Result<(), StoreError> {
        let blob = encode(&[1.0; EMBEDDING_DIMS])?;

        assert!(blob.starts_with(&[0x00, 0x00, 0x80, 0x3f]));
        Ok(())
    }

    #[test]
    fn encode_rejects_wrong_vector_lengths() {
        for length in [0, 511, 513] {
            let result = encode(&vec![0.0; length]);

            assert!(
                matches!(result, Err(StoreError::Corrupt { .. })),
                "length {length}"
            );
        }
    }

    #[test]
    fn decode_rejects_wrong_blob_lengths() {
        for length in [0, 2047, 2049] {
            let result = decode(&vec![0; length]);

            assert!(
                matches!(result, Err(StoreError::Corrupt { .. })),
                "length {length}"
            );
        }
    }

    #[test]
    fn encode_rejects_non_finite_components() {
        for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut values = [0.0; EMBEDDING_DIMS];
            let [.., last] = &mut values;
            *last = invalid;

            assert!(
                matches!(encode(&values), Err(StoreError::Corrupt { .. })),
                "{invalid}"
            );
        }
    }

    #[test]
    fn decode_rejects_non_finite_components() {
        for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut blob = vec![0; EMBEDDING_BYTES - COMPONENT_BYTES];
            blob.extend_from_slice(&invalid.to_le_bytes());

            assert!(
                matches!(decode(&blob), Err(StoreError::Corrupt { .. })),
                "{invalid}"
            );
        }
    }
}
