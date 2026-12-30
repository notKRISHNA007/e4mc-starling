// When nothing is busy this costs one check. Busy, it waits at most 25 ms (half a tick) and then
// lets the game report it as before.
fn save_waits_for_entities() -> ::core::ops::ControlFlow<Result<()>> {
    let start = ::std::time::Instant::now();
    loop {
        if sunrise_sim::join_seq::visibility::passes_settled() {
            return ::core::ops::ControlFlow::Break(Ok(()));
        }
        if start.elapsed() >= ::std::time::Duration::from_millis(25) {
            return ::core::ops::ControlFlow::Continue(());
        }
        ::std::thread::sleep(::std::time::Duration::from_micros(200));
    }
}
