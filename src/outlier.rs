use crate::types::PriceData;
use num_bigint::BigInt;

pub struct OutlierFilter;

impl OutlierFilter {
    /// Indices strictly beyond the requested basis-point distance from the median.
    /// Returns None for fewer than three prices or any non-positive price.
    pub fn outlier_indices(records: &[PriceData], max_deviation_bps: u32) -> Option<Vec<usize>> {
        if records.len() < 3 || records.iter().any(|record| record.price <= 0) {
            return None;
        }

        let mut prices: Vec<i128> = records.iter().map(|record| record.price).collect();
        prices.sort_unstable();
        let midpoint = prices.len() / 2;
        let low_midpoint = (prices.len() - 1) / 2;
        let doubled_median = BigInt::from(prices[low_midpoint]) + prices[midpoint];
        let threshold = &doubled_median * max_deviation_bps;

        Some(
            records
                .iter()
                .enumerate()
                .filter_map(|(index, record)| {
                    let distance = BigInt::from(record.price) * 2u32 - &doubled_median;
                    (distance.magnitude() * 10_000u32 > *threshold.magnitude()).then_some(index)
                })
                .collect(),
        )
    }

    /// Legacy filtering API. Prefer outlier_indices to retain provenance.
    pub fn filter_outliers(records: &[PriceData], max_deviation_ratio: f64) -> Vec<PriceData> {
        if !max_deviation_ratio.is_finite() || max_deviation_ratio < 0.0 {
            return records.to_vec();
        }
        let bps = (max_deviation_ratio * 10_000.0).floor() as u32;
        let indices = Self::outlier_indices(records, bps).unwrap_or_default();
        records
            .iter()
            .enumerate()
            .filter(|(index, _)| indices.binary_search(index).is_err())
            .map(|(_, record)| record.clone())
            .collect()
    }
}
