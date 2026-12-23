//! CPU presentation for logical-size, opaque text scenes. Reject other drawing
//! modes explicitly until a backend implements their compositing rules.
use roukaku_media_core::{BlendMode, GlyphBitmap, GlyphBitmapFormat, SceneCommand, Transform2D};
use roukaku_platform::SceneFrame;
use shinki_emu_abi::Extent;
use shinki_emu_sdk::runtime::{SessionError, SessionResult};
use std::{collections::HashMap, sync::Arc};

#[derive(Default)]
pub(crate) struct SceneOutput {
    glyphs: HashMap<String, GlyphBitmap>,
}
fn invalid() -> SessionError {
    SessionError::invalid(
        "SHINKI_EMU_MUSICA_CPU_SCENE",
        "unsupported or invalid CPU text scene",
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
                UploadGlyph { resource_id, glyph } if glyph.format == GlyphBitmapFormat::Alpha8 => {
                    self.glyphs.insert(resource_id.clone(), glyph.clone());
                }
                ReleaseResource { resource_id } => {
                    self.glyphs.remove(resource_id);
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
