use crate::scene::error;
use shinki_emu_sdk::runtime::SessionResult;
use std::sync::atomic::{AtomicBool, Ordering};

static ACTIVE: AtomicBool = AtomicBool::new(false);
pub(crate) struct SessionLease;
impl SessionLease {
    pub(crate) fn acquire() -> SessionResult<Self> {
        ACTIVE
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| {
                error(
                    "SHINKI_EMU_MUSICA_ACTIVE",
                    "a Musica session is already active",
                )
            })?;
        Ok(Self)
    }
}
impl Drop for SessionLease {
    fn drop(&mut self) {
        ACTIVE.store(false, Ordering::Release);
    }
}
