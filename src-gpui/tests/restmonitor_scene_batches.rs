#![cfg(windows)]

use gpui_test::{
    AtlasTextureId, AtlasTextureKind, AtlasTile, Bounds, ContentMask,
    MonochromeSprite, PaintSurface, PaintedPath, PathBuilder,
    PolychromeSprite, PrimitiveBatch, Quad, ScaledPixels, Scene,
    Shadow, SubpixelSprite, TileId, Underline, point, px, size, white,
};

type Batch = (usize, usize, usize, Option<u32>);

fn signature(batch: PrimitiveBatch) -> Batch {
    match batch {
        PrimitiveBatch::Shadows(r) => (0, r.start, r.end, None),
        PrimitiveBatch::Quads(r) => (1, r.start, r.end, None),
        PrimitiveBatch::Paths(r) => (2, r.start, r.end, None),
        PrimitiveBatch::Underlines(r) => (3, r.start, r.end, None),
        PrimitiveBatch::MonochromeSprites { texture_id, range } => {
            (4, range.start, range.end, Some(texture_id.index))
        }
        PrimitiveBatch::SubpixelSprites { texture_id, range } => {
            (5, range.start, range.end, Some(texture_id.index))
        }
        PrimitiveBatch::PolychromeSprites { texture_id, range } => {
            (6, range.start, range.end, Some(texture_id.index))
        }
        PrimitiveBatch::Surfaces(r) => (7, r.start, r.end, None),
        PrimitiveBatch::NativeViews(r) => (8, r.start, r.end, None),
    }
}

fn tile(index: u32, kind: AtlasTextureKind) -> AtlasTile {
    AtlasTile {
        texture_id: AtlasTextureId { index, kind },
        tile_id: TileId(0),
        padding: 0,
        bounds: Default::default(),
    }
}

fn random(state: &mut u64) -> u32 {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1);

    (*state >> 32) as u32
}

#[test]
fn empty_scene_has_no_batches() {
    let scene = Scene::default();
    assert_eq!(scene.batches().count(), 0);
}

#[test]
fn one_primitive_kind_coalesces_into_one_batch() {
    let mut scene = Scene::default();

    for order in 0..64 {
        scene.quads.push(Quad {
            order,
            ..Default::default()
        });
    }

    assert_eq!(
        scene.batches().map(signature).collect::<Vec<_>>(),
        vec![(1, 0, 64, None)]
    );
}

#[test]
fn mixed_scenes_preserve_order_ranges_and_texture_boundaries() {
    let mut state = 73901u64;

    let mut path = PathBuilder::fill();
    path.move_to(point(px(1.), px(1.)));
    path.line_to(point(px(12.), px(1.)));
    path.line_to(point(px(12.), px(12.)));
    path.close();

    let source_path = PaintedPath::new(
        path.build().expect("valid triangle"),
        1.0,
        ContentMask {
            bounds: Bounds::new(
                point(px(0.), px(0.)),
                size(px(32.), px(32.)),
            ),
        },
        white().into(),
    );

    let bounds = Bounds::new(
        point(ScaledPixels(0.), ScaledPixels(0.)),
        size(ScaledPixels(16.), ScaledPixels(16.)),
    );

    let mask = ContentMask { bounds };

    for case in 0..256 {
        let mut scene = Scene::default();
        let mut expected: Vec<Batch> = Vec::new();
        let mut positions = [0usize; 8];

        for order in 0..12 {
            for kind in 0..8 {
                let count = random(&mut state) % 4;

                for i in 0..count {
                    let texture = if (4..=6).contains(&kind) {
                        Some(i / 2)
                    } else {
                        None
                    };

                    match kind {
                        0 => scene.shadows.push(Shadow {
                            order,
                            blur_radius: ScaledPixels(1.),
                            bounds,
                            corner_radii: Default::default(),
                            content_mask: mask,
                            color: white(),
                            shape_bounds: bounds,
                            shape_corner_radii: Default::default(),
                            inset: false.into(),
                            pad: 0,
                        }),
                        1 => scene.quads.push(Quad {
                            order,
                            bounds,
                            content_mask: mask,
                            ..Default::default()
                        }),
                        2 => {
                            let mut item = source_path.clone();
                            item.order = order;
                            scene.paths.push(item);
                        }
                        3 => scene.underlines.push(Underline {
                            order,
                            pad: 0,
                            bounds,
                            content_mask: mask,
                            color: white(),
                            thickness: ScaledPixels(1.),
                            wavy: false.into(),
                        }),
                        4 => scene.monochrome_sprites.push(
                            MonochromeSprite {
                                order,
                                animation: Default::default(),
                                tile: tile(i / 2, AtlasTextureKind::Monochrome),
                                bounds,
                                content_mask: mask,
                                color: white(),
                                transformation: Default::default(),
                            },
                        ),
                        5 => scene.subpixel_sprites.push(SubpixelSprite {
                            order,
                            pad: 0,
                            tile: tile(i / 2, AtlasTextureKind::Subpixel),
                            bounds,
                            content_mask: mask,
                            color: white(),
                            transformation: Default::default(),
                        }),
                        6 => scene.polychrome_sprites.push(
                            PolychromeSprite {
                                order,
                                pad: 0,
                                tile: tile(i / 2, AtlasTextureKind::Polychrome),
                                grayscale: false.into(),
                                opacity: 1.0,
                                bounds,
                                content_mask: mask,
                                corner_radii: Default::default(),
                                coverage_tint: 0,
                            },
                        ),
                        7 => scene.surfaces.push(PaintSurface {
                            order,
                            bounds,
                            content_mask: mask,
                        }),
                        _ => unreachable!(),
                    }

                    let index = positions[kind];
                    positions[kind] += 1;

                    // Reference: primitives arrive in draw-order and kind-order.
                    // A batch can only extend through the same kind and texture.
                    if let Some(last) = expected.last_mut()
                        && last.0 == kind
                        && last.2 == index
                        && last.3 == texture
                    {
                        last.2 += 1;
                    } else {
                        expected.push((kind, index, index + 1, texture));
                    }
                }
            }
        }

        let actual = scene.batches().map(signature).collect::<Vec<_>>();

        assert_eq!(
            actual,
            expected,
            "Actual GPUI batch mismatch in scene {case}"
        );
    }
}
