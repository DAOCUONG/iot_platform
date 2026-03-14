// SDT (Swinging Door Trending) compression algorithm

/// Apply SDT compression to a time series
///
/// # Arguments
/// * `events` - Vector of (timestamp, value) pairs sorted by timestamp
/// * `tolerance` - Maximum deviation from linear interpolation before storing
/// * `min_store_sec` - Minimum time interval between stored points
///
/// # Returns
/// Vector of indices of events to store (not the compressed data itself in this simplified version)
pub fn compress_sdt(events: &[(i64, f64)], tolerance: f64, min_store_sec: u32) -> Vec<usize> {
    if events.len() < 2 {
        return events.iter().enumerate().map(|(i, _)| i).collect();
    }

    let mut stored_indices = vec![0]; // Always store first point

    let mut upper_slope = f64::MAX;
    let mut lower_slope = f64::MIN;
    let mut last_stored_idx = 0;
    let mut last_stored_time = events[0].0;
    let last_stored_value = events[0].1;

    for i in 1..events.len() {
        let (current_time, current_value) = events[i];
        let dt = (current_time - last_stored_time) as f64;

        if dt <= 0.0 {
            continue; // Skip out-of-order or duplicate timestamps
        }

        // Calculate instantaneous slope from last stored point
        let slope = (current_value - last_stored_value) / dt;

        // Check if we should store this point based on time interval
        let time_diff = current_time - last_stored_time;
        if time_diff >= min_store_sec as i64 {
            // Time interval exceeded, force store
            stored_indices.push(i);
            upper_slope = f64::MAX;
            lower_slope = f64::MIN;
            last_stored_idx = i;
            last_stored_time = current_time;
            continue;
        }

        // Update the swinging door boundaries
        // Upper door: slope + tolerance/dt
        let upper = slope + tolerance / dt;
        // Lower door: slope - tolerance/dt
        let lower = slope - tolerance / dt;

        upper_slope = upper_slope.min(upper);
        lower_slope = lower_slope.max(lower);

        // Check if current point breaks through the door
        if upper_slope <= lower_slope {
            // Point is outside the swinging door, store the previous point and reset
            stored_indices.push(last_stored_idx);

            // Reset for next segment
            upper_slope = f64::MAX;
            lower_slope = f64::MIN;
            last_stored_idx = i;
            last_stored_time = current_time;
        }
    }

    // Always store the last point
    let last_idx = events.len() - 1;
    if !stored_indices.contains(&last_idx) {
        stored_indices.push(last_idx);
    }

    stored_indices
}

/// Decompress SDT-compressed data (reconstruct approximate values)
///
/// This is a simplified linear interpolation decompressor.
/// For true SDT, you'd need to store the actual slope for each segment.
pub fn decompress_sdt(compressed: &[(i64, f64)]) -> Vec<(i64, f64)> {
    if compressed.len() < 2 {
        return compressed.to_vec();
    }

    let mut result = Vec::new();

    for i in 0..compressed.len() - 1 {
        let (t1, v1) = compressed[i];
        let (t2, v2) = compressed[i + 1];

        result.push((t1, v1));

        // Linear interpolation between stored points
        let dt = (t2 - t1) as f64;
        if dt > 1.0 {
            let dv = v2 - v1;
            let steps = dt as usize;

            for j in 1..steps {
                let interp_t = t1 + j as i64;
                let interp_v = v1 + (dv * j as f64 / dt);
                result.push((interp_t, interp_v));
            }
        }
    }

    // Add last point
    if let Some(last) = compressed.last() {
        result.push(*last);
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sdt_compression() {
        // Create a simple sine wave-like signal
        let events: Vec<(i64, f64)> = (0..100)
            .map(|i| {
                let t = i as i64;
                let v = 50.0 + 10.0 * (t as f64 * 0.1).sin();
                (t, v)
            })
            .collect();

        let compressed = compress_sdt(&events, 1.0, 10);
        println!("Original: {}, Compressed: {} ({}% reduction)",
            events.len(),
            compressed.len(),
            (100.0 * (1.0 - compressed.len() as f64 / events.len() as f64)) as usize
        );

        // Should have significantly fewer points
        assert!(compressed.len() < events.len());
    }

    #[test]
    fn test_decompression() {
        let events = vec![
            (0, 10.0),
            (10, 20.0),
            (20, 30.0),
            (30, 25.0),
            (40, 20.0),
        ];

        let compressed_idx = compress_sdt(&events, 2.0, 5);
        let compressed: Vec<(i64, f64)> = compressed_idx.iter().map(|&i| events[i]).collect();

        let decompressed = decompress_sdt(&compressed);

        // Decompressed should have more points than compressed
        assert!(decompressed.len() >= compressed.len());
    }
}