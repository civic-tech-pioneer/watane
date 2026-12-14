//! One crate, two worlds: `--features maker` builds mod A, `--features keeper` builds B and C.

#[cfg(feature = "maker")]
mod maker {
    use std::cell::Cell;
    wit_bindgen::generate!({ world: "maker", path: "../wit" });
    use exports::probe::objects::counters::{Guest, GuestCounter, Counter as CounterRes, GoneError};

    use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
    // Not thread_local!: on wasm32-wasip3 a thread_local did not keep its value between
    // export calls (each call saw a fresh one), so plain statics are used.
    static LANDED: AtomicU32 = AtomicU32::new(0);
    static LIVE: AtomicU32 = AtomicU32::new(0);
    fn land() {
        LANDED.fetch_add(1, SeqCst);
    }

    pub struct Counter(Cell<u32>);
    impl Drop for Counter {
        fn drop(&mut self) {
            LIVE.fetch_sub(1, SeqCst);
        }
    }
    impl GuestCounter for Counter {
        fn new(start: u32) -> Self {
            LIVE.fetch_add(1, SeqCst);
            Counter(Cell::new(start))
        }
        fn inc(&self) {
            land();
            self.0.set(self.0.get() + 1);
        }
        fn get(&self) -> u32 {
            land();
            self.0.get()
        }
        fn inc_checked(&self) -> Result<(), GoneError> {
            land();
            self.0.set(self.0.get() + 1);
            Ok(())
        }
        fn get_checked(&self) -> Result<u32, GoneError> {
            land();
            Ok(self.0.get())
        }
    }
    struct A;
    impl Guest for A {
        type Counter = Counter;
        fn make(start: u32) -> CounterRes {
            CounterRes::new(Counter::new(start))
        }
        fn landed() -> u32 {
            LANDED.load(SeqCst)
        }
        fn live() -> u32 {
            LIVE.load(SeqCst)
        }
    }
    export!(A);
}

#[cfg(feature = "keeper")]
mod keeper {
    use std::cell::{Cell, RefCell};
    wit_bindgen::generate!({ world: "keeper", path: "../wit" });
    use probe::objects::counters::{Counter, GoneError, make};

    /// A single-threaded guest's global; thread_local! did not persist between calls.
    struct Global<T>(T);
    unsafe impl<T> Sync for Global<T> {}
    impl<T> Global<T> {
        fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
            f(&self.0)
        }
    }
    static KEPT: Global<RefCell<Option<Counter>>> = Global(RefCell::new(None));
    static STALE: Global<Cell<Option<u32>>> = Global(Cell::new(None));
    fn with_kept<R>(f: impl FnOnce(&Counter) -> R) -> R {
        KEPT.with(|k| f(k.borrow().as_ref().expect("nothing kept")))
    }

    struct K;
    impl exports::probe::objects::sink::Guest for K {
        /// C's side of a pass: use the counter, then keep it.
        fn take(c: Counter) -> u32 {
            c.inc();
            let v = c.get();
            KEPT.with(|k| *k.borrow_mut() = Some(c));
            v
        }
    }
    impl exports::probe::objects::holder::Guest for K {
        fn keep(c: Counter) {
            KEPT.with(|k| *k.borrow_mut() = Some(c));
        }
        fn has_kept() -> bool {
            KEPT.with(|k| k.borrow().is_some())
        }
        fn make_and_keep(start: u32) {
            let c = make(start);
            c.inc();
            KEPT.with(|k| *k.borrow_mut() = Some(c));
        }
        fn poke() -> Result<u32, GoneError> {
            with_kept(|c| c.get_checked())
        }
        fn peek_plain() -> u32 {
            with_kept(|c| c.get())
        }
        fn inc_plain() {
            with_kept(|c| c.inc())
        }
        fn pass_kept() -> u32 {
            let c = KEPT.with(|k| k.borrow_mut().take()).expect("nothing kept");
            // Remember the raw handle index so `stale-get` can try to reuse it.
            STALE.with(|s| s.set(Some(c.handle())));
            probe::objects::sink::take(c)
        }
        fn drop_kept() {
            KEPT.with(|k| k.borrow_mut().take());
        }
        /// inc-checked until the first error; returns how many succeeded.
        fn hammer(n: u32) -> u32 {
            with_kept(|c| {
                let mut ok = 0;
                for _ in 0..n {
                    match c.inc_checked() {
                        Ok(()) => ok += 1,
                        Err(_) => break,
                    }
                }
                ok
            })
        }
        /// Uses the handle index B had before passing the counter on.
        fn stale_get() -> u32 {
            let raw = STALE.with(Cell::get).expect("no stale handle");
            let c = unsafe { Counter::from_handle(raw) };
            let v = c.get();
            core::mem::forget(c);
            v
        }
        fn quick() -> u32 {
            7
        }
    }
    export!(K);
}
