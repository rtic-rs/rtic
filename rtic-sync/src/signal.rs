//! A "latest only" value store with unlimited writers and async waiting.

use crate::unsafecell::UnsafeCell;
use core::sync::atomic::Ordering::{AcqRel, Release};
use core::{future::poll_fn, task::Poll};
use rtic_common::waker_registration::CriticalSectionWakerRegistration;

#[cfg(loom)]
use loom::sync::atomic::AtomicBool;

#[cfg(not(loom))]
use portable_atomic::AtomicBool;

/// Basically an Option but for indicating
/// whether the store has been set or not
#[derive(Clone, Copy)]
pub(crate) enum Store<T> {
    Set(T),
    Unset,
}

/// A "latest only" value store with unlimited writers and async waiting.
pub struct Signal<T: Copy> {
    pub(crate) waker: CriticalSectionWakerRegistration,
    pub(crate) store: UnsafeCell<Store<T>>,
    pub(crate) seen: AtomicBool,
    pub(crate) reader_alive: AtomicBool,
}

impl<T> core::fmt::Debug for Signal<T>
where
    T: core::marker::Copy,
{
    fn fmt(&self, fmt: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        fmt.write_fmt(format_args!(
            "Signal<{}>{{ .. }}",
            core::any::type_name::<T>()
        ))
    }
}

impl<T: Copy> Default for Signal<T> {
    fn default() -> Self {
        Self::new()
    }
}

unsafe impl<T: Copy + Send> Send for Signal<T> {}
unsafe impl<T: Copy + Send> Sync for Signal<T> {}

impl<T: Copy> Signal<T> {
    /// Create a new signal.
    #[cfg(not(loom))]
    pub const fn new() -> Self {
        Self {
            waker: CriticalSectionWakerRegistration::new(),
            store: UnsafeCell::new(Store::Unset),
            seen: AtomicBool::new(false),
            reader_alive: AtomicBool::new(false),
        }
    }

    /// Create a new signal.
    #[cfg(loom)]
    pub fn new() -> Self {
        Self {
            waker: CriticalSectionWakerRegistration::new(),
            store: UnsafeCell::new(Store::Unset),
            seen: AtomicBool::new(false),
            reader_alive: AtomicBool::new(false),
        }
    }

    /// Split the signal into a writer and reader.
    ///
    /// # Panics
    /// This function calls [`Self::take_reader`] and has the same
    /// panicking behaviour.
    pub fn split(&self) -> (SignalWriter<'_, T>, SignalReader<'_, T>) {
        let reader = self.take_reader();
        let writer = self.writer();
        (writer, reader)
    }

    /// Create a writer for this signal.
    ///
    /// Many writers may exist for a [`Signal`]. However, for concurrent
    /// writes, a [`SignalReader`] is only guaranteed to observe _at least_
    /// one of the written values, not _all_ writes.
    pub const fn writer(&self) -> SignalWriter<'_, T> {
        SignalWriter { parent: self }
    }

    /// Try to take the reader for this signal.
    ///
    /// If another, non-dropped [`SignalReader`] exists for this [`Signal`],
    /// `None` is returned.
    pub fn try_take_reader(&self) -> Option<SignalReader<'_, T>> {
        if self.reader_alive.swap(true, AcqRel) {
            return None;
        }

        Some(SignalReader { parent: self })
    }

    /// Take the reader for this signal.
    ///
    /// # Panics
    /// This function panics if another [`SignalReader`] associated
    /// with this `self` is alive (i.e. non-dropped).
    pub fn take_reader(&self) -> SignalReader<'_, T> {
        let Some(reader) = self.try_take_reader() else {
            panic!("Cannot create duplicate reader for `Signal`");
        };

        reader
    }
}

/// Facilitates the writing of values to a Signal.
#[derive(Clone)]
pub struct SignalWriter<'a, T: Copy> {
    pub(crate) parent: &'a Signal<T>,
}

impl<T> core::fmt::Debug for SignalWriter<'_, T>
where
    T: core::marker::Copy,
{
    fn fmt(&self, fmt: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        fmt.write_fmt(format_args!(
            "SignalWriter<{}>{{ .. }}",
            core::any::type_name::<T>()
        ))
    }
}

impl<T: Copy> SignalWriter<'_, T> {
    /// Write a raw Store value to the Signal.
    pub(crate) fn write_inner(&mut self, value: Store<T>) {
        critical_section::with(|_| {
            let mut_ptr = self.parent.store.get_mut();
            // SAFETY: in a cs: exclusive access
            let _ = core::mem::replace(unsafe { mut_ptr.deref() }, value);

            self.parent.seen.store(false, Release);
        });

        self.parent.waker.wake();
    }

    /// Write a value to the Signal.
    pub fn write(&mut self, value: T) {
        self.write_inner(Store::Set(value));
    }

    /// Clear the stored value in the Signal (if any).
    pub fn clear(&mut self) {
        self.write_inner(Store::Unset);
    }
}

/// Facilitates the async reading of values from the Signal.
pub struct SignalReader<'a, T: Copy> {
    parent: &'a Signal<T>,
}

impl<T: Copy> Drop for SignalReader<'_, T> {
    fn drop(&mut self) {
        self.parent.reader_alive.store(false, Release);
    }
}

impl<T> core::fmt::Debug for SignalReader<'_, T>
where
    T: core::marker::Copy,
{
    fn fmt(&self, fmt: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        fmt.write_fmt(format_args!(
            "SignalReader<{}>{{ .. }}",
            core::any::type_name::<T>()
        ))
    }
}

impl<T: Copy> SignalReader<'_, T> {
    /// Immediately read and evict the latest value stored in the Signal.
    fn take(&mut self) -> Store<T> {
        critical_section::with(|_| {
            let mut_ptr = self.parent.store.get_mut();
            // SAFETY: in a cs: exclusive access
            core::mem::replace(unsafe { mut_ptr.deref() }, Store::Unset)
        })
    }

    /// Returns a pending value if present, or None if no value is available.
    ///
    /// Upon read, the stored value is evicted.
    pub fn try_read(&mut self) -> Option<T> {
        match self.take() {
            Store::Unset => None,
            Store::Set(value) => Some(value),
        }
    }

    /// Wait for a new value to be written and read it.
    ///
    /// If a value is already pending it will be returned immediately.
    ///
    /// Upon read, the stored value is evicted.
    pub async fn wait(&mut self) -> T {
        poll_fn(|ctx| {
            // Fast path: avoid registering the waker (and its extra critical section) when a value
            // is already ready.
            if let Store::Set(value) = self.take() {
                return Poll::Ready(value);
            }
            self.parent.waker.register(ctx.waker());
            match self.take() {
                Store::Unset => Poll::Pending,
                Store::Set(value) => Poll::Ready(value),
            }
        })
        .await
    }

    /// Wait for a new value to be written and read it.
    ///
    /// If a value is already pending, it will be evicted and a new
    /// value must be written for the wait to resolve.
    ///
    /// Upon read, the stored value is evicted.
    pub async fn wait_fresh(&mut self) -> T {
        self.take();
        self.wait().await
    }
}

/// Creates a split signal with `'static` lifetime.
#[macro_export]
macro_rules! make_signal {
    ( $T:ty ) => {{
        static SIGNAL: $crate::signal::Signal<$T> = $crate::signal::Signal::new();

        SIGNAL.split()
    }};
}

#[cfg(test)]
#[cfg(not(loom))]
mod tests {
    use super::*;
    use static_cell::StaticCell;

    #[test]
    fn empty() {
        let (_writer, mut reader) = make_signal!(u32);

        assert!(reader.try_read().is_none());
    }

    #[test]
    fn ping_pong() {
        let (mut writer, mut reader) = make_signal!(u32);

        writer.write(0xde);
        assert!(reader.try_read().is_some_and(|value| value == 0xde));
    }

    #[test]
    fn latest() {
        let (mut writer, mut reader) = make_signal!(u32);

        writer.write(0xde);
        writer.write(0xad);
        writer.write(0xbe);
        writer.write(0xef);
        assert!(reader.try_read().is_some_and(|value| value == 0xef));
    }

    #[test]
    fn consumption() {
        let (mut writer, mut reader) = make_signal!(u32);

        writer.write(0xaa);
        assert!(reader.try_read().is_some_and(|value| value == 0xaa));
        assert!(reader.try_read().is_none());
    }

    #[test]
    #[should_panic]
    fn no_simultaneous_multi_split() {
        fn scary_helper<'a>() -> (SignalWriter<'a, u32>, SignalReader<'a, u32>) {
            make_signal!(u32)
        }
        let (mut _writer1, mut _reader1) = scary_helper();
        let (mut _writer2, mut _reader2) = scary_helper();
    }

    #[test]
    fn allow_non_simultaneous_multi_split() {
        fn scary_helper<'a>() -> (SignalWriter<'a, u32>, SignalReader<'a, u32>) {
            make_signal!(u32)
        }

        let (writer1, reader1) = scary_helper();
        drop((writer1, reader1));

        let (mut _writer2, mut _reader2) = scary_helper();
    }

    #[test]
    fn disallow_simultaneous_multi_read() {
        let signal = Signal::<()>::new();

        let _reader1 = signal.try_take_reader();
        assert!(signal.try_take_reader().is_none());
    }

    #[test]
    fn allow_non_simultaneous_multi_read() {
        let signal = Signal::<()>::new();

        let reader1 = signal.try_take_reader().unwrap();
        drop(reader1);
        assert!(signal.try_take_reader().is_some());
    }

    #[tokio::test]
    async fn pending() {
        let (mut writer, mut reader) = make_signal!(u32);

        writer.write(0xaa);

        assert_eq!(reader.wait().await, 0xaa);
    }

    #[tokio::test]
    async fn waiting() {
        static READER: StaticCell<SignalReader<u32>> = StaticCell::new();
        let (mut writer, reader) = make_signal!(u32);

        writer.write(0xaa);

        let reader = READER.init(reader);
        let handle = tokio::spawn(reader.wait_fresh());

        tokio::task::yield_now().await; // encourage tokio executor to poll reader future
        assert!(!handle.is_finished()); // verify reader future did not resolve after poll

        writer.write(0xab);

        assert!(handle.await.is_ok_and(|value| value == 0xab));
    }
}
