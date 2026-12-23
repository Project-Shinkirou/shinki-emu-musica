//! Worker-local audio. Commands run in the session turn that issued them.
//! No device, startup rendezvous, blocking reply, or worker join.
use super::*;
use crate::session::portable::Pcm;
use std::cell::RefCell;

pub(crate) struct Audio {
    playback: RefCell<Playback>,
    output: Option<Pcm>,
    archive: Arc<MusicaMountedVfs>,
    stop: Arc<AtomicBool>,
    voice_level: AtomicU32,
    backpressured: bool,
}

impl Audio {
    pub fn start(archive: Arc<MusicaMountedVfs>, output: Option<Pcm>) -> SessionResult<Self> {
        let output = output.ok_or_else(|| {
            error(
                "SHINKI_EMU_MUSICA_AUDIO_OUTPUT",
                "48 kHz host audio with playback receipts is required",
            )
        })?;
        Ok(Self {
            playback: RefCell::new(Playback::new()?),
            output: Some(output),
            archive,
            stop: Arc::new(AtomicBool::new(false)),
            voice_level: AtomicU32::new(u32::MAX),
            backpressured: false,
        })
    }

    pub fn check(&self) -> SessionResult<()> {
        if self.stop.load(Ordering::Acquire) || self.output.is_none() {
            return Err(cancelled_error());
        }
        Ok(())
    }

    fn state(&self) -> SessionResult<std::cell::RefMut<'_, Playback>> {
        self.check()?;
        self.playback
            .try_borrow_mut()
            .map_err(|_| error("SHINKI_EMU_MUSICA_AUDIO_STATE", "reentrant audio operation"))
    }

    pub fn apply(&self, commands: Vec<MusicaAudioCommand>) -> SessionResult<()> {
        let mut state = self.state()?;
        for command in commands {
            self.check()?;
            state
                .mixer
                .apply(command, &self.archive, &self.stop)?
                .ok_or_else(cancelled_error)?;
        }
        Ok(())
    }

    pub fn set_preferences(&self, preferences: AudioPreferences) -> SessionResult<()> {
        preferences.gains()?;
        self.state()?.mixer.set_preferences(preferences)
    }

    pub fn suspend(&self, value: bool) -> SessionResult<()> {
        self.state()?.suspended = value;
        Ok(())
    }

    pub(crate) fn cancellation_flag(&self) -> Arc<AtomicBool> {
        self.stop.clone()
    }

    pub fn duration(&self, stream: u32) -> SessionResult<Receiver<SessionResult<u32>>> {
        // The session already polls this receiver. Fill it before returning.
        let result = self.state()?.mixer.duration_ms(stream);
        let (tx, rx) = sync_channel(1);
        tx.try_send(result).map_err(|_| {
            error(
                "SHINKI_EMU_MUSICA_AUDIO_STATE",
                "duration reply unavailable",
            )
        })?;
        Ok(rx)
    }

    pub fn voice_level(&self) -> Option<u32> {
        let level = self.voice_level.load(Ordering::Acquire);
        (level != u32::MAX).then_some(level)
    }

    #[cfg(test)]
    pub fn snapshot(&self) -> SessionResult<Vec<SoundSnapshot>> {
        Ok(self.state()?.mixer.snapshot())
    }

    pub fn restore(&self, snapshot: Vec<SoundSnapshot>) -> SessionResult<()> {
        self.state()?
            .mixer
            .restore(snapshot, &self.archive, &self.stop)?
            .ok_or_else(cancelled_error)
    }

    pub(crate) fn pump(&mut self) -> SessionResult<()> {
        self.check()?;
        let playback = self.playback.get_mut();
        if playback.suspended {
            return Ok(());
        }
        let output = self.output.as_mut().ok_or_else(cancelled_error)?;
        let result = output.fill(|pcm| playback.portable_block(pcm, &self.voice_level));
        match result {
            Ok(()) => Ok(()),
            Err(shinki_emu_abi::CAPACITY) => {
                self.backpressured = true;
                Ok(())
            }
            Err(shinki_emu_abi::CANCELLED) => Err(cancelled_error()),
            Err(code) => Err(error(
                "SHINKI_EMU_MUSICA_AUDIO_OUTPUT",
                &format!("host audio status {code}"),
            )),
        }
    }

    pub(crate) fn take_backpressure(&mut self) -> bool {
        std::mem::take(&mut self.backpressured)
    }

    pub fn shutdown(&mut self) -> SessionResult<()> {
        self.stop.store(true, Ordering::Release);
        if let Some(output) = self.output.take() {
            output.cancel();
        }
        Ok(())
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}
