use super::*;
use crate::session::driver::{Driver, Turn};
use crate::session::types::OpenRequest;
use shinki_emu_sdk::runtime::{RuntimeStatus, WindowState};
use std::{
    path::Path,
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::{Duration, Instant},
};

pub(super) struct Launch {
    pub path: String,
    pub configuration: Vec<shinki_emu_sdk::runtime::ConfigEntry>,
    pub render_extent: abi::Extent,
    pub window: abi::WindowState,
    pub replacement: Option<text::TextBridge>,
    #[cfg(not(target_os = "emscripten"))]
    pub gpu_host: Option<GpuSceneHost>,
    #[cfg(not(target_os = "emscripten"))]
    pub cache_directory: Option<Arc<Path>>,
}
#[cfg(not(target_os = "emscripten"))]
pub(super) fn run(
    graphics_owner: owner::GraphicsOwner,
    launch: Launch,
    services: Arc<text::ServiceContext>,
    commands: Receiver<Command>,
    ready: &SyncSender<Result<Arc<Shared>, Failure>>,
) -> Result<(), Failure> {
    let Launch {
        path,
        configuration,
        render_extent,
        window,
        replacement,
        gpu_host,
        cache_directory,
    } = launch;
    let request = OpenRequest {
        game_path: path,
        session_epoch: services.session,
        configuration,
        initial_window: WindowState {
            width: window.drawable_width,
            height: window.drawable_height,
            focused: window.focused != 0,
            visible: window.suspended == 0,
        },
        #[cfg(target_env = "ohos")]
        audio_output: Some(Box::new(shinki_emu_sdk::runtime::OhosAudioOutput::default())),
        #[cfg(not(target_env = "ohos"))]
        audio_output: None,
    };
    let (_, session) = {
        let mut owner = graphics_owner.lock().map_err(|_| invalid(abi::PANICKED))?;
        owner.open_native_session(
            request,
            render_extent,
            replacement,
            gpu_host,
            cache_directory,
        )?
    };
    serve(session, window.suspended != 0, services, commands, ready)
}
#[cfg(target_os = "emscripten")]
pub(super) mod cooperative;

fn publish(
    session: &mut crate::session::MusicaSession,
    suspended: bool,
    services: &Arc<text::ServiceContext>,
) -> Result<Arc<Shared>, Failure> {
    if suspended {
        session.native_pause(true)?;
    }
    let (info, pixels) = session.native_frame();
    let info = abi::SurfaceInfo {
        kind: abi::SURFACE_CPU,
        pixel_format: abi::PIXEL_RGBA8,
        color: abi::COLOR_SRGB,
        alpha: abi::ALPHA_IGNORED,
        rows: abi::ROWS_TOP_DOWN,
        logical: abi::Extent {
            width: info.logical_width,
            height: info.logical_height,
        },
        raster: abi::Extent {
            width: info.width,
            height: info.height,
        },
        stride: u64::from(info.stride),
    };
    info.validate().map_err(invalid)?;
    let canvas = shinki_emu_sdk::StageCanvas::new(
        roukaku_media_core::Extent2D {
            width: info.logical.width,
            height: info.logical.height,
        },
        roukaku_media_core::Extent2D {
            width: info.raster.width,
            height: info.raster.height,
        },
    )
    .map_err(|cause| {
        Failure::new(
            abi::CORE_ERROR,
            "SHINKI_EMU_MUSICA_CANVAS",
            cause.to_string(),
        )
    })?;
    let shared = Arc::new(Shared {
        services: services.clone(),
        audio_stop: session.native_audio_cancellation(),
        surface: info,
        cpu: pixels.map(|pixels| CpuFrames {
            latest: Mutex::new(Published {
                pixels: pixels.clone(),
                generation: 1,
                timestamp_ns: 0,
            }),
            leases: Arc::new(AtomicUsize::new(0)),
        }),
        state: Mutex::new(abi::SessionState {
            state: abi::SESSION_RUNNING,
            flags: 0,
            context_epoch: 1,
            output_epoch: 1,
            error: abi::Error::default(),
        }),
        canvas,
    });
    Ok(shared)
}

/// Publishes the opened session to the C boundary and drives it until cancel.
#[cfg(not(target_os = "emscripten"))]
pub(super) fn serve(
    mut session: crate::session::MusicaSession,
    suspended: bool,
    services: Arc<text::ServiceContext>,
    commands: Receiver<Command>,
    ready: &SyncSender<Result<Arc<Shared>, Failure>>,
) -> Result<(), Failure> {
    let shared = publish(&mut session, suspended, &services)?;
    if ready.send(Ok(shared.clone())).is_err() {
        shared.cancel();
    }
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        pump(&mut session, &shared, commands)
    }));
    if let Ok(Err(cause)) = &result {
        fail(&shared, cause, false);
    }
    if result.is_err() {
        fail(
            &shared,
            &Failure::new(
                abi::PANICKED,
                "SHINKI_EMU_MUSICA_WORKER_PANIC",
                "native scheduler panicked",
            ),
            false,
        );
        services.cancel();
    }
    // Invalidate first, then close every media/audio owner even after failure.
    services.invalidate();
    let cleanup = Box::new(session).close().map_err(Failure::from);
    match result {
        Ok(result) => {
            result?;
            cleanup
        }
        Err(_) => Err(Failure::new(
            abi::PANICKED,
            "SHINKI_EMU_MUSICA_WORKER_PANIC",
            "native scheduler panicked",
        )),
    }
}
fn fail(shared: &Shared, cause: &Failure, can_retry: bool) {
    let mut state = shared.state.lock().unwrap_or_else(|e| e.into_inner());
    state.state = abi::SESSION_FAILED;
    state.flags = if can_retry { abi::SESSION_CAN_RETRY } else { 0 };
    state.error = cause.diagnostic();
}
#[cfg(not(target_os = "emscripten"))]
fn pump(
    session: &mut crate::session::MusicaSession,
    shared: &Shared,
    commands: Receiver<Command>,
) -> Result<(), Failure> {
    let started = Instant::now();
    let mut previous = Instant::now();
    let mut scheduler = Scheduler::new(session);
    while !shared.services.is_cancelled() {
        let command = match commands.recv_timeout(Duration::from_millis(8)) {
            Ok(command) => Some(command),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        if shared.services.is_cancelled() {
            break;
        }
        let now = Instant::now();
        let elapsed = now
            .duration_since(previous)
            .as_nanos()
            .min(u128::from(u64::MAX)) as u64;
        previous = now;
        scheduler.step(
            session,
            shared,
            command,
            elapsed,
            || started.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64,
            || previous = Instant::now(),
        )?;
    }
    Ok(())
}

struct Scheduler {
    driver: Driver,
    pending_window: Option<(u64, shinki_emu_sdk::runtime::WindowCommand)>,
    window_sequence: u64,
}

impl Scheduler {
    fn new(session: &crate::session::MusicaSession) -> Self {
        Self {
            driver: Driver::new(session.native_suspended()),
            pending_window: None,
            window_sequence: 0,
        }
    }

    /// One turn, without waiting or reading a platform clock.
    fn step(
        &mut self,
        session: &mut crate::session::MusicaSession,
        shared: &Shared,
        command: Option<Command>,
        elapsed: u64,
        timestamp: impl FnOnce() -> u64,
        mut reset: impl FnMut(),
    ) -> Result<(), Failure> {
        let Self {
            driver,
            pending_window,
            window_sequence,
        } = self;
        let turn = match &command {
            Some(Command::Control(code)) => driver.control(*code, pending_window.is_some()),
            Some(Command::Input(events)) => {
                let mut suspended = None;
                let mut restore = false;
                for event in events {
                    match event {
                        RuntimeEvent::WindowSuspended { suspended: value } => {
                            suspended = Some(*value)
                        }
                        RuntimeEvent::Key {
                            code: KeyCode::F9,
                            state: KeyState::Pressed,
                            ..
                        } => restore = true,
                        _ => {}
                    }
                }
                driver.input(elapsed, suspended, restore)
            }
            None => driver.tick(elapsed),
        };
        let recovering = driver.failed();
        let result = match turn {
            Turn::Idle => return Ok(()),
            Turn::Pause(value) => {
                if let Err(cause) = session.native_pause(value) {
                    driver.fail();
                    fail(shared, &cause.into(), false);
                }
                if !driver.failed() {
                    shared
                        .state
                        .lock()
                        .map_err(|_| invalid(abi::PANICKED))?
                        .state = driver.status();
                }
                reset();
                return Ok(());
            }
            Turn::Unsupported => return Err(invalid(abi::UNSUPPORTED)),
            Turn::RetryWindow => Ok(None),
            Turn::Retry => session.native_retry().map(Some),
            Turn::Advance(ns) => {
                let events = match &command {
                    Some(Command::Input(events)) => events.as_slice(),
                    _ => &[],
                };
                session.advance(ns, events).map(Some)
            }
        };
        match result {
            Ok(response) => {
                if recovering {
                    session.native_pause(driver.paused())?;
                    reset();
                }
                driver.complete(
                    response
                        .as_ref()
                        .map(|r| r.status == RuntimeStatus::Finished),
                );
                if let Some(response) = response {
                    if response.reset_clock {
                        reset();
                    }
                    if let Some(command) = response.window_command {
                        *window_sequence = window_sequence
                            .checked_add(1)
                            .ok_or_else(|| invalid(abi::INVALID_STATE))?;
                        *pending_window = Some((*window_sequence, command));
                    }
                }
                if let Some((id, command)) = pending_window.as_ref() {
                    if let Err(cause) =
                        shinki_emu_sdk::native::window_request(&shared.services, *id, command)
                    {
                        driver.fail();
                        fail(
                            shared,
                            &cause,
                            matches!(cause.status, abi::CORE_ERROR | abi::CAPACITY),
                        );
                        session.native_pause(true)?;
                        reset();
                        return Ok(());
                    }
                    *pending_window = None;
                    session.native_pause(driver.paused())?;
                    reset();
                }
                let mut state = shared.state.lock().map_err(|_| invalid(abi::PANICKED))?;
                state.state = driver.status();
                state.flags = 0;
                state.error = abi::Error::default();
                drop(state);
                if let Some(cpu) = &shared.cpu {
                    let (_, pixels) = session.native_frame();
                    let pixels = pixels.ok_or_else(|| invalid(abi::INVALID_STATE))?;
                    let mut frame = cpu.latest.lock().map_err(|_| invalid(abi::PANICKED))?;
                    frame.publish(pixels, timestamp).map_err(invalid)?;
                }
                if driver.status() == abi::SESSION_FINISHED {
                    shared.services.invalidate();
                }
            }
            Err(cause) => {
                if cause.code.as_str() == "SHINKI_EMU_AUDIO_CANCELLED"
                    && shared.services.is_cancelled()
                {
                    return Ok(());
                }
                driver.fail();
                fail(shared, &cause.into(), session.native_failed_hook());
                reset();
                // semantic_event already suspended audio before requesting the
                // host. Other fatal errors suspend it here but never resume VM.
                if !session.native_failed_hook() {
                    let _ = session.native_pause(true);
                }
            }
        }
        Ok(())
    }
}
