//! What every `*_no_alloc` test shares: the counting allocator and a `main` with no harness.
//!
//! dhat counts the blocks of the whole process, whichever thread asks for them, and that is
//! wanted: work the code under test hands to a thread of its own must be seen. What must not be
//! there is anybody else. The harness of `cargo test` is somebody else: it runs the test on a
//! new thread and then writes it down among the running ones, up to five blocks on the main
//! thread. On a busy machine that thread woke up late, inside a measured window, and a test
//! failed about once in five hundred runs. So these binaries are `harness = false` in the
//! `Cargo.toml` of their crate, and the test runs on the main thread, alone.
//!
//! A new one: a `[[test]]` with `harness = false`, this file as a module, and
//! `fn main() { alone::run(the_test); }`.

use std::hint::black_box;

#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

/// Runs `test`, unless the arguments of `cargo test` ask for others.
pub fn run<F: Fn()>(test: F) {
    // The path of the function: "sew_no_alloc::a_seam_allocates_nothing".
    let path = std::any::type_name::<F>();
    let name = path.rsplit("::").next().unwrap_or(path);
    if !asked(name) {
        return;
    }
    the_counter_counts();
    test();
    println!("test {name} ... ok");
}

/// One block here and one on another thread are both seen: without this a counter that
/// stands still would pass every test.
fn the_counter_counts() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let blocks = || dhat::HeapStats::get().total_blocks;
    let before = blocks();
    drop(black_box(Vec::<u8>::with_capacity(8)));
    assert_eq!(
        blocks() - before,
        1,
        "a block of this thread is not counted"
    );

    // The thread itself costs blocks too: only what is asked for inside it is measured.
    let there = std::thread::spawn(move || {
        let before = blocks();
        drop(black_box(Vec::<u8>::with_capacity(8)));
        blocks() - before
    });
    let there = there.join().expect("the thread ends");
    assert!(there >= 1, "a block of another thread is not counted");
}

/// The part of the arguments of the harness that `cargo test` users type: names, `--exact`,
/// `--skip`, `--list` and `--ignored` (none of these tests is). The rest changes nothing here.
fn asked(name: &str) -> bool {
    let (mut names, mut skipped) = (Vec::new(), Vec::new());
    let (mut exact, mut list, mut ignored) = (false, false, false);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--exact" => exact = true,
            "--list" => list = true,
            "--ignored" => ignored = true,
            "--skip" => skipped.extend(args.next()),
            // Options with a value of their own, which is not a name.
            "--test-threads" | "--color" | "--format" | "--logfile" | "-Z" => drop(args.next()),
            other if other.starts_with('-') => {}
            _ => names.push(arg),
        }
    }
    let is = |s: &String| {
        if exact {
            name == s
        } else {
            name.contains(s.as_str())
        }
    };
    let wanted = !ignored && (names.is_empty() || names.iter().any(is)) && !skipped.iter().any(is);
    if list && wanted {
        println!("{name}: test");
    }
    wanted && !list
}
