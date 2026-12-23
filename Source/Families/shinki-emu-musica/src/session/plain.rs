//! Test-only, opt-in authored script sessions. Only explicitly granted loose
//! files are indexed. Never resolve a script URI as a native filesystem path.
use super::{portable::Services, start::Prepared};
use crate::{
    CoreError, ScriptEncoding,
    scene::{Scene, core_error, error},
    script_loader::LoadedScript,
};
use roukaku_byte_source::OwnedByteBuffer;
use shinki_emu_sdk::{
    ArchiveNodeKind,
    runtime::{SessionError, SessionResult},
};
use std::{collections::BTreeMap, sync::Arc};

pub(crate) struct SessionAssets(BTreeMap<String, OwnedByteBuffer>);
pub(crate) struct Stat {
    pub size: u64,
    pub kind: ArchiveNodeKind,
}
pub(crate) struct Range {
    pub bytes: OwnedByteBuffer,
}
fn missing() -> CoreError {
    CoreError::invalid("SHINKI_EMU_VFS_NOT_FOUND", "file outside the plain session")
}
impl SessionAssets {
    pub(crate) fn stat(&self, uri: &str) -> Result<Stat, CoreError> {
        Ok(Stat {
            size: self.0.get(uri).ok_or_else(missing)?.len() as u64,
            kind: ArchiveNodeKind::File,
        })
    }
    pub(crate) fn read_range(&self, uri: &str, start: u64, len: u64) -> Result<Range, CoreError> {
        let data = self.0.get(uri).ok_or_else(missing)?;
        let end = start
            .checked_add(len)
            .filter(|&n| n <= data.len() as u64)
            .ok_or_else(missing)?;
        Ok(Range {
            bytes: data[start as usize..end as usize].to_vec().into(),
        })
    }
    pub(crate) fn entry_descriptor(&self, uri: &str) -> Result<Stat, CoreError> {
        self.stat(uri)
    }
    pub(crate) fn texture_source<'a>(&self, uri: &'a str) -> &'a str {
        uri
    }
}
pub(crate) fn read_asset(
    assets: &SessionAssets,
    uri: &str,
    limit: u64,
) -> SessionResult<OwnedByteBuffer> {
    let data = assets.0.get(uri).ok_or_else(|| core_error(missing()))?;
    if data.is_empty() || data.len() as u64 > limit.min(64 << 20) {
        return Err(error(
            "SHINKI_EMU_MUSICA_ASSET_BOUND",
            "invalid loose asset size",
        ));
    }
    Ok(data.clone())
}
pub(crate) fn load_script(
    assets: &SessionAssets,
    uri: &str,
    primary: ScriptEncoding,
) -> SessionResult<LoadedScript> {
    let bytes = crate::script_loader::expand(uri, &mut |name| {
        read_asset(assets, name, crate::script_loader::MAX_SCRIPT_BYTES as u64).map(|v| v.to_vec())
    })?;
    let encoding = ScriptEncoding::detect(&bytes, primary);
    let script =
        crate::parse_sc_with_encoding(&bytes, &crate::ScOpcodeCatalog::observed_musica(), encoding)
            .map_err(|_| error("SHINKI_EMU_MUSICA_SCRIPT", "script cannot be parsed"))?;
    Ok(LoadedScript {
        hash: roukaku_core::Hash256::from_sha256(&bytes),
        script,
    })
}

// The fixture grant is deliberately narrow and bounded. A short read is
// not EOF. Reject oversized or excessively fragmented input before parsing.
fn read_file(files: &Services, path: &str, limit: usize) -> SessionResult<Option<OwnedByteBuffer>> {
    let mut bytes = vec![0; limit + 1];
    let mut used = 0;
    for _ in 0..64 {
        match files.read_at(path, used as u64, &mut bytes[used..]) {
            Err(shinki_emu_abi::NO_MATCH) if used == 0 => return Ok(None),
            Ok(0) if used > 0 => {
                bytes.truncate(used);
                return Ok(Some(bytes.into()));
            }
            Ok(n) if n > 0 && n <= limit - used => used += n,
            _ => break,
        }
    }
    Err(error(
        "SHINKI_EMU_MUSICA_ASSET_BOUND",
        "empty, oversized or incomplete plain file",
    ))
}

pub(crate) fn prepare(files: Services) -> SessionResult<Prepared> {
    const URI: &str = "musica:/scr/trail.sc";
    let source =
        read_file(&files, "scr/trail.sc", 64 << 10)?.ok_or_else(|| core_error(missing()))?;
    let mut entries = BTreeMap::from([(URI.to_owned(), source)]);
    if let Some(audio) = read_file(&files, "bgm/tone.wav", 1 << 20)? {
        entries.insert("musica:/bgm/tone.wav".into(), audio);
    }
    let archive = Arc::new(SessionAssets(entries));
    let loaded = load_script(&archive, URI, ScriptEncoding::ShiftJis)?;
    let primary_encoding = loaded.script.encoding;
    let vm = crate::MusicaVm::new(URI.into(), loaded.hash, loaded.script, 1)
        .map_err(|_| error("SHINKI_EMU_MUSICA_SCRIPT", "invalid entry script"))?;
    let scene = Scene::new_scaled(
        Default::default(),
        archive.clone(),
        1280,
        720,
        1280,
        720,
        Default::default(),
        primary_encoding,
    )?;
    Ok(Prepared {
        archive,
        vm,
        scene,
        audio_preferences: Default::default(),
        progress_in_background: false,
        text_shadow: false,
        title_launch: false,
        logical_width: 1280,
        logical_height: 720,
        raster_width: 1280,
        raster_height: 720,
        primary_encoding,
        native: SessionFiles::open(files)?,
        cache_directory: None,
    })
}

use crate::{
    eden_save::{EdenEdition, EdenSave, EdenSaveEncoding},
    runtime::ReadBitmap,
};
pub(crate) fn readonly() -> SessionError {
    error(
        "SHINKI_EMU_MUSICA_READ_ONLY",
        "plain session has no persistent save directory",
    )
}
mod slots;
pub(crate) use slots::SessionFiles;
