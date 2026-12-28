use grimdawnresistor::idle::{niceness, step_back};

#[cfg(target_os = "linux")]
#[test]
fn the_search_and_the_threads_it_starts_step_back_and_the_caller_does_not() {
    let before = niceness().unwrap();
    let (own, child) = std::thread::spawn(|| {
        step_back();
        let child = std::thread::spawn(niceness).join().unwrap();
        (niceness(), child)
    })
    .join()
    .unwrap();
    assert_eq!(own, Some(19));
    // A thread started after that is as far back.
    assert_eq!(child, Some(19));
    // The thread that started the search keeps its priority: a window stays quick.
    assert_eq!(niceness(), Some(before));
}
