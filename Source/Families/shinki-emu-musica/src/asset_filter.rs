use roukaku_media_core::SceneCommand;
use shinki_emu_abi::{
    Extent, GPU_ASSET_FILTER_ALPHA_SAFE, GPU_ASSET_FILTER_OPAQUE, GPU_MAX_IMAGE_BYTES,
    MAX_RENDER_EXTENT,
};
use shinki_emu_sdk::{StageCanvas, gpu_scene::SceneOutput, runtime::SessionResult};
use std::collections::BTreeSet;

/// Filter new immutable sprite resources. Residency owns release and reload.
pub(crate) fn register(
    output: &SceneOutput,
    canvas: StageCanvas,
    commands: &mut Vec<SceneCommand>,
    original_len: usize,
) -> SessionResult<()> {
    if canvas.logical() == canvas.raster() || !output.supports_asset_filter() {
        return Ok(());
    }

    let scale = canvas.logical_to_raster_transform();
    let mut filtered = BTreeSet::new();
    let added = commands.len().saturating_sub(original_len);
    for command in &commands[..added] {
        let SceneCommand::UploadTexture { resource_id, frame } = command else {
            continue;
        };
        let source = Extent {
            width: frame.width,
            height: frame.height,
        };
        let target = commands
            .iter()
            .filter_map(|command| {
                let SceneCommand::Sprite {
                    texture_id,
                    source: crop,
                    destination,
                    ..
                } = command
                else {
                    return None;
                };
                if texture_id != resource_id {
                    return None;
                }
                let (crop_w, crop_h) = crop.map_or((source.width, source.height), |rect| {
                    (rect.width, rect.height)
                });
                let width =
                    (f64::from(destination.width) * f64::from(scale.m11) * f64::from(source.width)
                        / f64::from(crop_w))
                    .ceil() as u32;
                let height = (f64::from(destination.height)
                    * f64::from(scale.m22)
                    * f64::from(source.height)
                    / f64::from(crop_h))
                .ceil() as u32;
                let width = width.max(source.width);
                let height = height.max(source.height);
                ((width > source.width || height > source.height)
                    && width <= MAX_RENDER_EXTENT
                    && height <= MAX_RENDER_EXTENT
                    && u64::from(width) * u64::from(height) * 4 <= GPU_MAX_IMAGE_BYTES as u64)
                    .then_some(Extent { width, height })
            })
            .max_by_key(|extent| u64::from(extent.width) * u64::from(extent.height));
        if let Some(target) = target {
            let flags = if frame
                .rgba8
                .as_slice()
                .chunks_exact(4)
                .all(|pixel| pixel[3] == 255)
            {
                GPU_ASSET_FILTER_OPAQUE
            } else {
                GPU_ASSET_FILTER_ALPHA_SAFE
            };
            if output.register_filtered_asset(resource_id, source, &frame.rgba8, target, flags)? {
                filtered.insert(resource_id.clone());
            }
        }
    }
    commands.retain(|command| {
        !matches!(command, SceneCommand::UploadTexture { resource_id, .. } if filtered.contains(resource_id))
    });
    Ok(())
}
