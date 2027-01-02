//! The stop points of a writer. In the executable that is distributed
//! `stop` does nothing. With the feature `failpoints`, which only the
//! tests build, the process ends at the point that the variable
//! `AILDB_STOP` of its environment names, as a process that was killed
//! there would: without another byte written and with nothing undone.
//!
//! With the feature a test of the library may also say what is done
//! once at a point (`then`), as another process would do it there.
//!
//! `fails` is for what a test cannot have the system refuse, or
//! cannot bring about for its size: with the feature it says that the
//! point which `fail` named is to fail, and without it that none is.

#[cfg(not(feature = "failpoints"))]
#[inline(always)]
pub fn stop(_point: &str) {}

#[cfg(feature = "failpoints")]
pub fn stop(point: &str) {
    if std::env::var("AILDB_STOP").is_ok_and(|p| p == point) {
        std::process::abort();
    }
    // what a test said is to be done here is taken out before it is
    // called, so that it may come to a point itself
    let then = {
        let mut at = THEN.lock().unwrap_or_else(|e| e.into_inner());
        match at.as_ref() {
            Some((named, _)) if named == point => at.take(),
            _ => None,
        }
    };
    if let Some((_, mut then)) = then {
        then();
    }
}

#[cfg(feature = "failpoints")]
type Then = Box<dyn FnMut() + Send>;

#[cfg(feature = "failpoints")]
static THEN: std::sync::Mutex<Option<(String, Then)>> = std::sync::Mutex::new(None);

/// What is done the next time this process comes to the point, once:
/// what another process would do to the file just then. It is of the
/// whole process: a test that names one is alone in its file.
#[cfg(feature = "failpoints")]
pub fn then(point: &str, then: impl FnMut() + Send + 'static) {
    *THEN.lock().unwrap_or_else(|e| e.into_inner()) = Some((point.to_string(), Box::new(then)));
}

#[cfg(not(feature = "failpoints"))]
#[inline(always)]
pub fn fails(_point: &str) -> bool {
    false
}

#[cfg(feature = "failpoints")]
static FAILS: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Whether the point is the one a test said is to fail.
#[cfg(feature = "failpoints")]
pub fn fails(point: &str) -> bool {
    let named = FAILS.lock().unwrap_or_else(|e| e.into_inner());
    named.as_deref() == Some(point)
}

/// The point that is to fail in this process from now on, or none.
/// It is of the whole process: a test that names one is alone in its
/// file.
#[cfg(feature = "failpoints")]
pub fn fail(point: Option<&str>) {
    *FAILS.lock().unwrap_or_else(|e| e.into_inner()) = point.map(str::to_string);
}

#[cfg(not(feature = "failpoints"))]
#[inline(always)]
pub fn count(_point: &str) {}

#[cfg(feature = "failpoints")]
static COUNTS: std::sync::Mutex<std::collections::BTreeMap<String, u64>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

/// Counts that the process came to the point, for a test that asks how
/// often something was done, or that it was not (`counted`).
#[cfg(feature = "failpoints")]
pub fn count(point: &str) {
    let mut counts = COUNTS.lock().unwrap_or_else(|e| e.into_inner());
    *counts.entry(point.to_string()).or_default() += 1;
}

/// How often this process came to the point. It is of the whole
/// process: a test that asks it is alone in its file.
#[cfg(feature = "failpoints")]
pub fn counted(point: &str) -> u64 {
    let counts = COUNTS.lock().unwrap_or_else(|e| e.into_inner());
    counts.get(point).copied().unwrap_or(0)
}
