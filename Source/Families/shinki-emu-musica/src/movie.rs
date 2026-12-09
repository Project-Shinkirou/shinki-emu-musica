use crate::{MusicaMountedVfs, MusicaMovieState, audio::Audio, scene::error};
use roukaku_media_core::TextureFrame;
use shinki_emu_sdk::runtime::SessionResult;

#[cfg(feature = "video")]
mod playback;
#[cfg(feature = "video")]
pub(crate) use playback::Movie;

#[cfg(not(feature = "video"))]
pub(crate) struct Movie;
#[cfg(not(feature = "video"))]
impl Movie {
    pub fn open(
        _: &std::sync::Arc<MusicaMountedVfs>,
        _: &MusicaMovieState,
        _: Option<std::sync::Arc<std::path::Path>>,
    ) -> SessionResult<Self> {
        Err(error(
            "SHINKI_EMU_MUSICA_MOVIE_UNAVAILABLE",
            "movie playback requires the video feature",
        ))
    }
    pub fn advance(&mut self, _: &Audio, _: u64, _: bool) -> SessionResult<Option<TextureFrame>> {
        unreachable!()
    }
    pub fn position_us(&self) -> u64 {
        unreachable!()
    }
    pub fn ended(&self) -> bool {
        unreachable!()
    }
    pub fn close(self, _: &Audio) -> SessionResult<()> {
        unreachable!()
    }
}
