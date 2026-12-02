use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Asset {
    Stellar(String),
    Other(String),
}

impl std::fmt::Display for Asset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Stellar(s) => write!(f, "Stellar({})", s),
            Self::Other(s) => write!(f, "Other({})", s),
        }
    }
}

impl Asset {
    pub fn is_valid_sep40_asset(&self) -> bool {
        match self {
            Self::Stellar(address) => stellar_strkey::Contract::from_string(address).is_ok(),
            Self::Other(symbol) => {
                symbol.len() <= 32
                    && symbol
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'_')
            }
        }
    }

    /// Display helper for conventional tickers. Never use it as a feed identity.
    pub fn normalized_symbol(&self) -> String {
        match self {
            Self::Stellar(s) => s.trim().to_uppercase(),
            Self::Other(s) => s.trim().to_uppercase(),
        }
    }

    pub fn matches_symbol(&self, symbol: &str) -> bool {
        self.normalized_symbol() == symbol.trim().to_uppercase()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PriceData {
    pub price: i128,
    pub timestamp: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OracleMetadata {
    pub base: Asset,
    pub decimals: u32,
    pub resolution: u32,
    pub assets: Vec<Asset>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationProfile {
    pub max_staleness_secs: u64,
    pub max_spread_bps: u32,
    pub min_tick: i128,
}

impl Default for ValidationProfile {
    fn default() -> Self {
        Self {
            max_staleness_secs: 300,
            max_spread_bps: 500,
            min_tick: 1,
        }
    }
}
