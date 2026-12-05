//! Preserve typed resource exhaustion across the legacy ParseResult sink boundary.
use super::{ParseError, ParseResult};
use crate::parser::filter_impls::jbig2::{contracts::DecodeResult, DecodeError, LimitKind};

pub(super) struct OutputSize {
    size: usize,
    limit: usize,
    exhausted: bool,
}

impl OutputSize {
    pub fn new(limit: usize) -> Self {
        Self {
            size: 0,
            limit,
            exhausted: false,
        }
    }

    pub fn accept(&mut self, count: usize) -> ParseResult<()> {
        if count > self.limit.saturating_sub(self.size) {
            self.exhausted = true;
            return Err(ParseError::StreamDecodeError(
                "decoded stream exceeds output limit".into(),
            ));
        }
        self.size += count;
        Ok(())
    }

    pub fn finish(self, result: ParseResult<()>) -> DecodeResult<usize> {
        if self.exhausted {
            return Err(DecodeError::ResourceLimit {
                resource: LimitKind::Output,
                limit: self.limit as u64,
            });
        }
        result?;
        Ok(self.size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_accounting_does_not_wrap_or_classify_errors_by_their_text() {
        let mut exact = OutputSize::new(usize::MAX);
        exact.accept(usize::MAX).unwrap();
        assert_eq!(exact.finish(Ok(())).unwrap(), usize::MAX);
        let mut exhausted = OutputSize::new(usize::MAX);
        exhausted.accept(usize::MAX).unwrap();
        let error = exhausted.accept(1);
        assert!(
            matches!(exhausted.finish(error), Err(DecodeError::ResourceLimit { resource: LimitKind::Output, limit }) if limit == usize::MAX as u64)
        );
        let size = OutputSize::new(100);
        assert!(matches!(
            size.finish(Err(ParseError::StreamDecodeError(
                "decoded stream exceeds output limit".into()
            ))),
            Err(DecodeError::InvalidData(_))
        ));
    }
}
