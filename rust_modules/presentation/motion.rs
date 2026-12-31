//! The arithmetic of the camera shake, free of engine types.

/// Lens offset of a shake with `left` of its `duration` still to run.
pub fn shake_offset(amplitude: f64, frequency: f64, left: f64, duration: f64) -> (f64, f64) {
    if left <= 0.0 || duration <= 0.0 {
        return (0.0, 0.0);
    }
    let fade = amplitude * (left / duration).min(1.0);
    let phase = (duration - left).max(0.0) * frequency * std::f64::consts::TAU;
    (fade * phase.cos(), fade * phase.sin())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shake_stays_within_its_amplitude_and_ends_at_rest() {
        let (x, y) = shake_offset(0.1, 30.0, 0.1, 0.2);
        assert!(x.abs() <= 0.05 && y.abs() <= 0.05);
        assert_eq!(shake_offset(0.1, 30.0, 0.0, 0.2), (0.0, 0.0));
        assert_eq!(shake_offset(0.1, 30.0, 0.1, 0.0), (0.0, 0.0));
    }
}
