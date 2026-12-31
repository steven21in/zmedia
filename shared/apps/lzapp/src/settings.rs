//! What Settings asks for with `LzSettingsHost` (src/user/settingscalls.rs). Its questions
//! and their answers are in apps/settings/src/facts.rs, which the kernel is built from as well:
//! Settings is a part of the system and comes with it.

ops! {
    Answer = 1,
    // Every switch and choice as it is now; one fact.
    Dials = 2,
    Fact = 3,
    // Something was tapped; a finger is on a slider; what the rows of a list are.
    Tap = 10,
    Slide = 11,
    Rows = 12,
    // The desktop.
    Info = 20,
    Report = 21,
    Log = 22,
}

/// The answer when it failed.
pub const FAILED: u64 = u64::MAX;
