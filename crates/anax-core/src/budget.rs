//! VRAM budget table with headroom (GOAL.md 6.3).
//!
//! Placement is admitted against a budget, never assumed. The budget is
//! total VRAM minus a reserve kept free for KV cache and activations.

/// VRAM budget in MiB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VramBudget {
    pub total_mib: u32,
    pub reserve_mib: u32,
}

/// Why an admission was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetError {
    ExceedsBudget {
        required_mib: u32,
        available_mib: u32,
    },
    /// The policy budget would admit it, but the device does not have the
    /// memory free right now.
    ExceedsDeviceMemory {
        required_mib: u32,
        device_free_mib: u32,
    },
}

impl VramBudget {
    /// Contract minimum target: 2 GiB VRAM.
    pub const MIN_TARGET_MIB: u32 = 2048;

    /// Default reserve for KV growth and activations.
    ///
    /// Measured: the generator peaks at 1712 MiB alone and 1967 MiB in the
    /// six-organ pool, so only 81 MiB was left under the 2048 MiB target.
    /// A 512 MiB reserve is infeasible for this generator; 64 MiB matches the
    /// worst measurement with a small margin. See docs/DECISIONS.md D11.
    pub const DEFAULT_RESERVE_MIB: u32 = 64;

    pub fn available_mib(&self) -> u32 {
        self.total_mib.saturating_sub(self.reserve_mib)
    }

    /// Admit `required_mib` of hot-set residency, or refuse with the numbers.
    pub fn admit(&self, required_mib: u32) -> Result<(), BudgetError> {
        let available_mib = self.available_mib();
        if required_mib > available_mib {
            Err(BudgetError::ExceedsBudget {
                required_mib,
                available_mib,
            })
        } else {
            Ok(())
        }
    }

    /// Admit against both the policy budget and the memory the device
    /// actually has free. The policy check runs first so its numbers win when
    /// both would refuse.
    pub fn admit_with_device_free(
        &self,
        required_mib: u32,
        device_free_mib: u32,
    ) -> Result<(), BudgetError> {
        self.admit(required_mib)?;
        if required_mib > device_free_mib {
            return Err(BudgetError::ExceedsDeviceMemory {
                required_mib,
                device_free_mib,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admits_within_budget() {
        let b = VramBudget {
            total_mib: 2048,
            reserve_mib: 512,
        };
        assert_eq!(b.available_mib(), 1536);
        assert_eq!(b.admit(1200), Ok(()));
        assert_eq!(b.admit(1536), Ok(()));
    }

    #[test]
    fn refuses_over_budget() {
        let b = VramBudget {
            total_mib: 2048,
            reserve_mib: 512,
        };
        assert_eq!(
            b.admit(1537),
            Err(BudgetError::ExceedsBudget {
                required_mib: 1537,
                available_mib: 1536
            })
        );
    }

    #[test]
    fn reserve_larger_than_total_saturates() {
        let b = VramBudget {
            total_mib: 256,
            reserve_mib: 512,
        };
        assert_eq!(b.available_mib(), 0);
        assert!(b.admit(1).is_err());
    }

    #[test]
    fn device_free_memory_caps_admission() {
        let b = VramBudget {
            total_mib: 2048,
            reserve_mib: 512,
        };
        assert_eq!(b.admit_with_device_free(1200, 1500), Ok(()));
        assert_eq!(
            b.admit_with_device_free(1200, 1000),
            Err(BudgetError::ExceedsDeviceMemory {
                required_mib: 1200,
                device_free_mib: 1000
            })
        );
        // The policy check runs first and keeps its own numbers.
        assert_eq!(
            b.admit_with_device_free(1600, 9999),
            Err(BudgetError::ExceedsBudget {
                required_mib: 1600,
                available_mib: 1536
            })
        );
    }
}
