use crate::types::PriceData;

pub struct FaultInjector;

impl FaultInjector {
    /// Moves all timestamps back by the same offset. An underflow rejects the injection.
    pub fn inject_stale_timestamp(records: &[PriceData], offset: u64) -> Option<Vec<PriceData>> {
        records
            .iter()
            .map(|record| {
                Some(PriceData {
                    price: record.price,
                    timestamp: record.timestamp.checked_sub(offset)?,
                })
            })
            .collect()
    }

    /// Multiplies by a non-negative ratio expressed as basis points. 10,000 means 1×.
    /// Rounds toward zero and rejects any result outside i128.
    pub fn inject_price_shock(
        records: &[PriceData],
        multiplier_bps: u32,
    ) -> Option<Vec<PriceData>> {
        records
            .iter()
            .map(|record| {
                let price = (num_bigint::BigInt::from(record.price) * multiplier_bps / 10_000u32)
                    .try_into()
                    .ok()?;
                Some(PriceData {
                    price,
                    timestamp: record.timestamp,
                })
            })
            .collect()
    }

    /// Simulates a corrupted oracle node publishing unordered or inverted ledger timestamps.
    pub fn inject_inverted_timestamps(records: &[PriceData]) -> Vec<PriceData> {
        let mut corrupted = records.to_vec();
        if corrupted.len() >= 2 {
            // Swap first two timestamps to trigger monotonicity failure
            let t0 = corrupted[0].timestamp;
            let t1 = corrupted[1].timestamp;
            corrupted[0].timestamp = t1;
            corrupted[1].timestamp = t0;
        }
        corrupted
    }
}
