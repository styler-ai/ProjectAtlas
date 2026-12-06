//! Compiled capacity bounds, configured budgets, and content-free pressure.

use super::MemoryContractError;
use serde::{Deserialize, Serialize};

/// Minimum output space for the complete metadata and continuation envelope.
pub const MIN_MEMORY_RECOVERY_BYTES: u32 = 2 * 1_024;

/// Default and ceiling for a fixed set of worktree resource limits.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct MemoryBudgetLimits {
    /// Canonical encoded UTF-8 bytes retained for one record.
    pub record_bytes: u32,
    /// Total canonical encoded bytes of retained facts and agent-lane records.
    pub retained_bytes: u32,
    /// Maximum total retained rows across all scopes.
    pub rows: u32,
    /// Maximum rows dedicated to current and retained historical checkpoints.
    pub checkpoints: u32,
    /// Maximum rows returned by one recovery page.
    pub recovery_rows: u32,
    /// Maximum encoded bytes returned in one recovery payload.
    pub recovery_bytes: u32,
}

impl MemoryBudgetLimits {
    /// Hard safety ceilings that local configuration cannot raise.
    pub const MAXIMUM: Self = Self {
        record_bytes: 16 * 1_024,
        retained_bytes: 2 * 1_024 * 1_024,
        rows: 1_024,
        checkpoints: 256,
        recovery_rows: 64,
        recovery_bytes: 64 * 1_024,
    };

    /// Validate local configuration without reading or mutating stored records.
    ///
    /// # Errors
    ///
    /// Returns an error when a limit is zero, exceeds its ceiling, or cannot
    /// coexist with the other configured limits.
    pub fn validate(self) -> Result<Self, MemoryContractError> {
        let maximum = Self::MAXIMUM;
        let values = [
            (self.record_bytes, maximum.record_bytes),
            (self.retained_bytes, maximum.retained_bytes),
            (self.rows, maximum.rows),
            (self.checkpoints, maximum.checkpoints),
            (self.recovery_rows, maximum.recovery_rows),
            (self.recovery_bytes, maximum.recovery_bytes),
        ];
        if values
            .into_iter()
            .any(|(value, max)| !(1..=max).contains(&value))
            || self.recovery_bytes < MIN_MEMORY_RECOVERY_BYTES
            || self.record_bytes > self.retained_bytes
            || self.checkpoints > self.rows
            || self.recovery_rows > self.rows
        {
            return Err(MemoryContractError::InvalidBudgets);
        }
        Ok(self)
    }

    /// Report pressure without including any authored text or references.
    #[must_use]
    pub fn pressure(self, usage: MemoryUsage) -> MemoryPressure {
        let band = [
            pressure_band(usage.retained_bytes, self.retained_bytes),
            pressure_band(usage.rows, self.rows),
            pressure_band(usage.checkpoints, self.checkpoints),
        ]
        .into_iter()
        .max()
        .unwrap_or(MemoryPressureBand::Available);
        MemoryPressure {
            band,
            usage,
            limits: self,
        }
    }
}

impl Default for MemoryBudgetLimits {
    fn default() -> Self {
        Self {
            record_bytes: 4 * 1_024,
            retained_bytes: 256 * 1_024,
            rows: 128,
            checkpoints: 32,
            recovery_rows: 20,
            recovery_bytes: 16 * 1_024,
        }
    }
}

/// Measured retained rows and their canonical UTF-8 size.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryUsage {
    /// Total retained encoded bytes.
    pub retained_bytes: u32,
    /// Total retained rows.
    pub rows: u32,
    /// Current and historical checkpoint rows.
    pub checkpoints: u32,
}

/// Status of the most constrained persistent budget.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryPressureBand {
    /// Retained state occupies less than three quarters of its limits.
    Available,
    /// At least one retained resource occupies three quarters of its limit.
    Approaching,
    /// At least one retained resource has no remaining headroom.
    AtCapacity,
    /// A proposed change or newly tightened configuration requires reconciliation.
    OverBudget,
}

/// Content-free capacity report for settings, recovery, and typed update refusals.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryPressure {
    /// Highest pressure among retained bytes, rows, and checkpoints.
    pub band: MemoryPressureBand,
    /// Measurements from the same read or proposed write snapshot.
    pub usage: MemoryUsage,
    /// Applicable configured limits.
    pub limits: MemoryBudgetLimits,
}

/// Evaluate the three-quarter threshold using integer arithmetic without overflow.
fn pressure_band(used: u32, limit: u32) -> MemoryPressureBand {
    use MemoryPressureBand::{Approaching, AtCapacity, Available, OverBudget};

    match used.cmp(&limit) {
        std::cmp::Ordering::Greater => OverBudget,
        std::cmp::Ordering::Equal => AtCapacity,
        std::cmp::Ordering::Less if u64::from(used) * 4 >= u64::from(limit) * 3 => Approaching,
        std::cmp::Ordering::Less => Available,
    }
}
