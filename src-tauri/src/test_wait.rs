//! Tests that wait for another thread or process wait on a deadline, not a
//! count of polls. Under a full parallel suite a fake Agent can take seconds
//! to start; on a quiet machine the wait still returns at once.

use std::time::{Duration, Instant};

/// Long enough for a loaded machine; a real hang still fails.
pub(crate) const BUDGET: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(10);

/// Whether `done` held before the budget ran out.
pub(crate) fn until(mut done: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + BUDGET;
    loop {
        if done() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(POLL);
    }
}

/// `until`, yielding to the runtime between checks.
pub(crate) async fn until_async(mut done: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + BUDGET;
    loop {
        if done() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(POLL).await;
    }
}
