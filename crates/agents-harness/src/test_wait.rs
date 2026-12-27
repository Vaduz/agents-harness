//! The waits that tests share: the upper limit of a wait for something that is expected to happen, and the wait for a stand-in that was just started. Both kinds of tests use it: the unit tests through `test_support`, the integration tests through `tests/common`.

/// Long enough that a loaded machine does not reach it. A wait for an event ends as soon as the event is seen, so the limit costs time only when the test fails. It also bounds a check that a call did not wait for something that takes longer
/// than this. It is not for a test whose subject is that something ends within a time, nor for a wait that must time out to pass.
pub const EVENT_LIMIT: std::time::Duration = std::time::Duration::from_secs(120);

/// Returns once the command line of `pid` can be read, for a test that has just started a stand-in and lets the product judge it by its command. `spawn` returns as soon as the new program has replaced the old one, and
/// the kernel fills in the arguments a little later (measured: `/proc/<pid>/cmdline` was empty right after 394 of 1500 starts of a script, load average 97). `ps` has no command to print for such a process, and the
/// product does not take it for `claude`. Where there is no `/proc`, this returns at once.
pub fn wait_for_command_line(pid: u32) {
    let started = std::time::Instant::now();
    while std::fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|line| line.is_empty()) {
        assert!(started.elapsed() < EVENT_LIMIT, "no command line for the process {pid}");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

/// As `wait_for_command_line`, and until the environment can be read too, which the kernel fills in after the arguments. Only for a process that was given variables: an empty environment stays empty.
pub fn wait_for_environment(pid: u32) {
    wait_for_command_line(pid);
    let started = std::time::Instant::now();
    while std::fs::read(format!("/proc/{pid}/environ")).is_ok_and(|raw| raw.is_empty()) {
        assert!(started.elapsed() < EVENT_LIMIT, "no environment for the process {pid}");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}
