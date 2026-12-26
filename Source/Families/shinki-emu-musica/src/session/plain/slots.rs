use super::*;
use crate::minori_data::{self, Properties};
use shinki_emu_abi as abi;
const SETTINGS: &str = "save/musica/sysparams.txt";
const QUICK: &[u8] = b"quickSaveFileNumber";

struct Pending {
    id: u32,
    slot: u32,
    sav: Option<Vec<u8>>,
    cursor: Option<(u32, u32)>,
    settings: Option<Properties>,
}
pub(crate) struct SessionFiles {
    files: Arc<Services>,
    // Like read flags, gallery progress is scoped to this open session.
    viewed: std::collections::BTreeSet<String>,
    flags: BTreeMap<String, ReadBitmap>,
    settings: Properties,
    sequence: u32,
    pending: Option<Pending>,
}
fn failed() -> SessionError {
    error("SHINKI_EMU_MUSICA_COMMIT", "file commit failed")
}
impl SessionFiles {
    pub(super) fn open(files: Arc<Services>) -> SessionResult<Self> {
        let settings = read_file(&files, SETTINGS, 65536)?
            .map(|b| minori_data::decode_settings(&b))
            .transpose()
            .map_err(core_error)?
            .unwrap_or_default();
        Ok(Self {
            files,
            settings,
            viewed: Default::default(),
            flags: Default::default(),
            sequence: 0,
            pending: None,
        })
    }
    pub(crate) fn writable(&self) -> bool {
        self.files.commit.is_some()
    }
    pub fn quick_cursor(&self) -> u32 {
        self.settings
            .get(QUICK)
            .and_then(|s| std::str::from_utf8(s).ok())
            .and_then(|s| s.parse().ok())
            .filter(|&n| n <= 9)
            .unwrap_or(0)
    }
    pub fn auto_cursor(&self) -> u32 {
        0
    }
    pub fn auto_save_cycle(&self) -> u64 {
        0
    }
    pub fn auto_save_backlog_limit(&self) -> usize {
        100
    }
    pub fn edition(&self) -> Option<EdenEdition> {
        Some(EdenEdition::Japanese)
    }
    pub fn has_viewed_cg(&self, name: &str) -> bool {
        self.viewed.contains(name)
    }
    pub fn read_flags(&self, stem: &str) -> SessionResult<Option<ReadBitmap>> {
        Ok(self.flags.get(stem).copied())
    }
    pub fn store_read_flags(&mut self, stem: &str, bits: &ReadBitmap) -> SessionResult<()> {
        self.flags.insert(stem.into(), *bits);
        Ok(())
    }
    pub fn store_globals(&mut self, _: &BTreeMap<String, i64>) -> SessionResult<()> {
        Err(readonly())
    }
    pub fn record_cg(&mut self, name: &str) -> SessionResult<()> {
        self.viewed.insert(name.to_owned());
        Ok(())
    }
    pub fn uses_slot_banks(&self) -> SessionResult<bool> {
        Ok(false)
    }
    pub fn store_auto_cursor(&mut self, _: u32) -> SessionResult<()> {
        Err(readonly())
    }
    pub fn store_quick_cursor(&mut self, _: u32) -> SessionResult<()> {
        Err(readonly())
    }
    pub fn store_configuration(&mut self, _: &crate::MusicaConfigState) -> SessionResult<()> {
        Err(readonly())
    }
    pub fn card(&self, _: u32) -> SessionResult<Option<crate::storage::SaveCard>> {
        Err(readonly())
    }
    pub fn save_edition(&self) -> SessionResult<(EdenEdition, EdenSaveEncoding, u32)> {
        if !self.writable() {
            return Err(readonly());
        }
        Ok((EdenEdition::Japanese, EdenSaveEncoding::ShiftJis, 0))
    }
    pub fn slot(&self, slot: u32) -> SessionResult<Option<EdenSave>> {
        let path = format!("save/musica/{slot}.sav");
        read_file(&self.files, &path, 4 << 20)?
            .map(|b| EdenSave::decode(&b, EdenEdition::Japanese, EdenSaveEncoding::ShiftJis))
            .transpose()
            .map_err(core_error)
    }
    fn submit(&mut self, path: &str, data: &[u8]) -> SessionResult<u32> {
        let c = self.files.commit.ok_or_else(readonly)?;
        self.sequence = self.sequence.checked_add(1).ok_or_else(failed)?;
        let status = unsafe {
            c.submit.ok_or_else(readonly)?(
                c.context,
                self.sequence,
                abi::Bytes::new(path.as_bytes()),
                abi::Bytes::new(data),
            )
        };
        if status != abi::OK {
            return Err(failed());
        }
        Ok(self.sequence)
    }
    pub fn write_slot(&mut self, slot: u32, save: &EdenSave, png: &[u8]) -> SessionResult<()> {
        if self.pending.is_some() || slot > 9 {
            return Err(failed());
        }
        self.slot(slot)?;
        let sav = save.encode().map_err(core_error)?;
        if sav.len() > 4 << 20 {
            return Err(failed());
        }
        let id = self.submit(&format!("save/musica/{slot}.png"), png)?;
        self.pending = Some(Pending {
            id,
            slot,
            sav: Some(sav),
            cursor: None,
            settings: None,
        });
        Ok(())
    }
    pub fn defer_cursor(&mut self, next: u32, line: u32) -> SessionResult<()> {
        self.pending.as_mut().ok_or_else(failed)?.cursor = Some((next, line));
        Ok(())
    }
    // Exactly one outstanding receipt. A failed write never triggers its
    // successor. The previous file may already be durable.
    fn poll(&mut self) -> SessionResult<Option<(u32, u32)>> {
        let Some(mut p) = self.pending.take() else {
            return Ok(None);
        };
        let c = self.files.commit.ok_or_else(readonly)?;
        match unsafe { c.poll.ok_or_else(failed)?(c.context, p.id) } {
            abi::PENDING => {
                self.pending = Some(p);
                return Ok(None);
            }
            abi::OK => {}
            _ => return Err(failed()),
        }
        if let Some(data) = p.sav.take() {
            p.id = self.submit(&format!("save/musica/{}.sav", p.slot), &data)?;
        } else if let Some(settings) = p.settings.take() {
            self.settings = settings;
            return Ok(p.cursor);
        } else if let Some((next, _)) = p.cursor {
            let mut settings = self.settings.clone();
            settings.insert(QUICK.to_vec(), next.to_string().into_bytes());
            let data = minori_data::encode_settings(&settings).map_err(core_error)?;
            if data.len() > 65536 {
                return Err(failed());
            }
            p.id = self.submit(SETTINGS, &data)?;
            p.settings = Some(settings);
        } else {
            return Ok(None);
        }
        self.pending = Some(p);
        Ok(None)
    }
}
impl Drop for SessionFiles {
    fn drop(&mut self) {
        if let (Some(c), Some(p)) = (self.files.commit, self.pending.take()) {
            unsafe {
                if let Some(cancel) = c.cancel {
                    cancel(c.context, p.id);
                }
                if let Some(poll) = c.poll {
                    poll(c.context, p.id);
                }
            }
        }
    }
}
impl crate::session::MusicaSession {
    pub(crate) fn poll_storage(&mut self) -> SessionResult<bool> {
        if let Some((next, line)) = self.native.poll()? {
            self.quick_cursor = next;
            self.last_quick_save_pc_line = Some(line);
        }
        Ok(self.native.pending.is_some())
    }
}
