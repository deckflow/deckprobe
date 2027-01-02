//! A limit on the work and memory that loading one document may take.
//!
//! Small files can describe large amounts of work: overlapping objects, one
//! stream named by many revisions, long runs of compressed entries. Checking
//! the file up front misses some of them, and every new rule invites another
//! bypass. So the parser counts what it does and stops.
//!
//! The meter belongs to the calling thread. Once it stops it stays stopped,
//! so a caller that skips unreadable objects cannot continue by accident.

use std::cell::{Cell, RefCell};

use crate::{Dictionary, Object};

/// How much work passes between two looks at the clock.
const CLOCK_INTERVAL: u64 = 4096;

/// Copying and decoding are much cheaper per byte than building objects.
const BYTES_PER_UNIT: usize = 64;

/// What one parsed value takes in memory, without its own contents, and about
/// what a dictionary adds for each key.
const VALUE_BYTES: u64 = size_of::<Object>() as u64;
const KEY_BYTES: u64 = 160;

/// What a load may use.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// One unit is about one parsed value or cross-reference entry.
    pub work: u64,
    /// Bytes of parsed values and of data copied out of the file.
    pub memory: u64,
}

struct Meter {
    left: Cell<u64>,
    memory: Cell<u64>,
    until_clock: Cell<u64>,
    stopped: Cell<bool>,
    proceed: Box<dyn Fn() -> bool>,
}

thread_local! {
    static METER: RefCell<Option<Meter>> = const { RefCell::new(None) };
}

/// Run `work` within `limits`, asking `proceed` from time to time whether to
/// go on. Returns the result and whether the work ran to its end. An
/// interrupted result is incomplete and must not be used as evidence.
pub fn with_limit<T>(limits: Limits, proceed: impl Fn() -> bool + 'static, work: impl FnOnce() -> T) -> (T, bool) {
    struct Clear;
    impl Drop for Clear {
        fn drop(&mut self) {
            METER.with(|meter| *meter.borrow_mut() = None);
        }
    }

    METER.with(|meter| {
        *meter.borrow_mut() = Some(Meter {
            left: Cell::new(limits.work),
            memory: Cell::new(limits.memory),
            until_clock: Cell::new(CLOCK_INTERVAL),
            stopped: Cell::new(false),
            proceed: Box::new(proceed),
        });
    });
    let clear = Clear;
    let result = work();
    let completed = !stopped();
    drop(clear);
    (result, completed)
}

/// Record `units` of work. Returns `false` when the work has to stop.
pub(crate) fn spend(units: u64) -> bool {
    METER.with(|meter| meter.borrow().as_ref().is_none_or(|meter| meter.spend(units)))
}

/// Record work that is proportional to a number of bytes.
pub(crate) fn spend_bytes(bytes: usize) -> bool {
    bytes < BYTES_PER_UNIT || spend((bytes / BYTES_PER_UNIT) as u64)
}

/// Record one parsed value, which stays in memory.
pub(crate) fn value() -> bool {
    METER.with(|meter| {
        meter
            .borrow()
            .as_ref()
            .is_none_or(|meter| meter.keep(VALUE_BYTES) && meter.spend(1))
    })
}

/// Record a dictionary key. Its work is part of its value's.
pub(crate) fn key() -> bool {
    METER.with(|meter| meter.borrow().as_ref().is_none_or(|meter| meter.keep(KEY_BYTES)))
}

/// Record a temporary copy of a whole object.
pub(crate) fn clone_of(object: &Object) -> bool {
    match object {
        Object::Array(values) => spend(values.len() as u64) && values.iter().all(clone_of),
        Object::Dictionary(dictionary) => clone_of_entries(dictionary),
        Object::Stream(stream) => spend_bytes(stream.content.len()) && clone_of_entries(&stream.dict),
        Object::Name(bytes) | Object::String(bytes, _) => spend_bytes(bytes.len()),
        _ => true,
    }
}

fn clone_of_entries(dictionary: &Dictionary) -> bool {
    spend(dictionary.len() as u64 * 2) && dictionary.iter().all(|(_, value)| clone_of(value))
}

/// Record a copy that stays in memory.
pub(crate) fn copy(bytes: usize) -> bool {
    bytes < BYTES_PER_UNIT
        || METER.with(|meter| {
            meter
                .borrow()
                .as_ref()
                .is_none_or(|meter| meter.keep(bytes as u64) && meter.spend((bytes / BYTES_PER_UNIT) as u64))
        })
}

pub(crate) fn stopped() -> bool {
    METER.with(|meter| meter.borrow().as_ref().is_some_and(|meter| meter.stopped.get()))
}

impl Meter {
    fn keep(&self, bytes: u64) -> bool {
        match self.memory.get().checked_sub(bytes) {
            Some(left) => self.memory.set(left),
            None => self.stopped.set(true),
        }
        !self.stopped.get()
    }

    fn spend(&self, units: u64) -> bool {
        if self.stopped.get() {
            return false;
        }
        let Some(left) = self.left.get().checked_sub(units) else {
            self.stopped.set(true);
            return false;
        };
        self.left.set(left);
        match self.until_clock.get().checked_sub(units) {
            Some(rest) => self.until_clock.set(rest),
            None => {
                self.until_clock.set(CLOCK_INTERVAL);
                self.stopped.set(!(self.proceed)());
            }
        }
        !self.stopped.get()
    }
}

/// Data on its way into a decoder. Some input produces no output, so it is
/// charged as well, in steps that leave room for looks at the clock.
pub(crate) struct Input<'a> {
    pub(crate) rest: &'a [u8],
    /// How many times the usual cost of a byte this decoder takes.
    pub(crate) weight: usize,
}

impl std::io::BufRead for Input<'_> {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        if stopped() {
            return Err(std::io::Error::other("stopped at the work limit"));
        }
        Ok(&self.rest[..self.rest.len().min(4096)])
    }

    fn consume(&mut self, count: usize) {
        spend_bytes(count * self.weight);
        self.rest = &self.rest[count..];
    }
}

impl std::io::Read for Input<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        use std::io::BufRead;

        let count = self.fill_buf()?.read(buffer)?;
        self.consume(count);
        Ok(count)
    }
}

/// A reader that stops when the meter does.
pub(crate) struct Metered<R>(pub(crate) R);

impl<R: std::io::Read> std::io::Read for Metered<R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let count = self.0.read(buffer)?;
        if spend_bytes(count) {
            Ok(count)
        } else {
            Err(std::io::Error::other("stopped at the work limit"))
        }
    }
}
