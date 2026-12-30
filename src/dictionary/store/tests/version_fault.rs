//! A fault in the linked library's reported version, for the tests: no
//! installed Kyoto Cabinet or Berkeley DB reports a version the backend
//! refuses. The module exists only in the library's own tests.

use std::sync::atomic::{AtomicBool, Ordering};

/// Whether this process reports an unsupported library version.
static ARMED: AtomicBool = AtomicBool::new(false);

/// Makes the backend's `runtime_version` report a version that
/// `check_runtime_version` refuses, for the rest of this process.
pub(crate) fn report_unsupported_runtime_version() {
    ARMED.store(true, Ordering::SeqCst);
}

/// Whether [`report_unsupported_runtime_version`] was called.
pub(crate) fn armed() -> bool {
    ARMED.load(Ordering::SeqCst)
}
