//! The probe of the atomics (AC-T05, first commit; plan `docs/plans/autocollisione.md` §8,
//! AC-D7): `shaders/cells.wgsl` counts random items per bucket with `atomicAdd` and turns the
//! counts into offsets in three dispatches; the table is that of a CPU reference word for
//! word, on tables from one bucket to 65 536, and the same bytes on ten runs.
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]

mod gpu_common;

use std::sync::OnceLock;

use gpu_common::{Gpu, gpu_or_skip, read};
use mou_sim::gpu::cells::{BLOCK, Cells, CellsBuffers, CellsError, CellsParams, MAX_TABLE};

fn gpu() -> Option<&'static (Gpu, Cells)> {
    static GPU: OnceLock<Option<(Gpu, Cells)>> = OnceLock::new();
    GPU.get_or_init(|| {
        let gpu = gpu_or_skip()?;
        let cells = Cells::new(&gpu.device);
        Some((gpu, cells))
    })
    .as_ref()
}

/// The bucket of `cells.wgsl`: x plus the hash of Teschner et al. 2003 of y and z, masked.
fn bucket_of(cell: [i32; 3], mask: u32) -> u32 {
    let row = cell[1].cast_unsigned().wrapping_mul(19_349_663)
        ^ cell[2].cast_unsigned().wrapping_mul(83_492_791);
    cell[0].cast_unsigned().wrapping_add(row) & mask
}

/// The table on the CPU: offsets of the buckets, then the item count.
fn reference(items: &[[i32; 4]], table: u32) -> Vec<u32> {
    let mut cells = vec![0_u32; table as usize + 1];
    for item in items {
        cells[bucket_of([item[0], item[1], item[2]], table - 1) as usize] += 1;
    }
    let mut sum = 0;
    for c in &mut cells {
        let count = *c;
        *c = sum;
        sum += count;
    }
    cells
}

/// `n` items in cells drawn from a small cube around the origin (many in the same cell, as
/// the triangles of a cloth) and a few far away and negative (all the bits of the hash).
fn items(n: usize, seed: u64) -> Vec<[i32; 4]> {
    let mut state = seed.wrapping_mul(6_364_136_223_846_793_005) | 1;
    let mut next = move || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33).cast_signed()
    };
    (0..n)
        .map(|k| {
            if k % 17 == 0 {
                let far = |v: i64| i32::try_from(v % 2_000_000_000).expect("in range");
                [far(next()), -far(next()), far(next()), 0]
            } else {
                let near = |v: i64| i32::try_from(v % 41).expect("small") - 20;
                [near(next()), near(next()), near(next()), 0]
            }
        })
        .collect()
}

/// Runs the pass `runs` times on fresh garbage in the table and the block sums; the tables
/// read back.
fn run(gpu: &Gpu, cells: &Cells, items: &[[i32; 4]], table: u32, runs: usize) -> Vec<Vec<u32>> {
    use wgpu::BufferUsages as U;
    use wgpu::util::DeviceExt;
    let params = CellsParams::new(u32::try_from(items.len()).expect("few"), table).expect("ok");
    let make = |label, bytes: &[u8], usage| {
        gpu.device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: bytes,
                usage,
            })
    };
    let padded: Vec<[i32; 4]> = if items.is_empty() {
        vec![[0; 4]]
    } else {
        items.to_vec()
    };
    let garbage = |words: u32| vec![0xDEAD_BEEF_u32; words as usize];
    let p = make(
        "test.params",
        bytemuck::bytes_of(&params),
        U::UNIFORM | U::COPY_DST,
    );
    let it = make("test.items", bytemuck::cast_slice(&padded), U::STORAGE);
    // One word past the table, which the pass must not touch.
    let c = make(
        "test.cells",
        bytemuck::cast_slice(&garbage(table + 2)),
        U::STORAGE | U::COPY_DST | U::COPY_SRC,
    );
    let b = make(
        "test.block_sums",
        bytemuck::cast_slice(&garbage(params.block_count)),
        U::STORAGE | U::COPY_DST,
    );
    let bindings = cells
        .bind(
            &gpu.device,
            &CellsBuffers {
                params: &p,
                items: &it,
                cells: &c,
                block_sums: &b,
            },
            &params,
        )
        .expect("bound");
    (0..runs)
        .map(|_| {
            gpu.queue
                .write_buffer(&c, 0, bytemuck::cast_slice(&garbage(table + 2)));
            gpu.queue
                .write_buffer(&b, 0, bytemuck::cast_slice(&garbage(params.block_count)));
            let mut encoder = gpu
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("test"),
                });
            cells.encode(&mut encoder, &bindings);
            gpu.queue.submit([encoder.finish()]);
            let words: Vec<u32> = bytemuck::pod_collect_to_vec(&read(gpu, &c));
            assert_eq!(
                words[table as usize + 1],
                0xDEAD_BEEF,
                "written past the table"
            );
            words[..=table as usize].to_vec()
        })
        .collect()
}

#[test]
fn counts_and_offsets_equal_the_cpu_same_bytes_on_ten_runs() {
    let Some((gpu, cells)) = gpu() else { return };
    eprintln!("adapter: {} ({:?})", gpu.adapter, gpu.backend);
    // Tables of one and two buckets (every item collides), under a block, one block, many
    // blocks, and the 256 blocks of a table of 65 536.
    for (k, table) in [1, 2, 64, 256, 4096, 65_536].into_iter().enumerate() {
        let items = items(5000, k as u64 + 1);
        let expected = reference(&items, table);
        let runs = run(gpu, cells, &items, table, 10);
        for (r, got) in runs.iter().enumerate() {
            assert!(
                got == &expected,
                "table {table}, run {r}: first difference at bucket {:?}",
                got.iter().zip(&expected).position(|(a, b)| a != b)
            );
        }
        assert_eq!(expected[table as usize], 5000);
    }
}

#[test]
fn counts_past_one_workgroup_and_no_items() {
    let Some((gpu, cells)) = gpu() else { return };
    // Many items in one bucket: 40 000 atomic adds to the same word.
    let same = vec![[3, -4, 5, 0]; 40_000];
    for table in [1, 1024] {
        let got = run(gpu, cells, &same, table, 2);
        assert_eq!(got[0], reference(&same, table));
        assert_eq!(got[1], got[0]);
    }
    // No item: every offset 0, the count 0.
    let got = run(gpu, cells, &[], 512, 1);
    assert_eq!(got[0], vec![0; 513]);
}

#[test]
fn the_parameters_are_checked() {
    assert_eq!(CellsParams::new(10, 3), Err(CellsError::BadTable));
    assert_eq!(CellsParams::new(10, 0), Err(CellsError::BadTable));
    assert_eq!(
        CellsParams::new(10, MAX_TABLE * 2),
        Err(CellsError::BadTable)
    );
    let p = CellsParams::new(10, 1024).expect("ok");
    assert_eq!((p.mask, p.block_count), (1023, 1024 / BLOCK));
    assert_eq!(CellsParams::new(10, 1).expect("ok").block_count, 1);
}
