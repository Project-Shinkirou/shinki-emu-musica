//! Shared 48 kHz stereo mixer quantum and voice meter cadence.
pub(crate) const SAMPLES: usize = 512 * 2;
#[derive(Default)]
pub(crate) struct MixClock(u8);
impl MixClock {
    pub(crate) fn render(
        &mut self,
        samples: &mut [f32],
        suspended: bool,
        mix: impl FnOnce(&mut [f32]),
    ) -> bool {
        samples.fill(0.0);
        if suspended {
            return false;
        }
        mix(samples);
        self.0 = (self.0 + 1) % 3;
        self.0 == 0
    }
}
