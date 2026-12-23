//! Musica preserves its public diagnostic names and retry policy.
pub(crate) use shinki_emu_sdk::native::{ServiceContext, async_text::PendingReplacement};
use shinki_emu_sdk::{
    native::async_text::AsyncTextClient,
    runtime::{SessionError, SessionResult},
};
#[derive(Clone)]
pub(crate) struct TextBridge(pub(crate) AsyncTextClient);
fn diagnostic(mut e: SessionError) -> SessionError {
    if let Some(code) = e.code.strip_prefix("SDK_") {
        e.code = format!("SHINKI_EMU_MUSICA_{code}");
    }
    e
}
impl TextBridge {
    pub fn invalidate(&self) {
        self.0.invalidate()
    }
    pub fn check_cancelled(&self) -> SessionResult<()> {
        self.0.check_cancelled().map_err(diagnostic)
    }
    pub fn submit(&self, id: u64, source: &[(u32, &str)]) -> SessionResult<PendingReplacement> {
        self.0.submit(id, source).map_err(diagnostic)
    }
    pub fn poll(&self, pending: &mut PendingReplacement) -> SessionResult<Option<Vec<String>>> {
        self.0.poll(pending).map_err(diagnostic)
    }
    pub fn skip(&self, id: u64) {
        self.0.skip(id)
    }
}
