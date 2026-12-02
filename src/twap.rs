use crate::types::PriceData;
use num_bigint::BigInt;

pub struct TwapAggregator;

impl TwapAggregator {
    /// Linear interpolation on one series over [first timestamp, last timestamp].
    /// Rounds toward zero once, after integrating the full series.
    pub fn compute_twap(records: &[PriceData]) -> Option<i128> {
        let first = records.first()?.timestamp;
        let span = records.last()?.timestamp.checked_sub(first)?;
        if span == 0 {
            return None;
        }
        let mut doubled_area = BigInt::from(0);
        for window in records.windows(2) {
            let (left, right) = (&window[0], &window[1]);
            let interval = right.timestamp.checked_sub(left.timestamp)?;
            if interval == 0 {
                return None;
            }
            doubled_area += (BigInt::from(left.price) + right.price) * interval;
        }
        (doubled_area / (u128::from(span) * 2)).try_into().ok()
    }
}
