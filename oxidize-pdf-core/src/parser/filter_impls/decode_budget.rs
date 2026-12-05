//! Shared resource accounting for bounded PDF stream decoders.
use std::cell::RefCell;
use std::rc::Rc;

/// Per-call cumulative limits. These are caller policy, not format restrictions.
#[derive(Debug, Clone, Copy)]
pub struct DecodeLimits {
    pub max_input_bytes: u64,
    pub max_allocation_bytes: u64,
    pub max_output_bytes: u64,
    pub max_work: u64,
    pub max_segments: u64,
    pub max_references: u64,
    pub max_pages: u64,
}

impl Default for DecodeLimits {
    fn default() -> Self {
        Self {
            max_input_bytes: 64 * 1024 * 1024,
            max_allocation_bytes: 256 * 1024 * 1024,
            max_output_bytes: 256 * 1024 * 1024,
            max_work: 256 * 1024 * 1024,
            max_segments: 65_536,
            max_references: 1_048_576,
            max_pages: 10_000,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitKind {
    Input,
    Allocation,
    Output,
    Work,
    Segments,
    References,
    Pages,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DecodeError {
    #[error("invalid encoded data: {0}")]
    InvalidData(String),
    #[error("{resource:?} limit exceeded ({limit})")]
    ResourceLimit { resource: LimitKind, limit: u64 },
    #[error("decoder allocation could not be satisfied")]
    AllocationFailed,
    #[error("unknown necessary JBIG2 extension: {0:#010x}")]
    UnknownNecessaryExtension(u32),
}

pub(crate) type DecodeResult<T> = Result<T, DecodeError>;

impl From<crate::parser::ParseError> for DecodeError {
    fn from(error: crate::parser::ParseError) -> Self {
        Self::InvalidData(error.to_string())
    }
}

impl From<DecodeError> for crate::parser::ParseError {
    fn from(error: DecodeError) -> Self {
        Self::StreamDecodeError(error.to_string())
    }
}

impl From<crate::parser::filter_impls::bitstream::BitstreamError> for DecodeError {
    fn from(error: crate::parser::filter_impls::bitstream::BitstreamError) -> Self {
        Self::InvalidData(error.to_string())
    }
}

#[derive(Clone, Copy, Default)]
struct Usage {
    input: u64,
    allocation: u64,
    output: u64,
    work: u64,
    segments: u64,
    references: u64,
    pages: u64,
}

impl Usage {
    fn get(self, kind: LimitKind) -> u64 {
        match kind {
            LimitKind::Input => self.input,
            LimitKind::Allocation => self.allocation,
            LimitKind::Output => self.output,
            LimitKind::Work => self.work,
            LimitKind::Segments => self.segments,
            LimitKind::References => self.references,
            LimitKind::Pages => self.pages,
        }
    }

    fn set(&mut self, kind: LimitKind, value: u64) {
        match kind {
            LimitKind::Input => self.input = value,
            LimitKind::Allocation => self.allocation = value,
            LimitKind::Output => self.output = value,
            LimitKind::Work => self.work = value,
            LimitKind::Segments => self.segments = value,
            LimitKind::References => self.references = value,
            LimitKind::Pages => self.pages = value,
        }
    }
}

fn limit(limits: DecodeLimits, kind: LimitKind) -> u64 {
    match kind {
        LimitKind::Input => limits.max_input_bytes,
        LimitKind::Allocation => limits.max_allocation_bytes,
        LimitKind::Output => limits.max_output_bytes,
        LimitKind::Work => limits.max_work,
        LimitKind::Segments => limits.max_segments,
        LimitKind::References => limits.max_references,
        LimitKind::Pages => limits.max_pages,
    }
}

/// One cumulative resource budget shared by segments, pages, and filter stages.
pub(crate) struct Budget {
    limits: DecodeLimits,
    used: Usage,
}

impl Budget {
    pub(crate) fn new(limits: DecodeLimits, input_len: usize) -> DecodeResult<Self> {
        let mut budget = Self {
            limits,
            used: Usage::default(),
        };
        budget.reserve(&[(LimitKind::Input, input_len as u64)])?;
        Ok(budget)
    }

    /// Reserve all charges atomically. Repeated resource entries accumulate.
    pub(crate) fn reserve(&mut self, charges: &[(LimitKind, u64)]) -> DecodeResult<()> {
        let mut used = self.used;
        for &(resource, amount) in charges {
            let limit = limit(self.limits, resource);
            let total = used
                .get(resource)
                .checked_add(amount)
                .filter(|total| *total <= limit)
                .ok_or(DecodeError::ResourceLimit { resource, limit })?;
            used.set(resource, total);
        }
        self.used = used;
        Ok(())
    }

    pub(crate) fn remaining(&self, resource: LimitKind) -> u64 {
        limit(self.limits, resource) - self.used.get(resource)
    }

    pub(crate) fn bilevel(&mut self, width: u32, height: u32) -> DecodeResult<Vec<u8>> {
        if width == 0 || height == 0 {
            return Err(invalid("zero bitmap dimension"));
        }
        let pixels = u64::from(width) * u64::from(height);
        let length = u64::from(width).div_ceil(8) * u64::from(height);
        let length_usize = usize::try_from(length).map_err(|_| DecodeError::ResourceLimit {
            resource: LimitKind::Allocation,
            limit: self.limits.max_allocation_bytes.min(usize::MAX as u64),
        })?;
        self.reserve(&[(LimitKind::Work, pixels), (LimitKind::Allocation, length)])?;
        let mut data = Vec::new();
        data.try_reserve_exact(length_usize)
            .map_err(|_| DecodeError::AllocationFailed)?;
        data.resize(length_usize, 0);
        Ok(data)
    }
}

pub(crate) fn invalid(message: &str) -> DecodeError {
    DecodeError::InvalidData(message.to_owned())
}

#[derive(Clone)]
pub(crate) struct DecodeBudget {
    budget: Rc<RefCell<Budget>>,
}

impl DecodeBudget {
    pub fn configured(limits: DecodeLimits, input: usize) -> DecodeResult<Self> {
        Ok(Self {
            budget: Rc::new(RefCell::new(Budget::new(limits, input)?)),
        })
    }

    #[cfg(test)]
    pub fn with_work_limit(output_limit: usize, pixels: u64) -> Self {
        Self::configured(
            DecodeLimits {
                max_work: pixels,
                max_output_bytes: output_limit as u64,
                ..DecodeLimits::default()
            },
            0,
        )
        .unwrap()
    }

    pub fn reserve(&mut self, charges: &[(LimitKind, u64)]) -> DecodeResult<()> {
        self.budget.borrow_mut().reserve(charges)
    }

    pub fn remaining(&self, resource: LimitKind) -> u64 {
        self.budget.borrow().remaining(resource)
    }

    pub fn ensure_available(&self, resource: LimitKind, amount: u64) -> DecodeResult<()> {
        let budget = self.budget.borrow();
        let resource_limit = limit(budget.limits, resource);
        if amount > budget.remaining(resource) {
            return Err(DecodeError::ResourceLimit {
                resource,
                limit: resource_limit,
            });
        }
        Ok(())
    }

    pub fn charge(&mut self, bytes: usize) -> DecodeResult<()> {
        self.reserve(&[(LimitKind::Allocation, bytes as u64)])
    }

    /// Reserve vector storage before initialization; counts requested capacity.
    pub fn vector<T>(&mut self, count: usize) -> DecodeResult<Vec<T>> {
        let bytes = count
            .checked_mul(std::mem::size_of::<T>())
            .and_then(|n| n.checked_add(128))
            .ok_or(DecodeError::AllocationFailed)?;
        self.charge(bytes)?;
        let mut result = Vec::new();
        result
            .try_reserve_exact(count)
            .map_err(|_| DecodeError::AllocationFailed)?;
        Ok(result)
    }

    pub fn repeat<T: Clone>(&mut self, count: usize, value: T) -> DecodeResult<Vec<T>> {
        let mut result = self.vector(count)?;
        result.resize(count, value);
        Ok(result)
    }

    pub fn copy<T: Clone>(&mut self, source: &[T]) -> DecodeResult<Vec<T>> {
        let mut result = self.vector(source.len())?;
        result.extend_from_slice(source);
        Ok(result)
    }

    pub fn pixels(&mut self, width: u32, height: u32) -> DecodeResult<()> {
        if width == 0 || height == 0 {
            return Err(invalid("zero bitmap dimension"));
        }
        self.reserve(&[(LimitKind::Work, u64::from(width) * u64::from(height))])
    }

    pub fn allocate_bitmap(
        &mut self,
        width: u32,
        height: u32,
        default: u8,
    ) -> DecodeResult<super::generic_region::Bitmap> {
        self.charge(128)?;
        let mut data = self.budget.borrow_mut().bilevel(width, height)?;
        if default != 0 {
            data.fill(255);
        }
        Ok(super::generic_region::Bitmap::from_budgeted_data(
            width, height, data,
        ))
    }

    pub fn bitmap(&mut self, width: u32, height: u32) -> DecodeResult<usize> {
        if width == 0 || height == 0 {
            return Err(invalid("zero bitmap dimension"));
        }
        let pixels = u64::from(width) * u64::from(height);
        let bytes = u64::from(width).div_ceil(8) * u64::from(height);
        self.reserve(&[
            (LimitKind::Work, pixels),
            (LimitKind::Allocation, bytes + 128),
        ])?;
        usize::try_from(bytes).map_err(|_| DecodeError::AllocationFailed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cumulative_allocations_exhaust_budget_even_when_each_fits() {
        let mut budget = DecodeBudget::configured(
            DecodeLimits {
                max_allocation_bytes: 300,
                max_work: 1000,
                ..DecodeLimits::default()
            },
            0,
        )
        .unwrap();
        assert_eq!(budget.bitmap(8, 16).unwrap(), 16);
        assert_eq!(budget.bitmap(8, 16).unwrap(), 16);
        assert!(budget.bitmap(8, 1).is_err());
    }
    #[test]
    fn repeated_composition_exhausts_pixel_budget() {
        let mut budget = DecodeBudget::with_work_limit(100, 32);
        assert_eq!(budget.bitmap(8, 4).unwrap(), 4);
        assert!(budget.bitmap(1, 1).is_err());
    }
    #[test]
    fn vector_reservation_is_fallible_and_cumulative() {
        let mut budget = DecodeBudget::configured(
            DecodeLimits {
                max_allocation_bytes: 152,
                ..DecodeLimits::default()
            },
            0,
        )
        .unwrap();
        assert_eq!(budget.repeat(3, 9u64).unwrap(), vec![9, 9, 9]);
        assert!(matches!(
            budget.repeat(1, 9u64),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Allocation,
                limit: 152
            })
        ));
    }

    #[test]
    fn unaddressable_vector_size_is_an_allocation_failure() {
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), 0).unwrap();
        assert!(matches!(
            budget.vector::<u64>(usize::MAX),
            Err(DecodeError::AllocationFailed)
        ));
    }
}
