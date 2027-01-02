use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::{Arc, Mutex, Weak};

use web_time::Instant;

use crate::{Budget, CostSnapshot, DeckProbeError, Result};

/// A seekable reader returned by a [`ProbeSource`].
///
/// Format crates depend on this capability instead of concrete files so the
/// same parsers can run against local files, stdin buffers, and browser bytes.
pub trait ProbeReader: Read + Seek + Send {}

impl<T> ProbeReader for T where T: Read + Seek + Send {}

pub type BoxedProbeReader = Box<dyn ProbeReader>;

/// Re-openable input for a probe execution.
///
/// Drivers may open the source more than once for independent bounded paths.
/// Implementations must therefore return a new reader positioned at byte zero
/// on every call to `open`.
pub trait ProbeSource: Send + Sync {
    fn display_name(&self) -> &str;
    fn source_kind(&self) -> &str;
    fn len(&self) -> u64;
    fn open(&self) -> Result<BoxedProbeReader>;

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn extension(&self) -> Option<String> {
        Path::new(self.display_name())
            .extension()
            .and_then(|value| value.to_str())
            .filter(|value| !value.is_empty())
            .map(str::to_ascii_lowercase)
    }
}

/// In-memory source used by WASM, stdin, tests, and embedders.
#[derive(Clone)]
pub struct MemorySource {
    display_name: String,
    source_kind: String,
    bytes: Arc<[u8]>,
}

impl MemorySource {
    pub fn new(display_name: impl Into<String>, bytes: impl Into<Arc<[u8]>>) -> Self {
        Self::with_kind(display_name, "memory", bytes)
    }

    pub fn with_kind(
        display_name: impl Into<String>,
        source_kind: impl Into<String>,
        bytes: impl Into<Arc<[u8]>>,
    ) -> Self {
        Self {
            display_name: display_name.into(),
            source_kind: source_kind.into(),
            bytes: bytes.into(),
        }
    }

    pub fn bytes(&self) -> Arc<[u8]> {
        self.bytes.clone()
    }
}

impl ProbeSource for MemorySource {
    fn display_name(&self) -> &str {
        &self.display_name
    }

    fn source_kind(&self) -> &str {
        &self.source_kind
    }

    fn len(&self) -> u64 {
        self.bytes.len() as u64
    }

    fn open(&self) -> Result<BoxedProbeReader> {
        Ok(Box::new(Cursor::new(self.bytes.clone())))
    }
}

#[derive(Debug)]
struct CostState {
    physical_bytes_read: u64,
    expanded_bytes: u64,
    random_reads: u64,
    started_at: Instant,
    budget_failure: Option<String>,
}

/// A parser opened during format identification can be consumed by the
/// selected driver once. Bind it to the exact source and budget ledger:
/// a caller reusing a driver on another context must open a fresh session.
pub struct Prepared<T> {
    owner: Weak<Mutex<CostState>>,
    value: Mutex<Option<T>>,
}

impl<T> Prepared<T> {
    pub fn new(context: &ProbeContext, value: T) -> Self {
        Self {
            owner: Arc::downgrade(&context.state),
            value: Mutex::new(Some(value)),
        }
    }

    pub fn take(&self, context: &ProbeContext) -> Result<Option<T>> {
        if !self.owner.ptr_eq(&Arc::downgrade(&context.state)) {
            return Ok(None);
        }
        Ok(self
            .value
            .lock()
            .map_err(|_| DeckProbeError::Parser("prepared session lock poisoned".into()))?
            .take())
    }
}

impl<T> Default for Prepared<T> {
    fn default() -> Self {
        Self {
            owner: Weak::new(),
            value: Mutex::new(None),
        }
    }
}

pub struct ProbeContext {
    source: Arc<dyn ProbeSource>,
    prefix: Vec<u8>,
    budget: Budget,
    state: Arc<Mutex<CostState>>,
}

impl ProbeContext {
    pub fn new(source: Arc<dyn ProbeSource>, budget: Budget) -> Result<Self> {
        if source.len() > usize::MAX as u64 {
            return Err(DeckProbeError::InvalidRequest(format!(
                "source {} is too large for this platform",
                source.display_name()
            )));
        }
        Ok(Self {
            source,
            prefix: Vec::new(),
            budget,
            state: Arc::new(Mutex::new(CostState {
                physical_bytes_read: 0,
                expanded_bytes: 0,
                random_reads: 0,
                started_at: Instant::now(),
                budget_failure: None,
            })),
        })
    }

    pub fn from_source<S>(source: S, budget: Budget) -> Result<Self>
    where
        S: ProbeSource + 'static,
    {
        Self::new(Arc::new(source), budget)
    }

    pub fn display_name(&self) -> &str {
        self.source.display_name()
    }

    pub fn source_kind(&self) -> &str {
        self.source.source_kind()
    }

    pub fn file_size(&self) -> u64 {
        self.source.len()
    }

    pub fn extension(&self) -> Option<String> {
        self.source.extension()
    }

    pub fn budget(&self) -> &Budget {
        &self.budget
    }

    pub fn read_prefix(&mut self, len: usize) -> Result<Vec<u8>> {
        self.check_time()?;
        let len = len.min(self.file_size() as usize);
        let cached = self.prefix.len().min(len);
        let mut bytes = self.prefix[..cached].to_vec();
        if cached < len {
            if (len - cached) as u64
                > self
                    .budget
                    .max_physical_bytes
                    .saturating_sub(self.cost_snapshot(false).physical_bytes_read)
            {
                return Err(DeckProbeError::BudgetExceeded(format!(
                    "requested prefix of {len} bytes exceeds remaining read budget"
                )));
            }
            let mut reader = self.open_budgeted_reader()?;
            if cached != 0 {
                reader
                    .seek(SeekFrom::Start(cached as u64))
                    .map_err(map_budget_io_error)?;
            }
            // Read in bounded chunks even when the caller raises the file limit.
            reader
                .take((len - cached) as u64)
                .read_to_end(&mut bytes)
                .map_err(map_budget_io_error)?;
            if bytes.len() != len {
                return Err(DeckProbeError::Io(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "input ended before the requested prefix",
                )));
            }
            let keep = len.min(8192);
            if cached < keep {
                self.prefix.extend_from_slice(&bytes[cached..keep]);
            }
        }
        Ok(bytes)
    }

    /// Reserve only the uncached suffix. The clock, counters and explicit
    /// overrides survive the transition from identification to execution.
    pub fn reserve_full_input(
        &mut self,
        options: &crate::ProbeOptions,
    ) -> Result<Option<crate::Diagnostic>> {
        self.check_time()?;
        let read = self.cost_snapshot(false).physical_bytes_read;
        let needed = read.saturating_add(self.file_size().saturating_sub(self.prefix.len() as u64));
        let initial = self.budget.max_physical_bytes;
        if options.level != crate::ProbeLevel::Metadata
            || options.budget.max_physical_bytes.is_some()
            || needed <= initial
        {
            return Ok(None);
        }
        if needed > crate::AUTO_READ_LIMIT {
            return Err(DeckProbeError::BudgetExceeded(format!(
                "full input requires {needed} physical bytes, automatic metadata ceiling is {}",
                crate::AUTO_READ_LIMIT
            )));
        }
        self.budget.max_physical_bytes = needed;
        if options.budget.timeout_ms.is_none() {
            // Reserve 1 ms per additional 128 KiB, capped at 900 ms total.
            let extra = (needed - initial).div_ceil(128 * 1024).min(400);
            self.budget.timeout += std::time::Duration::from_millis(extra);
        }
        Ok(Some(crate::Diagnostic {
            code: "BUDGET_EXPANDED".into(),
            level: "info".into(),
            message: format!(
                "selected path needs full input, physical limit {initial} -> {needed} bytes including {read} already read, total timeout {} ms",
                self.budget.timeout.as_millis()
            ),
        }))
    }

    pub fn read_all(&mut self) -> Result<Vec<u8>> {
        self.read_prefix(self.file_size() as usize)
    }

    pub fn open_budgeted_reader(&self) -> Result<BudgetedReader<BoxedProbeReader>> {
        Ok(BudgetedReader {
            inner: self.source.open()?,
            prefix: self.prefix.clone(),
            budget: self.budget.clone(),
            state: self.state.clone(),
            position: 0,
        })
    }

    pub fn record_expanded(&self, amount: u64) -> Result<()> {
        let mut state = self.state.lock().expect("cost state poisoned");
        let next = state.expanded_bytes.saturating_add(amount);
        if next > self.budget.max_expanded_bytes {
            let message = format!(
                "expanded bytes {next} exceed budget {}",
                self.budget.max_expanded_bytes
            );
            state.budget_failure = Some(message.clone());
            return Err(DeckProbeError::BudgetExceeded(message));
        }
        state.expanded_bytes = next;
        Ok(())
    }

    pub fn check_time(&self) -> Result<()> {
        let mut state = self.state.lock().expect("cost state poisoned");
        if state.started_at.elapsed() > self.budget.timeout {
            let message = format!("timeout of {} ms exceeded", self.budget.timeout.as_millis());
            state.budget_failure = Some(message.clone());
            return Err(DeckProbeError::BudgetExceeded(message));
        }
        Ok(())
    }

    /// Whether time is left, for a parser that cannot borrow this context.
    /// The caller still has to report the result of `check_time`.
    pub fn time_left(&self) -> impl Fn() -> bool + use<> {
        let started_at = self.state.lock().expect("cost state poisoned").started_at;
        let timeout = self.budget.timeout;
        move || started_at.elapsed() <= timeout
    }

    /// Returns the first budget failure observed by a budgeted reader.
    ///
    /// Container parsers sometimes erase the nested I/O error text (for
    /// example, ZIP may report only `i/o error`). Keeping the failure on the
    /// shared context preserves the stable `BUDGET_EXCEEDED` classification.
    pub fn budget_failure(&self) -> Option<String> {
        self.state
            .lock()
            .expect("cost state poisoned")
            .budget_failure
            .clone()
    }

    pub fn cost_snapshot(&self, include_elapsed: bool) -> CostSnapshot {
        let state = self.state.lock().expect("cost state poisoned");
        CostSnapshot {
            physical_bytes_read: state.physical_bytes_read,
            expanded_bytes: state.expanded_bytes,
            random_reads: state.random_reads,
            elapsed_ms: include_elapsed.then(|| state.started_at.elapsed().as_secs_f64() * 1000.0),
        }
    }
}

fn map_budget_io_error(error: std::io::Error) -> DeckProbeError {
    if error.to_string().contains("deckprobe") {
        DeckProbeError::BudgetExceeded(error.to_string())
    } else {
        DeckProbeError::Io(error)
    }
}

pub struct BudgetedReader<R> {
    inner: R,
    prefix: Vec<u8>,
    budget: Budget,
    state: Arc<Mutex<CostState>>,
    position: u64,
}

impl<R: Read + Seek> Read for BudgetedReader<R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        {
            let mut state = self.state.lock().expect("cost state poisoned");
            if state.started_at.elapsed() > self.budget.timeout {
                let message = "deckprobe timeout budget exceeded".to_owned();
                state.budget_failure = Some(message.clone());
                return Err(std::io::Error::other(message));
            }
            // Replay the signature to container parsers, preserving the
            // underlying cursor for subsequent reads and relative seeks.
            if self.position < self.prefix.len() as u64 {
                drop(state);
                let start = self.position as usize;
                let n = buffer.len().min(self.prefix.len() - start);
                self.position = self.inner.seek(SeekFrom::Start((start + n) as u64))?;
                buffer[..n].copy_from_slice(&self.prefix[start..start + n]);
                return Ok(n);
            }
            if state.physical_bytes_read >= self.budget.max_physical_bytes {
                let message = "deckprobe physical read budget exceeded".to_owned();
                state.budget_failure = Some(message.clone());
                return Err(std::io::Error::other(message));
            }
        }
        let remaining = {
            let state = self.state.lock().expect("cost state poisoned");
            (self.budget.max_physical_bytes - state.physical_bytes_read) as usize
        };
        let allowed = buffer.len().min(remaining);
        let read = self.inner.read(&mut buffer[..allowed])?;
        let mut state = self.state.lock().expect("cost state poisoned");
        state.physical_bytes_read += read as u64;
        self.position += read as u64;
        Ok(read)
    }
}

impl<R: Seek> Seek for BudgetedReader<R> {
    fn seek(&mut self, position: SeekFrom) -> std::io::Result<u64> {
        let previous = self.position;
        let next = self.inner.seek(position)?;
        self.position = next;
        if next != previous {
            let mut state = self.state.lock().expect("cost state poisoned");
            state.random_reads += 1;
        }
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Seek, SeekFrom};
    use std::sync::Arc;

    use super::{MemorySource, ProbeContext};
    use crate::{Budget, ProbeLevel};

    #[test]
    fn memory_source_is_reopenable_and_budgeted() {
        let source = MemorySource::new("sample.pdf", Arc::<[u8]>::from(&b"%PDF-test"[..]));
        let context = ProbeContext::from_source(source, Budget::for_level(ProbeLevel::Header))
            .expect("context");

        let mut first = context.open_budgeted_reader().expect("first reader");
        let mut prefix = [0; 5];
        first.read_exact(&mut prefix).expect("prefix");
        assert_eq!(&prefix, b"%PDF-");

        let mut second = context.open_budgeted_reader().expect("second reader");
        second.seek(SeekFrom::End(-4)).expect("seek");
        let mut suffix = String::new();
        second.read_to_string(&mut suffix).expect("suffix");
        assert_eq!(suffix, "test");
        assert_eq!(context.extension().as_deref(), Some("pdf"));
        assert_eq!(context.cost_snapshot(false).physical_bytes_read, 9);
    }

    #[test]
    fn prepared_sessions_are_bound_to_one_execution_and_consumed_once() {
        let context = || {
            ProbeContext::from_source(
                MemorySource::new("same-name", &b"bytes"[..]),
                Budget::for_level(ProbeLevel::Header),
            )
            .unwrap()
        };
        let first = context();
        let second = context();
        let session = super::Prepared::new(&first, "cached");
        assert_eq!(session.take(&second).unwrap(), None);
        assert_eq!(session.take(&first).unwrap(), Some("cached"));
        assert_eq!(session.take(&first).unwrap(), None);
    }

    #[test]
    fn signature_replay_preserves_position_and_physical_budget() {
        let mut budget = Budget::for_level(ProbeLevel::Header);
        budget.max_physical_bytes = 10;
        let mut context =
            ProbeContext::from_source(MemorySource::new("bytes", &b"0123456789"[..]), budget)
                .unwrap();
        assert_eq!(context.read_prefix(4).unwrap(), b"0123");
        let mut reader = context.open_budgeted_reader().unwrap();
        let mut buf = [0; 6];
        reader.read_exact(&mut buf).unwrap();
        assert_eq!(&buf, b"012345");
        reader.seek(SeekFrom::Current(-5)).unwrap();
        reader.read_exact(&mut buf[..3]).unwrap();
        assert_eq!(&buf[..3], b"123");
        reader.seek(SeekFrom::Start(6)).unwrap();
        reader.read_exact(&mut buf[..4]).unwrap();
        assert_eq!(&buf[..4], b"6789");
        reader.rewind().unwrap();
        reader.read_exact(&mut buf[..4]).unwrap();
        assert_eq!(&buf[..4], b"0123");
        assert_eq!(context.cost_snapshot(false).physical_bytes_read, 10);
    }

    #[test]
    fn budget_failure_survives_container_error_wrapping() {
        let source = MemorySource::new("sample.zip", Arc::<[u8]>::from(&b"0123456789"[..]));
        let mut budget = Budget::for_level(ProbeLevel::Header);
        budget.max_physical_bytes = 5;
        let context = ProbeContext::from_source(source, budget).expect("context");
        let mut reader = context.open_budgeted_reader().expect("reader");
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).expect_err("budget error");

        assert_eq!(bytes, b"01234");
        assert_eq!(
            context.budget_failure().as_deref(),
            Some("deckprobe physical read budget exceeded")
        );
    }
}
