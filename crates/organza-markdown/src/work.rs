//! The work of reading a source, counted for the tests. They hold it to a number of steps for each byte, so that no
//! text can take a time that grows faster than its length.

#[cfg(test)]
thread_local! {
    static STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Counts `steps`: each loop over the source says here how many bytes, lines or blocks it went over.
#[inline(always)]
pub(crate) fn add(steps: usize) {
    #[cfg(test)]
    STEPS.set(STEPS.get() + steps);
    #[cfg(not(test))]
    let _ = steps;
}

/// The steps that `f` took.
#[cfg(test)]
pub(crate) fn of(f: impl FnOnce()) -> usize {
    STEPS.set(0);
    f();
    STEPS.get()
}
