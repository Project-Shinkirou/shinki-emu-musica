//! One bounded scheduling decision per host turn. No wall clock, channel,
//! graphics device or audio thread belongs to this state.
use shinki_emu_abi as abi;
use std::sync::Arc;

/// Host retains the current frame. Older leases can outlive a publication.
pub(crate) struct Published {
    pub(crate) pixels: Arc<[u8]>,
    pub(crate) generation: u64,
    pub(crate) timestamp_ns: u64,
}

impl Published {
    pub(crate) fn publish(
        &mut self,
        pixels: &Arc<[u8]>,
        now: impl FnOnce() -> u64,
    ) -> Result<(), abi::Status> {
        if !Arc::ptr_eq(pixels, &self.pixels) {
            let next = self.generation.checked_add(1).ok_or(abi::INVALID_STATE)?;
            *self = Self {
                pixels: pixels.clone(),
                generation: next,
                timestamp_ns: now(),
            };
        }
        Ok(())
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum Turn {
    Idle,
    Pause(bool),
    Advance(u64),
    Retry,
    RetryWindow,
    Unsupported,
}

pub(crate) struct Driver {
    failed: bool,
    paused: bool,
    finished: bool,
}

impl Driver {
    pub(crate) fn new(paused: bool) -> Self {
        Self {
            failed: false,
            paused,
            finished: false,
        }
    }

    pub(crate) fn status(&self) -> u32 {
        if self.failed {
            abi::SESSION_FAILED
        } else if self.finished {
            abi::SESSION_FINISHED
        } else if self.paused {
            abi::SESSION_PAUSED
        } else {
            abi::SESSION_RUNNING
        }
    }

    pub(crate) fn paused(&self) -> bool {
        self.paused
    }
    pub(crate) fn failed(&self) -> bool {
        self.failed
    }
    pub(crate) fn fail(&mut self) {
        self.failed = true;
    }
    pub(crate) fn complete(&mut self, finished: Option<bool>) {
        self.failed = false;
        if let Some(done) = finished {
            self.finished = done;
        }
    }

    pub(crate) fn control(&mut self, code: u32, pending_window: bool) -> Turn {
        match code {
            abi::CONTROL_PAUSE | abi::CONTROL_RESUME => {
                self.paused = code == abi::CONTROL_PAUSE;
                Turn::Pause(self.paused || self.failed)
            }
            abi::CONTROL_RETRY if pending_window => Turn::RetryWindow,
            abi::CONTROL_RETRY => Turn::Retry,
            _ => Turn::Unsupported,
        }
    }

    pub(crate) fn tick(&self, elapsed: u64) -> Turn {
        if self.status() == abi::SESSION_RUNNING {
            Turn::Advance(elapsed)
        } else {
            Turn::Idle
        }
    }

    pub(crate) fn input(&mut self, elapsed: u64, suspended: Option<bool>, restore: bool) -> Turn {
        if self.finished {
            return Turn::Idle;
        }
        if let Some(paused) = suspended {
            self.paused = paused;
        }
        if self.failed && !restore {
            return Turn::Idle;
        }
        Turn::Advance(if self.failed || self.paused {
            0
        } else {
            elapsed
        })
    }
}

/// Browser timestamps are absolute nanoseconds. Reset after a pause, restore,
/// or a background gap outside Musica's one-second catch-up budget.
#[cfg(any(test, target_os = "emscripten"))]
#[derive(Default)]
pub(crate) struct TurnClock(Option<u64>);
#[cfg(any(test, target_os = "emscripten"))]
impl TurnClock {
    pub(crate) fn elapsed(&mut self, now: u64) -> u64 {
        self.0
            .replace(now)
            .and_then(|prev| now.checked_sub(prev))
            .filter(|ns| *ns <= 1_000_000_000)
            .unwrap_or(0)
    }
    pub(crate) fn reset(&mut self) {
        self.0 = None;
    }
}

#[test]
fn browser_clock_never_replays_pauses_or_long_background_gaps() {
    let mut clock = TurnClock::default();
    assert_eq!(clock.elapsed(9_000_000_000), 0);
    assert_eq!(clock.elapsed(9_016_000_000), 16_000_000);
    assert_eq!(clock.elapsed(9_016_000_000), 0);
    clock.reset();
    assert_eq!(clock.elapsed(9_700_000_000), 0);
    assert_eq!(clock.elapsed(5), 0);
    assert_eq!(clock.elapsed(1_000_000_006), 0);
    assert_eq!(clock.elapsed(1_000_000_009), 3);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn publication_preserves_leases_and_rejects_generation_wrap() {
        let lease: Arc<[u8]> = Arc::from([1, 2, 3, 255]);
        let next: Arc<[u8]> = Arc::from([4, 5, 6, 255]);
        let mut frame = Published {
            pixels: lease.clone(),
            generation: 1,
            timestamp_ns: 0,
        };
        frame.publish(&lease, || panic!("unchanged frame")).unwrap();
        frame.publish(&next, || 42).unwrap();
        assert_eq!((frame.generation, frame.timestamp_ns), (2, 42));
        assert_eq!(lease[0], 1);
        frame.generation = u64::MAX;
        assert_eq!(frame.publish(&lease, || 99), Err(abi::INVALID_STATE));
        assert!(Arc::ptr_eq(&frame.pixels, &next));
        assert_eq!(frame.timestamp_ns, 42);
    }
    #[test]
    fn pause_input_and_terminal_state() {
        let mut d = Driver::new(true);
        assert_eq!(d.tick(99), Turn::Idle);
        assert_eq!(d.input(99, None, false), Turn::Advance(0));
        assert_eq!(d.input(10, Some(false), false), Turn::Advance(10));
        assert_eq!(d.tick(17), Turn::Advance(17));
        d.complete(Some(true));
        assert_eq!(d.control(abi::CONTROL_PAUSE, false), Turn::Pause(true));
        assert_eq!(d.control(abi::CONTROL_RESUME, false), Turn::Pause(false));
        assert_eq!(d.status(), abi::SESSION_FINISHED);
        assert_eq!(d.input(42, Some(true), true), Turn::Idle);
        assert!(!d.paused());
    }
    #[test]
    fn failure_gates_gameplay_but_allows_restore_and_window_retry() {
        let mut d = Driver::new(false);
        d.fail();
        assert!(d.failed());
        assert_eq!(d.control(abi::CONTROL_RESUME, false), Turn::Pause(true));
        assert_eq!(d.input(10, None, false), Turn::Idle);
        assert_eq!(d.input(10, None, true), Turn::Advance(0));
        assert_eq!(d.control(abi::CONTROL_RETRY, true), Turn::RetryWindow);
        assert_eq!(d.control(abi::CONTROL_RETRY, false), Turn::Retry);
        assert_eq!(d.control(u32::MAX, false), Turn::Unsupported);
        d.complete(None);
        assert_eq!(d.status(), abi::SESSION_RUNNING);
    }
}
