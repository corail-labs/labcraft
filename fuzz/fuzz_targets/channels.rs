//! Queues and notifiers against a model (`docs/architecture.md` 14.5): on any input, a program of one queue and one notifier
//! used by loops side by side, with random operations, times, timeouts and closes, run in simulation; `scenario` says what
//! it holds. It runs on the stack of a host (`format::STACK_SIZE`), as the program does.
#![no_main]

use labcraft_format::STACK_SIZE;
use libfuzzer_sys::fuzz_target;

#[path = "channels/scenario.rs"]
mod scenario;

fuzz_target!(|bytes: &[u8]| {
    let bytes = bytes.to_vec();
    std::thread::Builder::new()
        .stack_size(STACK_SIZE)
        .spawn(move || scenario::exercise(&bytes))
        .expect("a thread")
        .join()
        .expect("the run of the input");
});
