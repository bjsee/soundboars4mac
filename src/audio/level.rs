//! Loudness measurement for auto-leveling: the gain that brings a decoded sound to
//! [`TARGET_LUFS`] (ITU-R BS.1770 / EBU R128, via `ebur128`).

use ebur128::{EbuR128, Mode};

use super::format::{CHANNELS, SAMPLE_RATE};

/// The loudness every leveled sound is brought to (the streaming-service reference).
pub const TARGET_LUFS: f64 = -14.0;

/// The most a quiet sound is boosted, in dB.
pub const MAX_BOOST_DB: f64 = 12.0;

/// Loudness at or below this is silence (the absolute gate of BS.1770).
const SILENCE_LUFS: f64 = -70.0;

const FRAMES_PER_100_MS: usize = SAMPLE_RATE as usize / 10;

/// The momentary loudness window; shorter sounds are padded with silence to it.
const FRAMES_PER_400_MS: usize = FRAMES_PER_100_MS * 4;

/// The gain in dB that brings interleaved stereo `samples` at [`SAMPLE_RATE`] to [`TARGET_LUFS`],
/// not rounded. Boosts are capped at [`MAX_BOOST_DB`] and never lift the sample peak above
/// 0 dBFS; cuts are unlimited. Silence (and an empty slice) gets `0.0`. Takes one pass over
/// `samples`; run it off the UI and real-time threads.
pub fn gain_db(samples: &[f32]) -> f32 {
    let Some(measured) = measure(samples) else {
        return 0.0;
    };
    let wanted = TARGET_LUFS - measured.loudness;
    if wanted <= 0.0 {
        return wanted as f32;
    }
    let headroom = (-measured.peak_db).max(0.0);
    wanted.min(MAX_BOOST_DB).min(headroom) as f32
}

struct Measured {
    loudness: f64,
    peak_db: f64,
}

/// `None` if the samples are silent.
fn measure(samples: &[f32]) -> Option<Measured> {
    let frames = samples.len() / CHANNELS;
    // `new` only fails for zero or too many channels or an unsupported rate; neither can happen
    // for constant stereo at 48 kHz. The `add_frames_f32` and loudness calls only fail for a
    // wrong mode or a sample count that isn't whole frames, which we exclude.
    let mut meter = EbuR128::new(
        CHANNELS as u32,
        SAMPLE_RATE,
        Mode::I | Mode::M | Mode::SAMPLE_PEAK,
    )
    .ok()?;

    let mut loudest_momentary = f64::NEG_INFINITY;
    for chunk in samples[..frames * CHANNELS].chunks(FRAMES_PER_100_MS * CHANNELS) {
        meter.add_frames_f32(chunk).ok()?;
        loudest_momentary = loudest_momentary.max(meter.loudness_momentary().ok()?);
    }
    if frames < FRAMES_PER_400_MS {
        let padding = vec![0.0; (FRAMES_PER_400_MS - frames) * CHANNELS];
        meter.add_frames_f32(&padding).ok()?;
        loudest_momentary = loudest_momentary.max(meter.loudness_momentary().ok()?);
    }

    let integrated = meter.loudness_global().ok()?;
    let loudness = if integrated.is_finite() && integrated > SILENCE_LUFS {
        integrated
    } else {
        loudest_momentary
    };
    let peak = meter.sample_peak(0).ok()?.max(meter.sample_peak(1).ok()?);
    if !loudness.is_finite() || loudness <= SILENCE_LUFS || peak <= 0.0 {
        return None;
    }
    Some(Measured {
        loudness,
        peak_db: 20.0 * peak.log10(),
    })
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use super::*;

    /// A stereo sine.
    fn sine(freq: f32, amplitude: f32, secs: f32) -> Vec<f32> {
        let frames = (SAMPLE_RATE as f32 * secs) as usize;
        (0..frames)
            .flat_map(|i| {
                let s = amplitude * (TAU * freq * i as f32 / SAMPLE_RATE as f32).sin();
                [s, s]
            })
            .collect()
    }

    fn integrated_loudness(samples: &[f32]) -> f64 {
        let mut meter = EbuR128::new(2, SAMPLE_RATE, Mode::I).unwrap();
        meter.add_frames_f32(samples).unwrap();
        meter.loudness_global().unwrap()
    }

    #[test]
    fn loud_sounds_are_turned_down() {
        let samples = sine(1000.0, 1.0, 3.0);
        let expected = TARGET_LUFS - integrated_loudness(&samples);

        let gain = gain_db(&samples);

        assert!(gain < -2.0, "gain {gain}");
        assert!(
            (f64::from(gain) - expected).abs() < 0.5,
            "gain {gain}, expected {expected}"
        );
    }

    #[test]
    fn quiet_sounds_are_boosted_up_to_the_cap() {
        assert_eq!(gain_db(&sine(1000.0, 0.001, 3.0)), MAX_BOOST_DB as f32);
    }

    #[test]
    fn boosts_never_lift_the_peak_above_full_scale() {
        let mut samples = sine(1000.0, 0.0001, 3.0);
        samples[48_000] = 0.9;

        let gain = gain_db(&samples);

        assert!(gain > 0.0 && gain <= 0.92, "gain {gain}");
    }

    #[test]
    fn short_clips_use_momentary_loudness() {
        let gain = gain_db(&sine(1000.0, 0.5, 0.2));

        assert!(gain.is_finite());
        assert!(gain < 0.0 && gain > -20.0, "gain {gain}");
    }

    #[test]
    fn empty_slices_are_silent() {
        assert_eq!(gain_db(&[]), 0.0);
    }

    #[test]
    fn silence_is_left_alone() {
        assert_eq!(gain_db(&vec![0.0; 2 * 2 * SAMPLE_RATE as usize]), 0.0);
    }
}
