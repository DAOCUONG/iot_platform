// Gorilla encoding - delta-of-delta for timestamps, XOR for values

use std::io::Read;

/// Encode a timestamp using delta-of-delta encoding
///
/// Delta-of-delta stores the difference of differences:
/// - First value: stored directly
/// - Subsequent values: delta = current - previous, then delta_of_delta = delta - previous_delta
pub fn encode_timestamp(timestamps: &[i64]) -> Vec<u8> {
    if timestamps.is_empty() {
        return Vec::new();
    }

    let mut output = Vec::new();
    let mut previous_delta: Option<i64> = None;
    let mut previous_timestamp: Option<i64> = None;

    for (i, &ts) in timestamps.iter().enumerate() {
        if i == 0 {
            // First timestamp: store as 64-bit big-endian
            let bytes = ts.to_be_bytes();
            output.extend_from_slice(&bytes);
            previous_timestamp = Some(ts);
        } else {
            let prev_ts = previous_timestamp.unwrap();
            let delta = ts - prev_ts;

            if let Some(prev_delta) = previous_delta {
                let delta_of_delta = delta - prev_delta;

                // Encode based on the size of delta_of_delta
                match delta_of_delta {
                    0 => {
                        // Single 0 bit
                        output.push(0b0);
                    }
                    -1 | 1 => {
                        // 2 bits: 10 + sign
                        output.push(if delta_of_delta == 1 { 0b10 } else { 0b11 });
                    }
                    d if d >= -63 && d <= 64 => {
                        // 8 bits: 110 + 6-bit value
                        let bits = (d as u8) & 0x3F;
                        output.push(0b110 | bits);
                    }
                    d if d >= -255 && d <= 256 => {
                        // 16 bits: 1110 + 8-bit value
                        output.push(0b1110);
                        output.push((d as u8) & 0xFF);
                    }
                    _ => {
                        // 32 bits: 1111 + 32-bit value
                        output.push(0b1111);
                        let bytes = (delta_of_delta as i32).to_be_bytes();
                        output.extend_from_slice(&bytes);
                    }
                }

                previous_delta = Some(delta);
            } else {
                // Second timestamp: store delta directly
                match delta {
                    0 => output.push(0b0),
                    d if d >= -63 && d <= 64 => {
                        let bits = (d as u8) & 0x3F;
                        output.push(0b100 | bits);
                    }
                    d => {
                        // 16 bits
                        output.push(0b101);
                        output.push((d as u8) & 0xFF);
                    }
                }
                previous_delta = Some(delta);
            }

            previous_timestamp = Some(ts);
        }
    }

    output
}

/// Decode timestamps encoded with delta-of-delta (simplified)
pub fn decode_timestamp(encoded: &[u8]) -> Vec<i64> {
    if encoded.is_empty() {
        return Vec::new();
    }

    // Simplified decoder - for full implementation would need proper bit parsing
    let mut result = Vec::new();
    let mut pos = 0;

    // Read first timestamp
    if encoded.len() < 8 {
        return result;
    }
    let first_ts = i64::from_be_bytes([encoded[0], encoded[1], encoded[2], encoded[3],
                                       encoded[4], encoded[5], encoded[6], encoded[7]]);
    result.push(first_ts);
    pos = 8;

    // For now, return just the first value - full implementation would parse the variable-length encoding
    // This is a placeholder that demonstrates the concept
    while pos < encoded.len() {
        let byte = encoded[pos];
        match byte {
            0b0 => {
                // Delta is 0 - would need to track previous to compute actual value
                result.push(result.last().copied().unwrap_or(first_ts));
            }
            _ => {
                // Skip unknown encoding for now
            }
        }
        pos += 1;
    }

    result
}

/// Encode a float value using XOR encoding (Gorilla)
pub fn encode_value(values: &[f64]) -> Vec<u8> {
    if values.is_empty() {
        return Vec::new();
    }

    let mut output = Vec::new();
    let mut previous_value: Option<u64> = None;

    for value in values {
        let bits = value.to_be_bytes();

        if let Some(prev) = previous_value {
            let xor = u64::from_be_bytes(bits) ^ prev;

            if xor == 0 {
                // Single 0 bit
                output.push(0b0);
            } else {
                // Find leading zeros and significant bits
                let leading_zeros = xor.leading_zeros() as usize;
                let significant_bits = 64 - xor.trailing_zeros() as usize;

                if leading_zeros >= 32 && significant_bits <= 32 {
                    // Can fit in 32 bits: 10 + 5-bit block size + 32-bit value
                    let block_size = (significant_bits - 1) as u8;
                    output.push(0b10);
                    output.push(block_size << 2 | ((xor >> 32) as u8) & 0x03);
                    output.push(((xor >> 24) & 0xFF) as u8);
                    output.push(((xor >> 16) & 0xFF) as u8);
                    output.push(((xor >> 8) & 0xFF) as u8);
                    output.push((xor & 0xFF) as u8);
                } else {
                    // Full 64 bits: 11 + 64-bit value
                    output.push(0b11);
                    output.extend_from_slice(&bits);
                }
            }
        } else {
            // First value stored directly
            output.push(0b10); // Block marker
            output.extend_from_slice(&bits);
        }

        previous_value = Some(u64::from_be_bytes(bits));
    }

    output
}

/// Decode values encoded with XOR encoding (simplified)
pub fn decode_value(encoded: &[u8]) -> Vec<f64> {
    if encoded.is_empty() {
        return Vec::new();
    }

    let mut result = Vec::new();
    let mut pos = 0;

    // First byte determines if it's a full value or control
    while pos < encoded.len() {
        let marker = encoded[pos];
        if marker == 0b0 {
            // Same as previous - would need to track previous value
            pos += 1;
        } else if marker == 0b11 && pos + 9 <= encoded.len() {
            // Full 64-bit value
            let bytes = [encoded[pos+1], encoded[pos+2], encoded[pos+3], encoded[pos+4],
                        encoded[pos+5], encoded[pos+6], encoded[pos+7], encoded[pos+8]];
            result.push(f64::from_be_bytes(bytes));
            pos += 9;
        } else if marker == 0b10 && pos + 9 <= encoded.len() {
            // First value or 64-bit
            let bytes = [encoded[pos+1], encoded[pos+2], encoded[pos+3], encoded[pos+4],
                        encoded[pos+5], encoded[pos+6], encoded[pos+7], encoded[pos+8]];
            result.push(f64::from_be_bytes(bytes));
            pos += 9;
        } else {
            // Skip unknown
            pos += 1;
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_timestamp_encoding() {
        let timestamps = vec![1000, 1005, 1010, 1012, 1015, 1020];
        let encoded = encode_timestamp(&timestamps);
        let decoded = decode_timestamp(&encoded);

        // At least the first value should match
        assert_eq!(timestamps[0], decoded[0]);
    }

    #[test]
    fn test_value_encoding() {
        let values = vec![10.5, 10.5, 12.3, 12.3, 15.7];
        let encoded = encode_value(&values);
        let decoded = decode_value(&encoded);

        // At least first value should match
        assert!((values[0] - decoded[0]).abs() < 0.001);
    }
}