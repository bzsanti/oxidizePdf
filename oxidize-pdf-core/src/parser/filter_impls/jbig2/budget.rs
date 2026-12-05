//! Compatibility path to the shared filter resource budget.
#[cfg(test)]
pub(crate) use crate::parser::filter_impls::decode_budget::Budget;
#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::filter_impls::jbig2::{DecodeError, DecodeLimits, LimitKind};

    fn limits() -> DecodeLimits {
        DecodeLimits {
            max_input_bytes: 9,
            max_allocation_bytes: 10,
            max_output_bytes: 11,
            max_work: 12,
            max_segments: 2,
            max_references: 3,
            max_pages: 1,
        }
    }

    #[test]
    fn exact_and_one_over_each_independent_limit() {
        for (kind, limit) in [
            (LimitKind::Input, 9),
            (LimitKind::Allocation, 10),
            (LimitKind::Output, 11),
            (LimitKind::Work, 12),
            (LimitKind::Segments, 2),
            (LimitKind::References, 3),
            (LimitKind::Pages, 1),
        ] {
            let mut budget = Budget::new(limits(), 0).unwrap();
            budget.reserve(&[(kind, limit)]).unwrap();
            assert_eq!(
                budget.reserve(&[(kind, 1)]),
                Err(DecodeError::ResourceLimit {
                    resource: kind,
                    limit
                })
            );
        }
    }

    #[test]
    fn reservations_are_cumulative_and_atomic() {
        let mut budget = Budget::new(limits(), 0).unwrap();
        budget
            .reserve(&[(LimitKind::Allocation, 4), (LimitKind::Work, 6)])
            .unwrap();
        assert!(budget
            .reserve(&[(LimitKind::Allocation, 6), (LimitKind::Work, 7)])
            .is_err());
        budget
            .reserve(&[(LimitKind::Allocation, 6), (LimitKind::Work, 6)])
            .unwrap();
        assert!(budget.reserve(&[(LimitKind::Allocation, 1)]).is_err());
    }

    #[test]
    fn input_is_charged_before_any_decode() {
        assert!(Budget::new(limits(), 9).is_ok());
        assert!(matches!(
            Budget::new(limits(), 10),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Input,
                limit: 9
            })
        ));
    }

    #[test]
    fn duplicate_charges_cannot_bypass_limit_or_overflow() {
        let mut budget = Budget::new(limits(), 0).unwrap();
        assert!(budget
            .reserve(&[(LimitKind::Work, 7), (LimitKind::Work, 6)])
            .is_err());
        assert!(budget
            .reserve(&[(LimitKind::Work, u64::MAX), (LimitKind::Work, 1)])
            .is_err());
        budget.reserve(&[(LimitKind::Work, 12)]).unwrap();
    }

    #[test]
    fn maximum_u64_counter_cannot_wrap() {
        let cap = DecodeLimits {
            max_work: u64::MAX,
            ..limits()
        };
        let mut budget = Budget::new(cap, 0).unwrap();
        budget.reserve(&[(LimitKind::Work, u64::MAX)]).unwrap();
        assert_eq!(
            budget.reserve(&[(LimitKind::Work, 1)]),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Work,
                limit: u64::MAX
            })
        );
    }

    #[test]
    fn dimensions_above_old_profile_limit_are_budgeted_not_rejected() {
        let mut generous = DecodeLimits::default();
        generous.max_allocation_bytes = 9_000;
        generous.max_work = 70_000;
        let mut budget = Budget::new(generous, 0).unwrap();
        let pixels = budget.bilevel(70_000, 1).unwrap();
        assert_eq!(pixels.len(), 8_750);
        assert!(pixels.iter().all(|value| *value == 0));
    }

    #[test]
    fn zero_dimensions_and_huge_bitmaps_fail_without_allocation() {
        let mut budget = Budget::new(DecodeLimits::default(), 0).unwrap();
        assert!(matches!(
            budget.bilevel(0, 1),
            Err(DecodeError::InvalidData(_))
        ));
        assert!(matches!(
            budget.bilevel(1, 0),
            Err(DecodeError::InvalidData(_))
        ));
        assert!(matches!(
            budget.bilevel(u32::MAX, u32::MAX),
            Err(DecodeError::ResourceLimit { .. })
        ));
    }

    #[test]
    fn row_padding_is_included_in_allocation_and_pixels_in_work() {
        let mut cap = limits();
        cap.max_allocation_bytes = 4;
        cap.max_work = 18;
        let mut budget = Budget::new(cap, 0).unwrap();
        assert_eq!(budget.bilevel(9, 2).unwrap().len(), 4);
        assert!(budget.bilevel(1, 1).is_err());
        cap.max_allocation_bytes = 3;
        assert!(matches!(
            Budget::new(cap, 0).unwrap().bilevel(9, 2),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Allocation,
                limit: 3
            })
        ));
    }
}
