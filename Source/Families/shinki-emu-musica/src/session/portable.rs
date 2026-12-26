//! Session-scoped, nonblocking host services. Never move these tables onto
//! the native audio thread or keep them after the owning host closes.
use crate::audio::block::{MixClock, SAMPLES};
use abi::{AudioOutputV1, AudioProgressV1, Bytes, FileTreeV1, Status};
use shinki_emu_abi as abi;
type Result<T> = std::result::Result<T, Status>;
fn check(status: Status) -> Result<()> {
    if status == abi::OK {
        Ok(())
    } else {
        Err(status)
    }
}

pub(crate) struct Services {
    tree: FileTreeV1,
    pub(crate) commit: Option<abi::FileCommitV1>,
    pub(crate) audio: Option<Pcm>,
}
impl Services {
    /// # Safety
    /// The host must supply readable service tables with contexts valid
    /// through the final call. Drop before returning from close or failed open.
    pub(crate) unsafe fn open(req: *const abi::OpenRequest) -> Result<Self> {
        let tree = unsafe { FileTreeV1::from_request(req) }?.ok_or(abi::UNSUPPORTED)?;
        let audio = unsafe { AudioOutputV1::from_request(req) }?.map(Pcm::new);
        let commit = unsafe { abi::FileCommitV1::from_request(req) }?;
        Ok(Self {
            tree,
            audio,
            commit,
        })
    }

    #[cfg(target_os = "emscripten")]
    pub(super) fn child(&self, dir: &str, index: u32) -> Result<Option<(String, u64, bool)>> {
        let mut buf = [0u8; 1024];
        let (mut n, mut size, mut kind) = (0, 0, 0);
        let entry = self.tree.entry.ok_or(abi::UNSUPPORTED)?;
        // SAFETY: session-owned table, UTF-8 path and all outputs live through this call.
        let status = unsafe {
            entry(
                self.tree.context,
                Bytes::new(dir.as_bytes()),
                index,
                buf.as_mut_ptr(),
                buf.len(),
                &mut n,
                &mut size,
                &mut kind,
            )
        };
        if status == abi::NO_MATCH {
            return Ok(None);
        }
        check(status)?;
        let name = std::str::from_utf8(buf.get(..n).ok_or(abi::INVALID_STATE)?)
            .map_err(|_| abi::INVALID_ARGUMENT)?;
        if !matches!(kind, 1 | 2)
            || matches!(name, "" | "." | "..")
            || name.contains(['/', '\\', ':', '\0'])
        {
            return Err(abi::INVALID_ARGUMENT);
        }
        Ok(Some((name.to_owned(), size, kind == 2)))
    }

    /// One host call. The caller schedules another turn on a short read.
    pub(crate) fn read_at(&self, path: &str, offset: u64, dst: &mut [u8]) -> Result<usize> {
        let mut n = 0;
        let limit = dst.len().min(1 << 20);
        let read = self.tree.read_at.ok_or(abi::UNSUPPORTED)?;
        check(unsafe {
            read(
                self.tree.context,
                Bytes::new(path.as_bytes()),
                offset,
                dst.as_mut_ptr(),
                limit,
                &mut n,
            )
        })?;
        if n > limit {
            return Err(abi::INVALID_STATE);
        }
        Ok(n)
    }

    /// A single overlay mutation. Never substitute this for atomic rename.
    pub(crate) fn save(&self, path: &str, bytes: Option<&[u8]>) -> Result<()> {
        let name = Bytes::new(path.as_bytes());
        let ctx = self.tree.context;
        check(match bytes {
            Some(data) => unsafe {
                self.tree.write.ok_or(abi::UNSUPPORTED)?(ctx, name, Bytes::new(data))
            },
            None => unsafe { self.tree.remove.ok_or(abi::UNSUPPORTED)?(ctx, name) },
        })
    }

    pub(crate) fn flush_files(&self) -> Result<()> {
        check(unsafe { self.tree.flush.ok_or(abi::UNSUPPORTED)?(self.tree.context) })
    }
}

pub(crate) struct Pcm {
    output: AudioOutputV1,
    buffer: [f32; SAMPLES],
    clock: MixClock,
    pending: bool,
    meter_due: bool,
}
impl Pcm {
    fn new(output: AudioOutputV1) -> Self {
        Self {
            output,
            buffer: [0.; SAMPLES],
            clock: MixClock::default(),
            pending: false,
            meter_due: false,
        }
    }
    pub(crate) fn progress(&self) -> Result<AudioProgressV1> {
        let mut p = AudioProgressV1::default();
        check(unsafe {
            self.output.progress.ok_or(abi::UNSUPPORTED)?(self.output.context, &mut p)
        })?;
        if p.played_frames > p.accepted_frames {
            return Err(abi::INVALID_STATE);
        }
        Ok(p)
    }
    /// Keep at most four blocks ahead of the actual playhead. Bound work
    /// independently of receipts so one host call always returns promptly.
    pub(crate) fn fill(
        &mut self,
        mut submit: impl FnMut(&mut Self) -> Result<AudioProgressV1>,
    ) -> Result<()> {
        const BLOCK: u64 = (SAMPLES / 2) as u64;
        let mut p = self.progress()?;
        for _ in 0..4 {
            if p.accepted_frames - p.played_frames > 3 * BLOCK {
                break;
            }
            p = submit(self)?;
        }
        Ok(())
    }

    /// CAPACITY leaves this exact block queued for a later turn. The caller
    /// must not advance the mixer a second time. Success reports meter cadence.
    pub(crate) fn pump(&mut self, mix: impl FnOnce(&mut [f32])) -> Result<bool> {
        if !self.pending {
            self.meter_due = self.clock.render(&mut self.buffer, false, mix);
            self.pending = true;
        }
        let ctx = self.output.context;
        check(unsafe {
            self.output.write.ok_or(abi::UNSUPPORTED)?(ctx, self.buffer.as_ptr(), SAMPLES / 2)
        })?;
        self.pending = false;
        check(unsafe { self.output.flush.ok_or(abi::UNSUPPORTED)?(ctx) })?;
        Ok(self.meter_due)
    }
    pub(crate) fn cancel(self) {
        if let Some(cancel) = self.output.cancel {
            unsafe { cancel(self.output.context) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::c_void;
    #[derive(Default)]
    struct Host {
        writes: usize,
        first: f32,
        cancelled: bool,
    }
    unsafe extern "C" fn write(ctx: *mut c_void, data: *const f32, n: usize) -> Status {
        let host = unsafe { &mut *ctx.cast::<Host>() };
        if n != 512 {
            return abi::INVALID_ARGUMENT;
        }
        host.writes += 1;
        host.first = unsafe { *data };
        if host.writes == 1 {
            abi::CAPACITY
        } else {
            abi::OK
        }
    }
    unsafe extern "C" fn flush(_: *mut c_void) -> Status {
        abi::OK
    }
    unsafe extern "C" fn cancel(ctx: *mut c_void) {
        unsafe {
            (*ctx.cast::<Host>()).cancelled = true;
        }
    }
    #[test]
    fn backpressure_preserves_pcm_and_meter_phase() {
        let mut host = Host::default();
        let mut out = Pcm::new(AudioOutputV1 {
            header: AudioOutputV1::HEADER,
            context: (&raw mut host).cast(),
            write: Some(write),
            flush: Some(flush),
            cancel: Some(cancel),
            progress: None,
        });
        assert_eq!(out.pump(|buf| buf[0] = 0.25), Err(abi::CAPACITY));
        assert_eq!(out.pump(|_| panic!("mixed twice")), Ok(false));
        assert_eq!(host.first, 0.25);
        assert_eq!(out.pump(|_| {}), Ok(false));
        assert_eq!(host.first, 0.);
        assert_eq!(out.pump(|_| {}), Ok(true));
        out.cancel();
        assert!(host.cancelled);
    }
    #[test]
    fn receipts_bound_refill_and_no_progress_does_not_spin() {
        unsafe extern "C" fn progress(ctx: *mut c_void, p: *mut AudioProgressV1) -> Status {
            unsafe { *p = (*ctx.cast::<std::cell::Cell<AudioProgressV1>>()).get() };
            abi::OK
        }
        let receipt = std::cell::Cell::new(AudioProgressV1::default());
        let mut out = Pcm::new(AudioOutputV1 {
            header: AudioOutputV1::HEADER,
            context: (&raw const receipt).cast_mut().cast(),
            write: None,
            flush: None,
            cancel: None,
            progress: Some(progress),
        });
        let mut blocks = 0;
        out.fill(|pcm| {
            blocks += 1;
            pcm.progress()
        })
        .unwrap();
        assert_eq!(blocks, 4);
        receipt.set(AudioProgressV1 {
            accepted_frames: 2048,
            played_frames: 0,
        });
        out.fill(|_| panic!("would mix ahead of the device"))
            .unwrap();
        receipt.set(AudioProgressV1 {
            played_frames: 512,
            ..receipt.get()
        });
        out.fill(|pcm| {
            receipt.set(AudioProgressV1 {
                accepted_frames: receipt.get().accepted_frames + 512,
                ..receipt.get()
            });
            pcm.progress()
        })
        .unwrap();
        assert_eq!(receipt.get().accepted_frames, 2560);
        receipt.set(AudioProgressV1 {
            played_frames: 3000,
            ..receipt.get()
        });
        assert_eq!(out.fill(|_| unreachable!()), Err(abi::INVALID_STATE));
    }

    #[test]
    fn pause_silences_recycled_buffers_without_advancing_meter() {
        let mut clock = MixClock::default();
        let mut buffer = [1.; SAMPLES];
        assert!(!clock.render(&mut buffer, true, |_| panic!("mixed while suspended")));
        assert_eq!(buffer, [0.; SAMPLES]);
        for due in [false, false, true] {
            assert_eq!(clock.render(&mut buffer, false, |_| {}), due);
        }
    }
}
