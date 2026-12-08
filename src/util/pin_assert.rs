//! Test support for the pin's asserts, which the library reproduces as panics.

/// The value of `run`, or the pin site of the assert that it panics at. Any other panic
/// goes on. A test of several assert sites reads them as values with it.
pub(crate) fn pin_site_of<T>(run: impl FnOnce() -> T) -> Result<T, String> {
    let payload = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)) {
        Ok(value) => return Ok(value),
        Err(payload) => payload,
    };
    let message = payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| {
            payload
                .downcast_ref::<&str>()
                .map(|text| (*text).to_owned())
        })
        .unwrap_or_default();
    match message.strip_prefix("the pin asserts at ") {
        Some(site) => Err(site.to_owned()),
        None => std::panic::resume_unwind(payload),
    }
}
