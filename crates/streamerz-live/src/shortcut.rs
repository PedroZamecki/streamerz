//! The window and GPUI's platform adapters share this flag on the UI thread.
//! Only the focused recorder needs the key before text input folds it into a character.
use std::cell::Cell;

thread_local! {
    static RECORDERS: Cell<usize> = const { Cell::new(0) };
}

pub fn recording() -> bool {
    RECORDERS.get() != 0
}

/// Scoped to the UI thread. A focus transfer can start one capture before the old field blurs.
pub struct Recorder(std::marker::PhantomData<std::rc::Rc<()>>);

pub fn record() -> Recorder {
    RECORDERS.set(RECORDERS.get() + 1);
    Recorder(std::marker::PhantomData)
}

impl Drop for Recorder {
    fn drop(&mut self) {
        RECORDERS.set(RECORDERS.get() - 1);
    }
}
