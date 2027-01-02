//! Lets the game have the processor: the search steps back behind every
//! other program.

/// Puts the calling thread at the lowest priority, and with it every
/// thread it starts from then on. The search then runs on the time the
/// game next to it leaves. Linux only; elsewhere nothing changes.
pub fn step_back() {
    // Without a process named, Linux changes the calling thread alone. A
    // refusal changes nothing and is no error for the search.
    #[cfg(target_os = "linux")]
    let _ = rustix::process::setpriority_process(None, 19);
}

/// The niceness of the calling thread: 19 is the lowest priority, 0 the
/// usual one. `None` where it cannot be read.
pub fn niceness() -> Option<i32> {
    #[cfg(target_os = "linux")]
    {
        rustix::process::getpriority_process(None).ok()
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}
