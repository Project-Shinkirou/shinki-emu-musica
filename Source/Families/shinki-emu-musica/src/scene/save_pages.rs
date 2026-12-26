use super::*;
use crate::{MusicaSystemPage, storage::SaveCard};

impl Scene {
    pub(crate) fn uses_compact_slots(&self) -> bool {
        (self.width, self.height) != (1280, 720)
            || self.archive.stat("musica:/sys/saveloadBase.png").is_err()
    }

    fn slot_origin(&self, index: u32) -> (i32, i32) {
        compact_origin(self.width, self.height, index)
    }

    pub(crate) fn compact_slot_hit(&self, x: f32, y: f32) -> Option<u32> {
        (0..10).find(|i| {
            let (left, top) = self.slot_origin(*i);
            let w = self.width as i32 / 2 - 44;
            let h = self.height.saturating_sub(132) as i32 / 5;
            (left as f32..(left + w) as f32).contains(&x)
                && (top as f32..(top + h) as f32).contains(&y)
        })
    }

    pub(crate) fn compact_control(&self, x: f32, y: f32) -> Option<i32> {
        if y < self.height.saturating_sub(60) as f32 {
            return None;
        }
        let third = self.width as f32 / 3.0;
        Some(if x < third {
            -1
        } else if x < third * 2.0 {
            1
        } else {
            0
        })
    }

    pub fn render_save_page(
        &mut self,
        page: MusicaSystemPage,
        focus: u32,
        cards: &[(u32, SaveCard)],
    ) -> SessionResult<()> {
        let title = match page {
            MusicaSystemPage::Save => "saveloadSave.png",
            MusicaSystemPage::Load => "saveloadLoad.png",
            _ => {
                return Err(error(
                    "SHINKI_EMU_MUSICA_SAVE_PAGE",
                    "invalid save/load page",
                ));
            }
        };
        if focus >= crate::storage::SAVE_MAX_SLOTS {
            return Err(error(
                "SHINKI_EMU_MUSICA_SAVE_PAGE",
                "invalid save page stage or focus",
            ));
        }
        if self.uses_compact_slots() {
            let mut commands = vec![SceneCommand::Clear {
                rgba: [20, 27, 43, 255],
            }];
            for (slot, card) in cards {
                let (x, y) = self.slot_origin(slot % 10);
                commands.push(SceneCommand::Texture {
                    id: format!("musica.save.thumbnail.{slot}"),
                    frame: card.thumbnail.clone(),
                    destination: RectI {
                        x,
                        y: y + 6,
                        width: 80,
                        height: 45,
                    },
                    opacity: 1.0,
                    blend: BlendMode::Alpha,
                });
            }
            let text = self
                .text
                .compact_slots(
                    self.width,
                    self.height,
                    page == MusicaSystemPage::Save,
                    focus,
                    cards,
                )
                .map_err(|code| error(&code, "save page labels could not be rendered"))?;
            self.append_text_commands(&mut commands, text);
            return self.submit(commands);
        }
        let page_asset = format!("saveload_Page{}.png", focus / 10);
        for (name, dimensions) in [
            ("saveloadBase.png", (1280, 720)),
            (title, (352, 48)),
            ("saveloadSelect.png", (344, 98)),
            (page_asset.as_str(), (208, 48)),
            ("saveloadButtons.png", (356, 48)),
            ("notsaved.png", (106, 60)),
        ] {
            let asset = self.texture_asset(&format!("musica:/sys/{name}"))?;
            if (asset.logical_extent.width, asset.logical_extent.height) != dimensions {
                return Err(error(
                    "SHINKI_EMU_MUSICA_SAVE_PAGE_DIMENSIONS",
                    "native save page resource dimensions are invalid",
                ));
            }
        }
        let mut commands = Vec::new();
        self.layer(&mut commands, "musica:/sys/saveloadBase.png", 0, 0, 1.0)?;
        self.layer(&mut commands, &format!("musica:/sys/{title}"), 64, 16, 1.0)?;
        if page == MusicaSystemPage::Save {
            commands.push(SceneCommand::PushClip {
                rect: RectI {
                    x: 578,
                    y: 656,
                    width: 240,
                    height: 48,
                },
            });
        }
        self.layer(
            &mut commands,
            "musica:/sys/saveloadButtons.png",
            462,
            656,
            1.0,
        )?;
        if page == MusicaSystemPage::Save {
            commands.push(SceneCommand::PopClip);
        }
        self.layer(
            &mut commands,
            &format!("musica:/sys/{page_asset}"),
            608,
            16,
            1.0,
        )?;
        for index in 0..10 {
            let (x, y) = slot_position(index);
            let slot = focus / 10 * 10 + index;
            if !cards.iter().any(|(id, _)| *id == slot) {
                self.layer(
                    &mut commands,
                    "musica:/sys/notsaved.png",
                    x + 4,
                    y + 18,
                    1.0,
                )?;
            }
        }
        let (x, y) = slot_position(focus % 10);
        self.layer(&mut commands, "musica:/sys/saveloadSelect.png", x, y, 1.0)?;
        for (slot, card) in cards {
            let (x, y) = slot_position(slot % 10);
            commands.push(SceneCommand::Texture {
                id: format!("musica.save.thumbnail.{slot}"),
                frame: card.thumbnail.clone(),
                destination: RectI {
                    x: x + 10,
                    y: y + 15,
                    width: 96,
                    height: 54,
                },
                opacity: 1.0,
                blend: BlendMode::Alpha,
            });
        }
        let text = self
            .text
            .save_cards(cards)
            .map_err(|code| error(&code, "save card text could not be rendered"))?;
        self.append_text_commands(&mut commands, text);
        self.submit(commands)
    }
}
pub(crate) fn slot_position(index: u32) -> (i32, i32) {
    (
        [64, 456][(index % 2) as usize],
        [81, 189, 297, 405, 513][(index / 2) as usize],
    )
}

pub(crate) fn compact_origin(width: u32, height: u32, index: u32) -> (i32, i32) {
    (
        28 + ((index % 2) * (width / 2)) as i32,
        68 + ((index / 2) * (height.saturating_sub(132) / 5)) as i32,
    )
}
