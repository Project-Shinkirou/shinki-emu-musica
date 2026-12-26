//! Opt-in loose Musica projects. Only explicitly granted loose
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

pub(crate) struct SessionAssets {
    files: Arc<Services>,
    entries: BTreeMap<String, (String, u64)>,
}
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
    fn mount(files: Arc<Services>) -> SessionResult<Self> {
        let mut entries = BTreeMap::new();
        let mut dirs = vec![(String::new(), 0)];
        let mut count = 0;
        while let Some((dir, depth)) = dirs.pop() {
            for index in 0..=65536 {
                let Some((name, size, is_dir)) = files
                    .child(&dir, index)
                    .map_err(|_| error("SHINKI_EMU_MUSICA_TREE", "directory enumeration failed"))?
                else {
                    break;
                };
                count += 1;
                if count > 65536 || depth > 16 || dir.len() + name.len() > 2048 {
                    return Err(error(
                        "SHINKI_EMU_MUSICA_TREE",
                        "project tree exceeds limits",
                    ));
                }
                if depth == 0
                    && !(is_dir
                        && matches!(
                            name.to_ascii_lowercase().as_str(),
                            "scr" | "bg" | "st" | "sys" | "se" | "bgm" | "voice"
                        ))
                {
                    continue;
                }
                let path = if dir.is_empty() {
                    name
                } else {
                    format!("{dir}/{name}")
                };
                if is_dir {
                    dirs.push((path, depth + 1));
                    continue;
                }
                let Some((_, ext)) = path.rsplit_once('.') else {
                    continue;
                };
                if !matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "sc" | "png" | "ani" | "sqz" | "wav" | "ogg" | "mp3" | "flac" | "jpg" | "jpeg"
                ) {
                    continue;
                }
                let uri = format!("musica:/{}", path.to_ascii_lowercase());
                if entries.insert(uri, (path, size)).is_some() {
                    return Err(error("SHINKI_EMU_MUSICA_TREE", "case-ambiguous loose file"));
                }
            }
        }
        Ok(Self { files, entries })
    }
    fn file(&self, uri: &str) -> Result<&(String, u64), CoreError> {
        self.entries
            .get(&uri.to_ascii_lowercase())
            .ok_or_else(missing)
    }
    pub(crate) fn stat(&self, uri: &str) -> Result<Stat, CoreError> {
        Ok(Stat {
            size: self.file(uri)?.1,
            kind: ArchiveNodeKind::File,
        })
    }
    pub(crate) fn read_range(&self, uri: &str, start: u64, len: u64) -> Result<Range, CoreError> {
        let (path, size) = self.file(uri)?;
        if len > 64 << 20 || start.checked_add(len).is_none_or(|end| end > *size) {
            return Err(missing());
        }
        let mut data = vec![0u8; len as usize];
        let mut used = 0;
        for _ in 0..256 {
            if used == data.len() {
                break;
            }
            let n = self
                .files
                .read_at(path, start + used as u64, &mut data[used..])
                .map_err(|_| missing())?;
            if n == 0 {
                return Err(missing());
            }
            used += n;
        }
        if used != data.len() {
            return Err(missing());
        }
        Ok(Range { bytes: data.into() })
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
    let size = assets.stat(uri).map_err(core_error)?.size;
    if size == 0 || size > limit.min(64 << 20) {
        return Err(error(
            "SHINKI_EMU_MUSICA_ASSET_BOUND",
            "invalid loose asset size",
        ));
    }
    assets
        .read_range(uri, 0, size)
        .map(|r| r.bytes)
        .map_err(core_error)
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

// The save grant is bounded. A short read is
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

pub(crate) fn prepare(
    files: Services,
    settings: &[shinki_emu_sdk::runtime::ConfigEntry],
) -> SessionResult<Prepared> {
    const URI: &str = "musica:/scr/start.sc";
    let files = Arc::new(files);
    let archive = Arc::new(SessionAssets::mount(files.clone())?);
    // A native family match alone does not establish a loose Web project.
    archive.stat(URI).map_err(|_| {
        error(
            "SHINKI_EMU_MUSICA_WEB_ENTRY",
            "Musica Web requires a loose project with scr/start.sc in the selected directory",
        )
    })?;
    let loaded = load_script(&archive, URI, ScriptEncoding::ShiftJis)?;
    let primary_encoding = loaded.script.encoding;
    let mut vm = crate::MusicaVm::new(URI.into(), loaded.hash, loaded.script, 1)
        .map_err(|_| error("SHINKI_EMU_MUSICA_SCRIPT", "invalid entry script"))?;
    let mut native = SessionFiles::open(files)?;
    native.restore_progress(&mut vm)?;
    let mut config = vm.config().clone();
    for entry in settings {
        if let shinki_emu_sdk::runtime::ConfigValue::Bool(value) = &entry.value {
            match entry.id.as_str() {
                "text_shadow" => config.text_shadow = *value,
                "bgm_muted" => config.bgm_muted = *value,
                _ => {}
            }
        }
    }
    if config != *vm.config() {
        vm.set_config(config.clone())
            .map_err(|_| error("SHINKI_EMU_MUSICA_CONFIG", "invalid Web configuration"))?;
        if native.writable() {
            native.store_configuration(&config)?;
        }
    }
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
        audio_preferences: config.audio_preferences(),
        progress_in_background: config.progress_in_background,
        text_shadow: config.text_shadow,
        title_launch: false,
        logical_width: 1280,
        logical_height: 720,
        raster_width: 1280,
        raster_height: 720,
        primary_encoding,
        native,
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
