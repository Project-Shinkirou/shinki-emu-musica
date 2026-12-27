//! CPU presentation for logical-size, opaque sprite and text scenes. Reject other drawing
//! modes explicitly until a backend implements their compositing rules.
use roukaku_media_core::{
    BlendMode, GlyphBitmap, GlyphBitmapFormat, RectI, SceneCommand, TextureFrame, Transform2D,
};
use roukaku_platform::SceneFrame;
use shinki_emu_abi::Extent;
use shinki_emu_sdk::runtime::{SessionError, SessionResult};
use std::{collections::HashMap, sync::Arc};

#[derive(Default)]
pub(crate) struct SceneOutput {
    textures: HashMap<String, TextureFrame>,
    glyphs: HashMap<String, GlyphBitmap>,
}
fn invalid() -> SessionError {
    SessionError::invalid(
        "SHINKI_EMU_MUSICA_CPU_SCENE",
        "unsupported or invalid CPU scene",
    )
}

impl SceneOutput {
    pub(crate) fn validate_raster(&self, size: Extent) -> SessionResult<()> {
        if size.width == 0
            || size.height == 0
            || u64::from(size.width) * u64::from(size.height) > 32 * 1024 * 1024
        {
            return Err(invalid());
        }
        Ok(())
    }
    pub(crate) fn rebuild(&self) -> SessionResult<Self> {
        Ok(Self::default())
    }
    pub(crate) fn is_hosted(&self) -> bool {
        false
    }
    pub(crate) fn submit(
        &mut self,
        frame: &SceneFrame,
        logical: Extent,
    ) -> SessionResult<Option<Arc<[u8]>>> {
        self.validate_raster(logical)?;
        let (w, h) = (frame.width, frame.height);
        if (logical.width, logical.height) != (w, h) || frame.clear_rgba[3] != 255 {
            return Err(invalid());
        }
        let mut pixels = frame.clear_rgba.repeat((w * h) as usize);
        let mut clips = Vec::new();
        let mut clip = (0i64, 0i64, i64::from(w), i64::from(h));
        let mut transforms = Vec::new();
        let mut offset = (0i64, 0i64);
        for cmd in &frame.commands {
            use SceneCommand::*;
            let (ox, oy) = offset;
            let (left, top, right, bottom) = clip;
            match cmd {
                Clear { rgba } if rgba[3] == 255 => {
                    for p in pixels.chunks_exact_mut(4) {
                        p.copy_from_slice(rgba);
                    }
                }
                PushClip { rect } => {
                    clips.push(clip);
                    let x = ox + i64::from(rect.x);
                    let y = oy + i64::from(rect.y);
                    clip = (
                        left.max(x),
                        top.max(y),
                        right.min(x + i64::from(rect.width)),
                        bottom.min(y + i64::from(rect.height)),
                    );
                }
                PopClip => clip = clips.pop().ok_or_else(invalid)?,
                PushTransform { transform: t }
                    if *t == Transform2D::translation(t.tx, t.ty)
                        && [t.tx, t.ty]
                            .iter()
                            .all(|v| v.fract() == 0.0 && v.abs() <= 16777216.0) =>
                {
                    transforms.push(offset);
                    offset = (ox + t.tx as i64, oy + t.ty as i64);
                }
                PopTransform => offset = transforms.pop().ok_or_else(invalid)?,
                UploadTexture { resource_id, frame } => {
                    self.textures.insert(resource_id.clone(), frame.clone());
                }
                Sprite {
                    texture_id,
                    source,
                    destination,
                    opacity,
                    blend,
                    ..
                } => {
                    let tex = self.textures.get(texture_id).ok_or_else(invalid)?;
                    if !matches!(blend, BlendMode::Alpha | BlendMode::Opaque)
                        || !(0.0..=1.0).contains(opacity)
                    {
                        return Err(invalid());
                    }
                    let crop = source.unwrap_or(RectI::new(0, 0, tex.width, tex.height));
                    if crop.x < 0
                        || crop.y < 0
                        || crop.width == 0
                        || crop.height == 0
                        || i64::from(crop.x) + i64::from(crop.width) > i64::from(tex.width)
                        || i64::from(crop.y) + i64::from(crop.height) > i64::from(tex.height)
                        || u64::from(tex.width) * u64::from(tex.height)
                            != tex.rgba8.len() as u64 / 4
                    {
                        return Err(invalid());
                    }
                    let x = ox + i64::from(destination.x);
                    let y = oy + i64::from(destination.y);
                    let coverage = (opacity * 255.0).round() as u8;
                    let x0 = left.max(x);
                    let x1 = right.min(x + i64::from(destination.width));
                    if x0 >= x1 || coverage == 0 {
                        continue;
                    }
                    for row in top.max(y)..bottom.min(y + i64::from(destination.height)) {
                        let sy = crop.y as u64
                            + (row - y) as u64 * u64::from(crop.height)
                                / u64::from(destination.height);
                        if crop.width == destination.width && coverage == 255 {
                            let sx = crop.x as u64 + (x0 - x) as u64;
                            let start = ((sy * u64::from(tex.width) + sx) * 4) as usize;
                            let dest = (row as usize * w as usize + x0 as usize) * 4;
                            let len = (x1 - x0) as usize * 4;
                            sprite_row(
                                &mut pixels[dest..dest + len],
                                &tex.rgba8[start..start + len],
                                *blend == BlendMode::Opaque,
                            );
                            continue;
                        }
                        for col in x0..x1 {
                            let sx = crop.x as u64
                                + (col - x) as u64 * u64::from(crop.width)
                                    / u64::from(destination.width);
                            let start = ((sy * u64::from(tex.width) + sx) * 4) as usize;
                            let mut color: [u8; 4] = tex.rgba8[start..start + 4]
                                .try_into()
                                .map_err(|_| invalid())?;
                            if *blend == BlendMode::Opaque {
                                color[3] = 255
                            }
                            let index = row as u32 * w + col as u32;
                            if color[3] == 255 && coverage == 255 {
                                pixels[4 * index as usize..][..4].copy_from_slice(&color);
                            } else {
                                over(&mut pixels, index, color, coverage)
                            }
                        }
                    }
                }
                UploadGlyph { resource_id, glyph } if glyph.format == GlyphBitmapFormat::Alpha8 => {
                    self.glyphs.insert(resource_id.clone(), glyph.clone());
                }
                ReleaseResource { resource_id } => {
                    self.glyphs.remove(resource_id);
                    self.textures.remove(resource_id);
                }
                Rect {
                    x,
                    y,
                    width,
                    height,
                    rgba,
                    ..
                } => {
                    let x = ox + i64::from(*x);
                    let y = oy + i64::from(*y);
                    for row in top.max(y)..bottom.min(y + i64::from(*height)) {
                        for col in left.max(x)..right.min(x + i64::from(*width)) {
                            over(&mut pixels, row as u32 * w + col as u32, *rgba, 255);
                        }
                    }
                }
                GlyphRun {
                    glyphs,
                    rgba,
                    opacity,
                    blend: BlendMode::Alpha,
                    ..
                } if (0.0..=1.0).contains(opacity) => {
                    let mut color = *rgba;
                    color[3] = (color[3] as f32 * opacity).round() as u8;
                    for item in glyphs.iter() {
                        if item.rotation_quadrants != 0 || item.raster_placement.is_some() {
                            return Err(invalid());
                        }
                        let glyph = self.glyphs.get(&item.resource_id).ok_or_else(invalid)?;
                        if u64::from(glyph.width) * u64::from(glyph.height)
                            != glyph.pixels.len() as u64
                        {
                            return Err(invalid());
                        }
                        for (i, &coverage) in glyph.pixels.iter().enumerate() {
                            let x = ox + i64::from(item.x) + i64::from(i as u32 % glyph.width);
                            let y = oy + i64::from(item.y) + i64::from(i as u32 / glyph.width);
                            if (left..right).contains(&x) && (top..bottom).contains(&y) {
                                over(&mut pixels, y as u32 * w + x as u32, color, coverage);
                            }
                        }
                    }
                }
                _ => return Err(invalid()),
            }
        }
        if !clips.is_empty() || !transforms.is_empty() {
            return Err(invalid());
        }
        Ok(Some(pixels.into()))
    }
}

fn over(pixels: &mut [u8], index: u32, color: [u8; 4], coverage: u8) {
    let a = (u32::from(coverage) * u32::from(color[3]) + 127) / 255;
    for (dst, src) in pixels[4 * index as usize..][..3].iter_mut().zip(color) {
        *dst = ((u32::from(src) * a + u32::from(*dst) * (255 - a) + 127) / 255) as u8;
    }
}

// The CPU canvas stays opaque even when a source texture has transparency.
// For unscaled rows the source and destination advance together.
fn sprite_row(dst: &mut [u8], src: &[u8], opaque: bool) {
    let pairs = dst
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(src.as_chunks::<4>().0);
    if opaque {
        for (out, &[r, g, b, _]) in pairs {
            *out = [r, g, b, 255];
        }
    } else {
        for (out, color) in pairs {
            match color[3] {
                0 => {}
                255 => *out = *color,
                alpha => {
                    let a = u32::from(alpha);
                    for (dst, src) in out[..3].iter_mut().zip(color) {
                        *dst =
                            ((u32::from(*src) * a + u32::from(*dst) * (255 - a) + 127) / 255) as u8;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipped_unscaled_rows_match_the_scalar_sprite_path() {
        let source: Vec<_> = (0..=255u8).flat_map(|a| [a, 128, 255 - a, a]).collect();
        let mut output = SceneOutput::default().rebuild().unwrap();
        assert!(!output.is_hosted());
        for blend in [BlendMode::Opaque, BlendMode::Alpha] {
            let frame = SceneFrame {
                sequence: 1,
                width: 252,
                height: 2,
                clear_rgba: [174, 32, 18, 255],
                commands: vec![
                    SceneCommand::UploadTexture {
                        resource_id: "source".into(),
                        frame: TextureFrame {
                            width: 256,
                            height: 1,
                            rgba8: roukaku_media_core::OwnedPixelBuffer::from_vec(source.clone()),
                        },
                    },
                    SceneCommand::PushClip {
                        rect: RectI::new(1, 0, 250, 2),
                    },
                    SceneCommand::Sprite {
                        id: "sprite".into(),
                        texture_id: "source".into(),
                        source: Some(RectI::new(1, 0, 254, 1)),
                        destination: RectI::new(-1, 0, 254, 2),
                        opacity: 1.0,
                        blend,
                    },
                    SceneCommand::PopClip,
                ],
                semantics: None,
            };
            let actual = output
                .submit(
                    &frame,
                    Extent {
                        width: 252,
                        height: 2,
                    },
                )
                .unwrap()
                .unwrap();
            let mut expected = frame.clear_rgba.repeat(504);
            for row in 0..2 {
                for x in 1..251 {
                    let mut color = source.as_chunks::<4>().0[x + 2];
                    if blend == BlendMode::Opaque {
                        color[3] = 255;
                    }
                    over(&mut expected, (row * 252 + x) as u32, color, 255);
                }
            }
            assert_eq!(&*actual, expected.as_slice());
        }
    }
}
