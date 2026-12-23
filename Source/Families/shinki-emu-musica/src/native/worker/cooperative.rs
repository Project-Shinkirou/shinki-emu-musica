//! Single-Worker host ownership. The content provider must open an actual
//! MusicaSession from the granted tree. Never fall back to native path probing.
use super::*;
use crate::session::{MusicaSession, driver::TurnClock, portable::Services};
use std::{cell::RefCell, sync::OnceLock};

type OpenPlain =
    fn(&OpenRequest, abi::Extent, Services) -> Result<crate::session::start::Prepared, Failure>;

// The core may bind an ordinary-content provider before ABI discovery.
// No pump or audio advertisement without that provider.
pub(crate) static OPEN_PLAIN: OnceLock<OpenPlain> = OnceLock::new();
fn factory() -> Option<&'static OpenPlain> {
    #[cfg(feature = "plain-session-test")]
    return Some(OPEN_PLAIN.get_or_init(|| {
        |_, extent, files| {
            if !matches!((extent.width, extent.height), (0, 0) | (1280, 720)) {
                return Err(invalid(abi::UNSUPPORTED));
            }
            Ok(crate::session::plain::prepare(files)?)
        }
    }));
    #[cfg(not(feature = "plain-session-test"))]
    OPEN_PLAIN.get()
}
pub(crate) fn available() -> bool {
    factory().is_some()
}

pub(crate) struct Local {
    session: Option<Box<MusicaSession>>,
    scheduler: Scheduler,
    commands: Receiver<Command>,
    clock: TurnClock,
}

pub(crate) unsafe fn open(
    raw: *const abi::OpenRequest,
    launch: Launch,
    services: Arc<text::ServiceContext>,
) -> Result<Box<Handle>, Failure> {
    let factory = factory().ok_or_else(|| invalid(abi::UNSUPPORTED))?;
    let mut files = unsafe { Services::open(raw) }.map_err(invalid)?;
    let window = launch.window;
    let request = OpenRequest {
        game_path: launch.path,
        session_epoch: services.session,
        configuration: launch.configuration,
        initial_window: WindowState {
            width: window.drawable_width,
            height: window.drawable_height,
            focused: window.focused != 0,
            visible: window.suspended == 0,
        },
        audio_output: Some(
            files
                .audio
                .take()
                .ok_or_else(|| invalid(abi::UNSUPPORTED))?,
        ),
    };
    request.validate()?;
    let lease = crate::session::lease::SessionLease::acquire()?;
    let prepared = factory(&request, launch.render_extent, files)?;
    let (_, session) = prepared.finish(request, launch.replacement, lease)?;
    let mut session = Box::new(session);
    let shared = publish(&mut session, window.suspended != 0, &services)?;
    if shared.cpu.is_none() {
        return Err(invalid(abi::UNSUPPORTED));
    }
    let (commands, rx) = sync_channel(64);
    let scheduler = Scheduler::new(&session);
    let local = RefCell::new(Local {
        session: Some(session),
        scheduler,
        commands: rx,
        clock: TurnClock::default(),
    });
    Ok(Box::new(Handle {
        shared,
        commands,
        local,
    }))
}

impl Local {
    pub(crate) fn close(&mut self) -> Result<(), Failure> {
        if let Some(session) = self.session.take() {
            session.close()?;
        }
        Ok(())
    }

    fn step(&mut self, shared: &Shared, now: u64) -> Result<abi::FrameIdentity, Failure> {
        let session = self
            .session
            .as_mut()
            .ok_or_else(|| invalid(abi::INVALID_STATE))?;
        if shared.services.is_cancelled() {
            return Err(invalid(abi::CANCELLED));
        }
        let elapsed = self.clock.elapsed(now);
        // One bounded turn. A queued input already advances the VM, so never
        // advance a second time for the same browser timestamp.
        if !session.poll_storage()? {
            let command = self.commands.try_recv().ok();
            self.scheduler.step(
                session,
                shared,
                command,
                elapsed,
                || now,
                || self.clock.reset(),
            )?;
        }
        if self.scheduler.driver.failed() {
            return Err(Failure::new(
                abi::INVALID_STATE,
                "SHINKI_EMU_MUSICA_SESSION_FAILED",
                "cooperative session failed",
            ));
        }
        let cpu = shared
            .cpu
            .as_ref()
            .ok_or_else(|| invalid(abi::INVALID_STATE))?;
        let generation = cpu
            .latest
            .lock()
            .map_err(|_| invalid(abi::PANICKED))?
            .generation;
        Ok(abi::FrameIdentity {
            session_epoch: shared.services.session,
            output_epoch: 1,
            generation,
        })
    }
}

unsafe extern "C" fn advance(
    session: abi::Session,
    now: u64,
    out: *mut abi::FrameIdentity,
    error: *mut abi::Error,
) -> abi::Status {
    boundary(error, || {
        if out.is_null() || !out.is_aligned() {
            return Err(invalid(abi::INVALID_ARGUMENT));
        }
        let h = unsafe { handle(session) }?;
        let mut local = h
            .local
            .try_borrow_mut()
            .map_err(|_| invalid(abi::INVALID_STATE))?;
        let id = local.step(&h.shared, now)?;
        unsafe { out.write(id) };
        Ok(())
    })
}
pub(crate) static PUMP: abi::CooperativePumpV1 = abi::CooperativePumpV1 {
    header: abi::CooperativePumpV1::HEADER,
    advance: Some(advance),
};
