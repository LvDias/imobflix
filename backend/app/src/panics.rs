use std::panic::{self, PanicHookInfo};

/// The message of a panic may repeat what a person typed, so only its place goes to the log. Inside a request the
/// line has its route, as any other.
pub fn log_only_the_place() {
    panic::set_hook(Box::new(log_place));
}

pub fn log_place(info: &PanicHookInfo<'_>) {
    let (file, line) = info
        .location()
        .map_or(("unknown", 0), |place| (place.file(), place.line()));
    tracing::error!(file, line, "the code panicked");
}
