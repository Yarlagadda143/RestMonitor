use super::{
    PrefixComposition, composition_rejected, independent_sprite_regions,
    merge_damage, scene_cache, subtract_rect, suffix_damage,
};
use gpui::{
    AtlasTextureId, AtlasTextureKind, AtlasTile, Bounds, ContentMask,
    PolychromeSprite, PrimitiveBatch, Quad, RetainedBar, ScaledPixels,
    Scene, TileId, point, size, white,
};
use windows::Win32::Foundation::RECT;
use std::{hint::black_box, time::Instant};

fn rect_bounds(x: f32, y: f32, w: f32, h: f32) -> Bounds<ScaledPixels> {
    Bounds::new(
        point(ScaledPixels(x), ScaledPixels(y)),
        size(ScaledPixels(w), ScaledPixels(h)),
    )
}

fn fixture(count: usize, mode: usize, phase: usize) -> Scene {
    let mut scene = Scene::default();

    for chart in 0..4 {
        let x = 8.0 + chart as f32 * 124.0;
        let y = 32.0 + (phase % 3) as f32 * 0.25;

        let bounds = rect_bounds(x, y, 100., 80.);

        scene.polychrome_sprites.push(PolychromeSprite {
            order: 0,
            pad: 0,
            tile: AtlasTile {
                texture_id: AtlasTextureId {
                    index: 0,
                    kind: AtlasTextureKind::Polychrome,
                },
                tile_id: TileId(0),
                padding: 0,
                bounds: Default::default(),
            },
            grayscale: false.into(),
            opacity: 1.0,
            bounds,
            content_mask: ContentMask { bounds },
            corner_radii: Default::default(),
            coverage_tint: 0,
        });

        for i in 0..count {
            let bx = x + 4.0 + ((i * 7 + phase * 3) % 88) as f32;

            let workload = if mode == 3 { i % 3 } else { mode };

            let by = match workload {
                0 => y + 10.0,
                1 => y - 4.0,
                _ => y + 90.0,
            };

            let mask = rect_bounds(bx, by, 3.0, 15.0);
            let retained = i % 2 == 0;

            let ink = if retained && i % 4 == 0 {
                rect_bounds(bx, by, 3.0, 0.0)
            } else {
                mask
            };

            let index = scene.quads.len();

            scene.quads.push(Quad {
                order: 1,
                bounds: ink,
                content_mask: ContentMask { bounds: mask },
                ..Default::default()
            });

            if retained {
                scene.retained_bars.insert(
                    index,
                    RetainedBar {
                        bounds: mask,
                        ceiling: mask.top(),
                        color: white(),
                    },
                );
            }
        }
    }

    scene
}

fn result(plan: Option<PrefixComposition>) -> Option<(Vec<RECT>, Vec<RECT>)> {
    plan.map(|plan| (plan.dirty, plan.restore))
}

#[test]
fn damage_reuse_preserves_exact_renderer_output() {
    let mut cases = 0;

    for phase in 0..64 {
        for mode in 0..4 {
            for count in [1, 8, 32, 64] {
                let scene = fixture(count, mode, phase);
                let batches = scene.batches().collect::<Vec<_>>();

                let old = result(control_independent_sprite_regions(
                    &scene, &batches, 520, 160,
                ));

                let new = result(independent_sprite_regions(
                    &scene, &batches, 520, 160,
                ));

                assert!(old.is_some(), "Expected eligible composition");
                assert_eq!(old, new, "Composition mismatch in case {cases}");

                assert_eq!(
                    control_suffix_damage(&scene, &batches, 520, 160),
                    suffix_damage(&scene, &batches, 520, 160),
                    "Damage mismatch in case {cases}"
                );

                cases += 1;
            }
        }
    }

    let scene = Scene::default();
    let unsupported = [PrimitiveBatch::Shadows(0..1)];

    assert_eq!(
        control_suffix_damage(&scene, &unsupported, 520, 160),
        suffix_damage(&scene, &unsupported, 520, 160)
    );

    assert_eq!(
        control_suffix_damage(&scene, &[], 520, 160),
        suffix_damage(&scene, &[], 520, 160)
    );

    let mut scene = fixture(8, 0, 0);
    scene.polychrome_sprites[1] = scene.polychrome_sprites[0];
    let batches = scene.batches().collect::<Vec<_>>();

    assert_eq!(
        result(control_independent_sprite_regions(&scene, &batches, 520, 160)),
        result(independent_sprite_regions(&scene, &batches, 520, 160))
    );

    println!("EXACT_RENDERER_CASES={cases}");
    println!("DAMAGE_PARITY=PASS");
}

type Planner = fn(&Scene, &[PrimitiveBatch], u32, u32)
    -> Option<PrefixComposition>;

fn measure(
    scene: &Scene,
    batches: &[PrimitiveBatch],
    planner: Planner,
) -> (f64, usize) {
    let planner = black_box(planner);
    let iterations = 1500;
    let mut checksum = 0usize;

    let started = Instant::now();

    for _ in 0..iterations {
        let plan = black_box(
            planner(black_box(scene), black_box(batches), 520, 160)
        ).expect("eligible composition");

        checksum = checksum
            .wrapping_add(plan.dirty.len())
            .wrapping_add(plan.restore.len());

        black_box(plan);
    }

    (
        started.elapsed().as_secs_f64() * 1e6 / iterations as f64,
        checksum,
    )
}

#[test]
fn same_runner_damage_comparison() {
    if std::env::var_os("RESTMONITOR_DAMAGE_BENCH").is_none() {
        return;
    }

    for (name, count, mode) in [
        ("enclosed", 16, 0),
        ("crossing", 16, 1),
        ("disjoint", 16, 2),
        ("dense_mixed", 64, 3),
    ] {
        let scene = fixture(count, mode, 0);
        let batches = scene.batches().collect::<Vec<_>>();

        let _ = measure(&scene, &batches, control_independent_sprite_regions);
        let _ = measure(&scene, &batches, independent_sprite_regions);

        let mut control = Vec::new();
        let mut optimized = Vec::new();

        for round in 0..3 {
            let (c1, h1) = measure(&scene, &batches, control_independent_sprite_regions);
            let (o1, h2) = measure(&scene, &batches, independent_sprite_regions);
            let (o2, h3) = measure(&scene, &batches, independent_sprite_regions);
            let (c2, h4) = measure(&scene, &batches, control_independent_sprite_regions);

            assert_eq!(h1, h2);
            assert_eq!(h1, h3);
            assert_eq!(h1, h4);

            control.extend([c1, c2]);
            optimized.extend([o1, o2]);

            println!(
                "ROUND workload={name} round={round} control={c1:.3},{c2:.3} optimized={o1:.3},{o2:.3}"
            );
        }

        control.sort_by(f64::total_cmp);
        optimized.sort_by(f64::total_cmp);

        let c = (control[2] + control[3]) / 2.0;
        let o = (optimized[2] + optimized[3]) / 2.0;

        println!(
            "RESULT workload={name} control_us={c:.3} optimized_us={o:.3} reduction_pct={:.2}",
            (1.0 - o / c) * 100.0
        );
    }

    println!("DAMAGE_BENCHMARK=PASS");
}

fn control_suffix_damage(
    scene: &Scene,
    batches: &[PrimitiveBatch],
    width: u32,
    height: u32,
) -> Option<Vec<RECT>> {
    let mut regions = Vec::new();
    let mut include = |bounds: Bounds<ScaledPixels>, mask: ContentMask<ScaledPixels>| {
        let clipped = bounds.intersect(&mask.bounds);
        if !clipped.is_empty() {
            let rect = RECT {
                left: (clipped.left().as_f32().floor() as i32 - 1).clamp(0, width as i32),
                top: (clipped.top().as_f32().floor() as i32 - 1).clamp(0, height as i32),
                right: (clipped.right().as_f32().ceil() as i32 + 1).clamp(0, width as i32),
                bottom: (clipped.bottom().as_f32().ceil() as i32 + 1).clamp(0, height as i32),
            };
            if rect.right > rect.left && rect.bottom > rect.top {
                merge_damage(&mut regions, rect);
            }
        }
    };
    for batch in batches {
        match batch {
            // Shadows can extend beyond primitive bounds; use full presentation.
            PrimitiveBatch::Shadows(_)
            | PrimitiveBatch::NativeViews(_)
            | PrimitiveBatch::Surfaces(_) => return None,
            PrimitiveBatch::Quads(range) => {
                for i in range.clone() {
                    let item = &scene.quads[i];
                    // A retained bar can shrink to zero between paints. A
                    // stationary quad only covers its actual clipped ink.
                    let bounds = if scene.retained_bars.contains_key(&i) {
                        item.content_mask.bounds
                    } else {
                        item.bounds
                    };
                    include(bounds, item.content_mask);
                }
            }
            PrimitiveBatch::Paths(range) => {
                for item in &scene.paths[range.clone()] {
                    include(item.bounds, item.content_mask());
                }
            }
            PrimitiveBatch::Underlines(range) => {
                for item in &scene.underlines[range.clone()] {
                    include(item.bounds, item.content_mask);
                }
            }
            PrimitiveBatch::MonochromeSprites { range, .. } => {
                for item in &scene.monochrome_sprites[range.clone()] {
                    include(
                        scene_cache::glyph_bounds(item.bounds, item.transformation),
                        item.content_mask,
                    );
                }
            }
            PrimitiveBatch::SubpixelSprites { range, .. } => {
                for item in &scene.subpixel_sprites[range.clone()] {
                    include(
                        scene_cache::glyph_bounds(item.bounds, item.transformation),
                        item.content_mask,
                    );
                }
            }
            PrimitiveBatch::PolychromeSprites { range, .. } => {
                for item in &scene.polychrome_sprites[range.clone()] {
                    // A composed sprite may restore its entire mask in the
                    // shader, even outside its own bounds.
                    include(item.content_mask.bounds, item.content_mask);
                }
            }
        }
    }
    (!regions.is_empty()).then_some(regions)
}

fn control_independent_sprite_regions(
    scene: &Scene,
    batches: &[PrimitiveBatch],
    width: u32,
    height: u32,
) -> Option<PrefixComposition> {
    let mut regions: Vec<RECT> = Vec::new();
    let mut quads = Vec::new();
    let mut images = Vec::new();
    for batch in batches {
        if let PrimitiveBatch::Quads(range) = batch {
            quads.push(PrimitiveBatch::Quads(range.clone()));
            continue;
        }
        let PrimitiveBatch::PolychromeSprites { range, .. } = batch else {
            return composition_rejected("unsupported-batch");
        };
        for sprite in &scene.polychrome_sprites[range.clone()] {
            if !sprite.bounds.size.width.as_f32().is_finite()
                || !sprite.bounds.size.height.as_f32().is_finite()
                || sprite.bounds.size.width.as_f32() <= 0.
                || sprite.bounds.size.height.as_f32() <= 0.
            {
                return composition_rejected("invalid-bounds");
            }
            let mask = sprite.content_mask.bounds;
            let rect = RECT {
                left: (mask.left().as_f32().floor() as i32).clamp(0, width as i32),
                top: (mask.top().as_f32().floor() as i32).clamp(0, height as i32),
                right: (mask.right().as_f32().ceil() as i32).clamp(0, width as i32),
                bottom: (mask.bottom().as_f32().ceil() as i32).clamp(0, height as i32),
            };
            if rect.left >= rect.right || rect.top >= rect.bottom {
                continue;
            }
            // The composed vertex shader covers the complete mask; fragments
            // outside the image return the cached background. A rounded mask
            // may extend a pixel beyond an image at fractional display scales.
            if regions.iter().any(|other| {
                rect.left < other.right
                    && other.left < rect.right
                    && rect.top < other.bottom
                    && other.top < rect.bottom
            }) {
                return composition_rejected("overlapping-images");
            }
            regions.push(rect);
            images.push((rect, sprite.order));
        }
    }
    if regions.is_empty() {
        return composition_rejected("empty-regions");
    }
    let mut restore = Vec::new();
    for batch in quads {
        let PrimitiveBatch::Quads(range) = batch else {
            unreachable!()
        };
        for index in range {
            let Some(damage) = control_suffix_damage(
                scene,
                &[PrimitiveBatch::Quads(index..index + 1)],
                width,
                height,
            ) else {
                continue;
            };
            // Earlier images restore their own masks before this bar is drawn.
            // Copy only the bar's remaining background, including when its
            // restoration padding crosses the edge of a chart.
            let mut uncovered = damage;
            for (image, order) in &images {
                if *order < scene.quads[index].order
                    && uncovered.iter().any(|rect| {
                        rect.left < image.right
                            && image.left < rect.right
                            && rect.top < image.bottom
                            && image.top < rect.bottom
                    })
                {
                    uncovered = uncovered
                        .into_iter()
                        .flat_map(|rect| subtract_rect(rect, *image))
                        .collect();
                }
            }
            for rect in uncovered {
                merge_damage(&mut restore, rect);
            }
        }
    }
    if restore.iter().any(|quad| {
        regions.iter().any(|image| {
            quad.left < image.right
                && image.left < quad.right
                && quad.top < image.bottom
                && image.top < quad.bottom
        })
    }) {
        return composition_rejected("quad-restore-overlaps-image");
    }
    regions.extend_from_slice(&restore);
    Some(PrefixComposition {
        dirty: regions,
        restore,
    })
}
