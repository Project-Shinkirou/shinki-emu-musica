//! Common startup after the provider has prepared content and a render target.
use super::types::{OpenRequest, OpenResponse};
use super::*;

pub(crate) struct Prepared {
    pub(crate) archive: Arc<SessionAssets>,
    pub(crate) vm: MusicaVm,
    pub(crate) scene: Scene,
    pub(crate) audio_preferences: crate::audio::AudioPreferences,
    pub(crate) progress_in_background: bool,
    pub(crate) text_shadow: bool,
    pub(crate) title_launch: bool,
    pub(crate) logical_width: u32,
    pub(crate) logical_height: u32,
    pub(crate) raster_width: u32,
    pub(crate) raster_height: u32,
    pub(crate) primary_encoding: crate::ScriptEncoding,
    pub(crate) native: SessionFiles,
    pub(crate) cache_directory: Option<Arc<Path>>,
}

impl Prepared {
    pub(crate) fn finish(
        self,
        request: OpenRequest,
        replacement: Option<crate::native::text::TextBridge>,
        lease: SessionLease,
    ) -> SessionResult<(OpenResponse, MusicaSession)> {
        let Self {
            archive,
            mut vm,
            mut scene,
            audio_preferences,
            progress_in_background,
            text_shadow,
            title_launch,
            logical_width,
            logical_height,
            raster_width,
            raster_height,
            primary_encoding,
            native,
            cache_directory,
        } = self;
        let focused = request.initial_window.focused;
        let visible = request.initial_window.visible;
        if let Some(service) = &replacement {
            service.check_cancelled()?;
        }
        scene.set_text_shadow(text_shadow);
        if title_launch {
            vm.begin_title_launch()
                .map_err(|_| error("SHINKI_EMU_MUSICA_TITLE", "title session cannot start"))?;
            scene.render_title(
                vm.title()
                    .map_err(|_| error("SHINKI_EMU_MUSICA_TITLE", "no unlocked title variant"))?,
                None,
            )?;
        } else {
            scene.render(vm.state(), None, None)?;
        }
        if let Some(service) = &replacement {
            service.check_cancelled()?;
        }
        #[cfg(not(any(target_os = "emscripten", target_env = "ohos")))]
        let audio = {
            let null_device = request.configuration.iter().any(|entry| {
                entry.id == "headless_audio_device"
                    && matches!(&entry.value, shinki_emu_sdk::runtime::ConfigValue::Enum(id) if id == "nullaudiodevice")
            });
            Audio::start_with_device(archive.clone(), request.audio_output, null_device)?
        };
        #[cfg(any(target_os = "emscripten", target_env = "ohos"))]
        let audio = Audio::start(archive.clone(), request.audio_output)?;
        audio.set_preferences(audio_preferences)?;
        audio.suspend(!visible || (!focused && !progress_in_background))?;
        if let Some(service) = &replacement {
            service.check_cancelled()?;
        }
        let info = FrameInfo {
            width: raster_width,
            height: raster_height,
            logical_width,
            logical_height,
            stride: raster_width
                .checked_mul(4)
                .ok_or_else(|| error("SHINKI_EMU_MUSICA_FRAME_SIZE", "frame stride overflows"))?,
            format: FrameFormat::Rgba8Srgb {
                alpha: FrameAlpha::Ignored,
            },
            rows: FrameRowOrder::TopToBottom,
        };
        let response = OpenResponse {
            frame: info,
            audio_format: Some(crate::audio::FORMAT),
        };
        response.validate()?;
        let mut session = MusicaSession::new(
            info,
            request.session_epoch,
            archive,
            vm,
            scene,
            audio,
            replacement,
            lease,
            focused,
            visible,
            progress_in_background,
            primary_encoding,
            native,
            cache_directory,
        );
        session.sync_read_flags()?;
        tracing::info!(event = "shinki.emu.musica.session.open");
        Ok((response, session))
    }
}
