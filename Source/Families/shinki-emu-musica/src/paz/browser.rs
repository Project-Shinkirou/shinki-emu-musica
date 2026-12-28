//! Read-only view of the runtime PAZ mount. Logical texture replacements
//! shadow the member without changing access to the archive view.
use super::{FileTreeVfs, Hash256, MusicaMountedVfs, MusicaPazDecryptProvider, PazArchiveConfig};
use crate::{MusicaAniArchive, MusicaSqzArchive, profile::mount_musica_with_texture_overrides};
use shinki_emu_musica_keys::{MAX_TEXTURE_OVERRIDE_BYTES, MUSICA_KEY_FILE};
use shinki_emu_sdk::vfs::{self, Entry, Format, IndexedVfs, ReadOnlyVfs};
use std::{
    io::{self, Read},
    path::{Path, PathBuf},
    sync::Arc,
};

fn formats(path: &str) -> Vec<Format> {
    match path
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "ani" | "sqz" => vec![Format::Png],
        "sc" => vec![Format::Utf8],
        _ => vfs::formats_for(path),
    }
}

pub(crate) fn mount(root: &Path) -> io::Result<Box<dyn ReadOnlyVfs>> {
    let (archive, overrides) =
        mount_musica_with_texture_overrides(root, Path::new(MUSICA_KEY_FILE))
            .map_err(|_| io::ErrorKind::InvalidData)?;
    browse(archive, root.canonicalize()?, overrides, None)
}

fn read_tree(tree: &FileTreeVfs, path: &str, limit: u64) -> io::Result<Vec<u8>> {
    let mut file = tree.open(path)?;
    if file.len() > limit {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    let mut bytes = vec![0; file.len() as usize];
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}

pub(crate) fn mount_tree(tree: shinki_emu_abi::FileTreeV1) -> io::Result<Box<dyn ReadOnlyVfs>> {
    use shinki_emu_musica_keys::{MAX_KEY_BYTES, parse_key_file};
    // Session and readers are released before the ABI host releases the grant.
    let tree = unsafe { FileTreeVfs::new(tree)? };
    let bytes = read_tree(&tree, MUSICA_KEY_FILE, MAX_KEY_BYTES)?;
    let profile = parse_key_file(&bytes).map_err(|_| io::ErrorKind::InvalidData)?;
    let hash = Hash256::from_sha256(&bytes);
    let mut configs = Vec::new();
    for (role, source) in &profile.archive_keys {
        let path = ["paz", "dat"]
            .into_iter()
            .map(|extension| format!("{role}.{extension}"))
            .find(|path| tree.open(path).is_ok())
            .unwrap_or_else(|| format!("{role}.paz"));
        if !source.required && tree.open(&path).is_err() {
            continue;
        }
        configs.push(PazArchiveConfig {
            role: role.clone(),
            path: path.into(),
            game_root: PathBuf::new(),
            version: profile.paz_version,
            index_size_xor: profile.index_size_xor,
        });
    }
    let provider =
        MusicaPazDecryptProvider::new(hash, shinki_emu_musica_format::into_schemes(&profile))
            .map_err(|_| io::ErrorKind::InvalidData)?;
    let archive = MusicaMountedVfs::mount_from(
        "musica.local".into(),
        "musica:/".into(),
        configs,
        Arc::new(provider),
        hash,
        None,
        Some(&tree),
    )
    .map_err(|_| io::ErrorKind::InvalidData)?;
    let overrides = profile
        .texture_overrides
        .into_iter()
        .map(|(uri, path)| (uri, path.into()))
        .collect();
    browse(archive, PathBuf::new(), overrides, Some(tree))
}

fn browse(
    archive: MusicaMountedVfs,
    root: PathBuf,
    overrides: crate::MusicaTextureOverrides,
    tree: Option<FileTreeVfs>,
) -> io::Result<Box<dyn ReadOnlyVfs>> {
    let mut entries = Vec::new();
    let mut sources = Vec::new();
    for (uri, item) in &archive.entries {
        let relative = uri
            .strip_prefix(&archive.prefix)
            .ok_or(io::ErrorKind::InvalidData)?;
        let (_, leaf) = relative.split_once('/').ok_or(io::ErrorKind::InvalidData)?;
        let file = archive.archives[item.archive]
            .parts
            .first()
            .and_then(|part| part.path.file_name())
            .and_then(|s| s.to_str())
            .ok_or(io::ErrorKind::InvalidData)?;
        let size = item.descriptor.unpacked_size;
        entries.push(Entry {
            id: entries.len() as u64 + 1,
            path: format!("archive/{file}/{leaf}"),
            size,
            formats: formats(uri),
        });
        sources.push((uri.clone(), None));
        let replacement = overrides.get(uri);
        entries.push(Entry {
            id: entries.len() as u64 + 1,
            path: format!("logical/{relative}"),
            size: match replacement {
                Some(path) => match &tree {
                    Some(tree) => tree
                        .open(path.to_str().ok_or(io::ErrorKind::InvalidData)?)?
                        .len(),
                    None => path.metadata()?.len(),
                },
                None => size,
            },
            formats: formats(uri),
        });
        let relative = replacement
            .map(|path| {
                path.strip_prefix(&root)
                    .ok()
                    .and_then(Path::to_str)
                    .map(|s| s.replace('\\', "/"))
                    .ok_or(io::ErrorKind::InvalidData)
            })
            .transpose()?;
        sources.push((uri.clone(), relative));
    }
    Ok(Box::new(IndexedVfs::new(entries, move |id, format| {
        let index = id.checked_sub(1).ok_or(io::ErrorKind::InvalidInput)?;
        let (uri, replacement) = sources.get(index as usize).ok_or(io::ErrorKind::NotFound)?;
        let bytes = if let Some(path) = replacement {
            match &tree {
                Some(tree) => read_tree(tree, path, MAX_TEXTURE_OVERRIDE_BYTES)?,
                None => crate::resources::read_resource(&root, path, MAX_TEXTURE_OVERRIDE_BYTES)
                    .map_err(|_| io::ErrorKind::InvalidData)?,
            }
        } else {
            let entry = archive.entry(uri).map_err(|_| io::ErrorKind::NotFound)?;
            if entry.descriptor.unpacked_size > vfs::MAX_RESOURCE_BYTES as u64 {
                return Err(io::ErrorKind::FileTooLarge.into());
            }
            archive
                .decoded_entry_from(entry, tree.as_ref())
                .map_err(|_| io::ErrorKind::InvalidData)?
                .0
        };
        if format == Format::Png && replacement.is_none() {
            let image = match uri
                .rsplit('.')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str()
            {
                "ani" => MusicaAniArchive::parse(bytes).and_then(|a| a.decode_frame(0)),
                "sqz" => MusicaSqzArchive::parse(bytes).and_then(|a| a.decode_frame(0)),
                _ => return vfs::convert(format, &bytes),
            }
            .map_err(|_| io::ErrorKind::InvalidData)?;
            return vfs::png(image.width(), image.height(), image.as_raw());
        }
        match format {
            Format::Raw => Ok(bytes),
            other => vfs::convert(other, &bytes),
        }
    })))
}

#[test]
fn browser_reads_mounted_scripts_without_starting_the_vm() {
    let root = tempfile::tempdir().unwrap();
    crate::test_fixture::game(root.path(), b"fixture");
    let browser = mount(root.path()).unwrap();
    let entries = browser.entries().unwrap();
    for path in ["logical/scr/test.sc", "archive/scr.paz/test.sc"] {
        let entry = entries.iter().find(|entry| entry.path == path).unwrap();
        assert_eq!(entry.size, 7);
        assert!(entry.formats.contains(&Format::Utf8));
        let mut part = [0; 8];
        assert_eq!(
            browser.read(entry.id, Format::Raw, 3, &mut part).unwrap(),
            4
        );
        assert_eq!(&part[..4], b"ture");
    }
}

#[test]
fn browser_mounts_dat_named_archives() {
    let root = tempfile::tempdir().unwrap();
    crate::test_fixture::game(root.path(), b"fixture");
    for role in crate::test_fixture::FIXTURE_ARCHIVE_ROLES {
        std::fs::rename(
            root.path().join(format!("{role}.paz")),
            root.path().join(format!("{role}.dat")),
        )
        .unwrap();
    }
    let browser = mount(root.path()).unwrap();
    let entries = browser.entries().unwrap();
    for path in ["logical/scr/test.sc", "archive/scr.dat/test.sc"] {
        let entry = entries.iter().find(|entry| entry.path == path).unwrap();
        assert_eq!(entry.size, 7);
        assert!(entry.formats.contains(&Format::Utf8));
    }
}

#[test]
fn browser_reads_short_tree_ranges_without_copying_the_archive() {
    tree_browser_roundtrip(false);
}

#[test]
fn browser_reads_dat_tree_archives_without_copying_the_archive() {
    tree_browser_roundtrip(true);
}

#[cfg(test)]
fn tree_browser_roundtrip(rename_to_dat: bool) {
    use shinki_emu_abi as abi;
    use std::ffi::c_void;

    type Files = Vec<(String, Vec<u8>)>;
    unsafe extern "C" fn entry(
        ctx: *mut c_void,
        _: abi::Bytes,
        index: u32,
        dst: *mut u8,
        cap: usize,
        used: *mut usize,
        size: *mut u64,
        kind: *mut u32,
    ) -> abi::Status {
        let files = unsafe { &*ctx.cast::<Files>() };
        let Some((name, data)) = files.get(index as usize) else {
            return abi::NO_MATCH;
        };
        if name.len() > cap {
            return abi::CAPACITY;
        }
        unsafe {
            dst.copy_from_nonoverlapping(name.as_ptr(), name.len());
            used.write(name.len());
            size.write(data.len() as u64);
            kind.write(1);
        }
        abi::OK
    }
    unsafe extern "C" fn read(
        ctx: *mut c_void,
        name: abi::Bytes,
        offset: u64,
        dst: *mut u8,
        cap: usize,
        used: *mut usize,
    ) -> abi::Status {
        let files = unsafe { &*ctx.cast::<Files>() };
        let Ok(path) = (unsafe { name.text(4096) }) else {
            return abi::INVALID_ARGUMENT;
        };
        let Some((_, data)) = files.iter().find(|(key, _)| key == path) else {
            return abi::NO_MATCH;
        };
        let tail = data.get(offset as usize..).unwrap_or_default();
        let count = cap.min(tail.len()).min(7);
        unsafe {
            dst.copy_from_nonoverlapping(tail.as_ptr(), count);
            used.write(count);
        }
        abi::OK
    }
    let root = tempfile::tempdir().unwrap();
    crate::test_fixture::game(root.path(), b"script");
    if rename_to_dat {
        for role in crate::test_fixture::FIXTURE_ARCHIVE_ROLES {
            std::fs::rename(
                root.path().join(format!("{role}.paz")),
                root.path().join(format!("{role}.dat")),
            )
            .unwrap();
        }
    }
    let mut files: Files = std::fs::read_dir(root.path())
        .unwrap()
        .flatten()
        .filter(|e| e.file_type().unwrap().is_file())
        .map(|e| {
            (
                e.file_name().into_string().unwrap(),
                std::fs::read(e.path()).unwrap(),
            )
        })
        .collect();
    drop(root);
    let tree = abi::FileTreeV1 {
        header: abi::Header {
            size: size_of::<abi::FileTreeV1>() as u32,
            version: 1,
        },
        context: std::ptr::from_mut(&mut files).cast(),
        entry: Some(entry),
        read_at: Some(read),
        write: None,
        remove: None,
        rename: None,
        mkdir: None,
        flush: None,
    };
    let table = shinki_emu_sdk::vfs_table!(mount, mount_tree);
    // The in-memory fixture outlives all ABI reads and the browser's drop.
    let browser = unsafe { vfs::Browser::open_tree(table, &tree) }.unwrap();
    let entry = browser
        .entries()
        .unwrap()
        .into_iter()
        .find(|e| e.path == "logical/scr/test.sc")
        .unwrap();
    let archive_path = if rename_to_dat {
        "archive/scr.dat/test.sc"
    } else {
        "archive/scr.paz/test.sc"
    };
    for path in ["logical/scr/test.sc", archive_path] {
        let candidate = browser
            .entries()
            .unwrap()
            .into_iter()
            .find(|candidate| candidate.path == path)
            .unwrap();
        assert_eq!(candidate.size, 6);
    }
    let mut text = [0; 6];
    assert_eq!(
        browser.read(entry.id, Format::Utf8, 0, &mut text).unwrap(),
        6
    );
    assert_eq!(&text, b"script");
}
