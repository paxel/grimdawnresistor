//! Lets the game have the processor: the search steps back behind every
//! other program.

/// Puts the calling thread at the lowest priority, and with it every
/// thread it starts from then on. The search then runs on the time the
/// game next to it leaves. Linux only; elsewhere nothing changes.
#[cfg_attr(
    target_os = "linux",
    expect(unsafe_code, reason = "Linux has no safe call for the priority of a thread")
)]
pub fn step_back() {
    #[cfg(target_os = "linux")]
    {
        // SAFETY: the call takes three plain numbers and touches no memory
        // of this program. With 0 as the one to change, Linux changes the
        // calling thread alone. A refusal changes nothing and is no error
        // for the search.
        unsafe {
            libc::setpriority(libc::PRIO_PROCESS, 0, 19);
        }
    }
}

/// The niceness of the calling thread: 19 is the lowest priority, 0 the
/// usual one. `None` where it cannot be read.
#[cfg_attr(
    target_os = "linux",
    expect(unsafe_code, reason = "Linux has no safe call for the priority of a thread")
)]
pub fn niceness() -> Option<i32> {
    #[cfg(target_os = "linux")]
    {
        // SAFETY: as above; it only reads a number.
        Some(unsafe { libc::getpriority(libc::PRIO_PROCESS, 0) })
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}
