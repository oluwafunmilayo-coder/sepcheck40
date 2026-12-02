use proptest::prelude::*;
use sepcheck40::{
    ConformanceChecker, FaultInjector, JitterAnalyzer, OutlierFilter, PriceData, TwapAggregator,
};

fn points(prices: &[i128], timestamps: &[u64]) -> Vec<PriceData> {
    prices
        .iter()
        .zip(timestamps)
        .map(|(&price, &timestamp)| PriceData { price, timestamp })
        .collect()
}

proptest! {
    #[test]
    fn constant_price_has_exact_twap(price: i128, gaps in prop::collection::vec(1u64..1_000_000, 1..40)) {
        let times: Vec<_> = std::iter::once(0).chain(gaps.iter().scan(0, |t, dt| {
            *t += dt;
            Some(*t)
        })).collect();
        let records = points(&vec![price; times.len()], &times);
        prop_assert_eq!(TwapAggregator::compute_twap(&records), Some(price));
    }

    #[test]
    fn valid_twap_stays_in_price_bounds(prices in prop::collection::vec(any::<i128>(), 2..60)) {
        let timestamps: Vec<_> = (1..=prices.len() as u64).map(|i| i * i).collect();
        let records = points(&prices, &timestamps);
        let average = TwapAggregator::compute_twap(&records).unwrap();
        prop_assert!(average >= *prices.iter().min().unwrap());
        prop_assert!(average <= *prices.iter().max().unwrap());
    }

    #[test]
    fn invalid_timestamp_sequences_never_yield_metrics(times in prop::collection::vec(0u64..1000, 0..30)) {
        let valid = times.len() > 1 && times.windows(2).all(|w| w[0] < w[1]);
        let records = points(&vec![1; times.len()], &times);
        prop_assert_eq!(TwapAggregator::compute_twap(&records).is_some(), valid);
        prop_assert_eq!(JitterAnalyzer::calculate(&times).is_some(), valid);
    }
}

#[test]
fn handles_extreme_values_exact_thresholds_and_future_times() {
    assert_eq!(
        TwapAggregator::compute_twap(&points(&[i128::MAX; 2], &[0, u64::MAX])),
        Some(i128::MAX)
    );
    assert_eq!(
        TwapAggregator::compute_twap(&points(&[1, 2, 3], &[0, 2, 3])),
        Some(1)
    );
    assert_eq!(
        OutlierFilter::outlier_indices(&points(&[90, 100, 110], &[0, 1, 2]), 1000),
        Some(vec![])
    );
    assert_eq!(
        OutlierFilter::outlier_indices(&points(&[89, 100, 111], &[0, 1, 2]), 1000),
        Some(vec![0, 2])
    );
    assert_eq!(
        OutlierFilter::outlier_indices(&points(&[1, 1, i128::MAX], &[0, 1, 2]), u32::MAX),
        Some(vec![2])
    );
    assert_eq!(
        OutlierFilter::outlier_indices(&points(&[1, 1], &[0, 1]), 0),
        None
    );
    assert!(!ConformanceChecker::verify_freshness(
        &PriceData {
            price: 1,
            timestamp: 2
        },
        1,
        100
    )
    .is_conformant());
    assert!(!ConformanceChecker::verify_heartbeat(&points(&[1, 1], &[0, 0]), 300).is_conformant());
}

#[test]
fn fault_injection_rejects_out_of_range_results() {
    let observations = points(&[i128::MAX], &[100]);
    assert!(FaultInjector::inject_stale_timestamp(&observations, 101).is_none());
    assert!(FaultInjector::inject_price_shock(&observations, 10_001).is_none());
    assert_eq!(
        FaultInjector::inject_price_shock(&observations, 10_000),
        Some(observations)
    );
}
