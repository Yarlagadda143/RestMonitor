use std::hint::black_box;
use std::time::Instant;

type DrawOrder = u32;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum PrimitiveKind {
    Shadow,
    Quad,
    Path,
    Underline,
    MonochromeSprite,
    SubpixelSprite,
    PolychromeSprite,
    Surface,
    NativeView,
}

#[path = "../../vendor/gpui-pre/src/scene/argus_batch_heads.rs"]
mod argus_batch_heads;

type Head = (Option<DrawOrder>, PrimitiveKind);
type Heads = [Head; 9];
type Selection = (Head, Head);
type Select = fn(Heads) -> Selection;

const KINDS: [PrimitiveKind; 9] = [
    PrimitiveKind::Shadow,
    PrimitiveKind::Quad,
    PrimitiveKind::Path,
    PrimitiveKind::Underline,
    PrimitiveKind::MonochromeSprite,
    PrimitiveKind::SubpixelSprite,
    PrimitiveKind::PolychromeSprite,
    PrimitiveKind::Surface,
    PrimitiveKind::NativeView,
];

#[inline(never)]
fn control(mut heads: Heads) -> Selection {
    heads.sort_by_key(|(order, kind)| (order.unwrap_or(u32::MAX), *kind));
    (heads[0], heads[1])
}

#[inline(never)]
fn optimized(heads: Heads) -> Selection {
    argus_batch_heads::two_batch_heads(heads)
}

#[test]
fn exhaustive_head_selection_parity() {
    let values = [None, Some(0), Some(1), Some(u32::MAX)];
    let total = 4usize.pow(9);

    for case in 0..total {
        let mut state = case;
        let heads = std::array::from_fn(|i| {
            let head = (values[state % 4], KINDS[i]);
            state /= 4;
            head
        });

        assert_eq!(
            control(heads),
            optimized(heads),
            "Mismatch for case {case}"
        );
    }

    println!("EXHAUSTIVE_CASES={total}");
    println!("SELECTION_PARITY=PASS");
}

fn random(state: &mut u64) -> u32 {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1);

    (*state >> 32) as u32
}

fn fixture(occupancy: u32) -> Vec<Heads> {
    let mut state = 81023u64;

    (0..4096)
        .map(|_| {
            std::array::from_fn(|i| {
                let active = random(&mut state) % 100 < occupancy;
                let order = random(&mut state) % 32;
                (active.then_some(order), KINDS[i])
            })
        })
        .collect()
}

fn measure(data: &[Heads], select: Select) -> (f64, u64) {
    let select = black_box(select);
    let mut checksum = 0u64;
    let repeats = 128;

    let started = Instant::now();

    for _ in 0..repeats {
        for heads in data {
            let (first, second) = black_box(select(black_box(*heads)));

            checksum = checksum
                .wrapping_add(first.0.unwrap_or(u32::MAX) as u64)
                .wrapping_add(second.0.unwrap_or(u32::MAX) as u64)
                .wrapping_add(first.1 as u64)
                .wrapping_add(second.1 as u64);
        }
    }

    let ns = started.elapsed().as_secs_f64() * 1e9
        / (data.len() * repeats) as f64;

    (ns, black_box(checksum))
}

#[test]
fn same_runner_microbenchmark() {
    if std::env::var_os("RESTMONITOR_HEAD_BENCH").is_none() {
        return;
    }

    for (name, occupancy) in [
        ("sparse", 30),
        ("mixed", 65),
        ("dense", 100),
    ] {
        let data = fixture(occupancy);

        for heads in &data {
            assert_eq!(control(*heads), optimized(*heads));
        }

        let _ = measure(&data, control);
        let _ = measure(&data, optimized);

        let mut controls = Vec::new();
        let mut optimized_times = Vec::new();

        for round in 0..3 {
            let (c1, h1) = measure(&data, control);
            let (o1, h2) = measure(&data, optimized);
            let (o2, h3) = measure(&data, optimized);
            let (c2, h4) = measure(&data, control);

            assert_eq!(h1, h2);
            assert_eq!(h1, h3);
            assert_eq!(h1, h4);

            controls.extend([c1, c2]);
            optimized_times.extend([o1, o2]);

            println!(
                "ROUND workload={name} round={round} control={c1:.3},{c2:.3} optimized={o1:.3},{o2:.3}"
            );
        }

        controls.sort_by(f64::total_cmp);
        optimized_times.sort_by(f64::total_cmp);

        let c = (controls[2] + controls[3]) / 2.0;
        let o = (optimized_times[2] + optimized_times[3]) / 2.0;

        println!(
            "RESULT workload={name} control_ns={c:.3} optimized_ns={o:.3} reduction_pct={:.2}",
            (1.0 - o / c) * 100.0
        );
    }

    println!("BENCHMARK_COMPLETED=PASS");
}
