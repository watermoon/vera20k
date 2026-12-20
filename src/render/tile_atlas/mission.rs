//! Optional per-cell ground colours for the Wanping single-player map.
//! The atlas owns only the appearance. Movement, heights and the visible
//! tile walk still come from the original scenario grid.

use super::*;
use crate::assets::picture_file::{PictureFrames, PictureHeader};
use crate::render::terrain_instances::TerrainInstances;

fn cell_offset(walk: u32) -> Option<usize> {
    let x = walk & 0xffff;
    let y = (walk >> 16).checked_sub(x)?;
    (x < 512 && y < 512).then_some((y * 512 + x) as usize)
}

fn decode(index: &[u8], bytes: &[u8]) -> Option<PictureFrames> {
    if index.len() != 512 * 512 {
        return None;
    }
    let h = PictureHeader::read(bytes).ok()?;
    if (h.width, h.height, h.frames) != (120, 60, 256) {
        return None;
    }
    let sheet = PictureFrames::decode(bytes).ok()?;
    (sheet.frames.len() == 256).then_some(sheet)
}

// These keys never come from the map (0xffff is the no-tile sentinel).
fn art_key(frame: u8) -> TileKey {
    TileKey {
        tile_id: u16::MAX,
        sub_tile: frame,
        variant: 0,
    }
}

fn doubled_depth(depth: &[u8]) -> Vec<u8> {
    (0..120 * 60)
        .map(|i| {
            let y = i / 120 / 2;
            depth[y * 60 + (i % 120) / 2]
        })
        .collect()
}

/// Decode once before packing the atlas. Use the flat source diamond's
/// depth bytes in world units so infantry keep their original occlusion.
pub fn add_tiles(
    tiles: &mut HashMap<TileKey, TileImage>,
    index: &[u8],
    png: &[u8],
) -> Option<Box<[u8]>> {
    let clear = tiles.get(&TileKey {
        tile_id: 0,
        sub_tile: 0,
        variant: 0,
    })?;
    if (clear.width, clear.height, clear.depth.len()) != (60, 30, 1800) {
        return None;
    }
    let depth = doubled_depth(&clear.depth);
    let images = decode(index, png)?;
    for (frame, rgba) in images.frames.into_iter().enumerate() {
        tiles.insert(
            art_key(frame as u8),
            TileImage {
                rgba,
                depth: depth.clone(),
                mip_mask: Vec::new(),
                width: 120,
                height: 60,
                offset_x: 0,
                offset_y: 0,
            },
        );
    }
    Some(index.into())
}

impl TileAtlas {
    pub fn set_mission_art(&mut self, index: Box<[u8]>) {
        if index.len() == 512 * 512 && (0..=u8::MAX).all(|i| self.get_uv(art_key(i)).is_some()) {
            log::info!("Mission ground: 256 native 120x60 tiles loaded");
            self.mission_art = Some(index);
        } else {
            log::warn!("Incomplete mission ground atlas");
        }
    }

    pub fn apply_mission_art(&self, instances: &mut TerrainInstances) {
        let Some(index) = self.mission_art.as_ref() else {
            return;
        };
        for (sprite, &walk) in instances.normal.iter_mut().zip(&instances.walk) {
            if sprite.size != [60., 30.] {
                continue;
            }
            let Some(cell) = cell_offset(walk) else {
                continue;
            };
            if let Some(uv) = self.get_uv(art_key(index[cell])) {
                sprite.uv_origin = uv.uv_origin;
                sprite.uv_size = uv.uv_size;
            }
        }
    }
}

#[cfg(all(test, tests_render_s_z))]
mod tests {
    use super::*;

    #[test]
    fn mission_cell_addresses_cover_the_corners_and_do_not_wrap() {
        use crate::render::terrain_instances::walk_key;
        for (x, y) in [(0, 0), (182, 206), (511, 0), (0, 511), (511, 511)] {
            assert_eq!(
                cell_offset(walk_key(x, y)),
                Some(y as usize * 512 + x as usize)
            );
        }
        assert_eq!(cell_offset(walk_key(512, 0)), None);
        assert_eq!(cell_offset(walk_key(0, 512)), None);
        assert_eq!(cell_offset(7), None);
    }

    #[test]
    fn mission_rejects_malformed_images_and_incomplete_indices() {
        assert!(decode(&[0; 8], &[]).is_none());
        assert!(decode(&vec![0; 512 * 512], b"bad").is_none());
    }

    #[test]
    fn mission_depth_is_in_world_rows_at_both_resolutions() {
        let depth = doubled_depth(&(0..30).flat_map(|y| [29 - y; 60]).collect::<Vec<_>>());
        assert_eq!(depth.len(), 120 * 60);
        for y in 0..60 {
            assert!(
                depth[y * 120..y * 120 + 120]
                    .iter()
                    .all(|v| *v == 29 - (y / 2) as u8)
            );
        }
    }
}
