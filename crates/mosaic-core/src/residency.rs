//! Residency API: named objects placed on a tier, admitted against the VRAM
//! budget, referenced by generation-checked handles (GOAL.md 7, A10).
//!
//! A handle is not a pointer. Every use revalidates name and generation, so a
//! stale handle fails closed instead of touching a reused slot.

use crate::budget::{BudgetError, VramBudget};
use std::collections::BTreeMap;

/// Where an object lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    /// Hot set in VRAM, admitted against the budget.
    Vram,
    /// Working set in RAM.
    Ram,
    /// Library on SSD.
    Ssd,
}

/// A typed reference to one residency slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handle {
    pub name: String,
    pub generation: u64,
}

/// One placed object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Residency {
    pub tier: Tier,
    pub mib: u32,
    pub generation: u64,
}

/// Why a residency operation failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResidencyError {
    UnknownObject(String),
    StaleHandle { name: String, expected: u64, actual: u64 },
    AlreadyPresent(String),
    Budget(BudgetError),
}

/// The set of placed objects and the VRAM budget they share.
#[derive(Debug, Clone)]
pub struct ResidencyTable {
    budget: VramBudget,
    objects: BTreeMap<String, Residency>,
    next_generation: u64,
}

impl ResidencyTable {
    pub fn new(budget: VramBudget) -> Self {
        ResidencyTable { budget, objects: BTreeMap::new(), next_generation: 1 }
    }

    pub fn budget(&self) -> VramBudget {
        self.budget
    }

    pub fn used_vram_mib(&self) -> u32 {
        self.objects.values().filter(|r| r.tier == Tier::Vram).map(|r| r.mib).sum()
    }

    pub fn available_vram_mib(&self) -> u32 {
        self.budget.available_mib().saturating_sub(self.used_vram_mib())
    }

    pub fn get(&self, name: &str) -> Option<&Residency> {
        self.objects.get(name)
    }

    /// Place an object and return its handle. VRAM placement is admitted
    /// against the budget first; refusal changes nothing.
    pub fn admit(&mut self, name: impl Into<String>, mib: u32, tier: Tier) -> Result<Handle, ResidencyError> {
        let name = name.into();
        if self.objects.contains_key(&name) {
            return Err(ResidencyError::AlreadyPresent(name));
        }
        if tier == Tier::Vram {
            self.budget.admit(self.used_vram_mib() + mib).map_err(ResidencyError::Budget)?;
        }
        let generation = self.next_generation;
        self.next_generation += 1;
        self.objects.insert(name.clone(), Residency { tier, mib, generation });
        Ok(Handle { name, generation })
    }

    /// Revalidate a handle immediately before acting on it (A10).
    pub fn check(&self, handle: &Handle) -> Result<&Residency, ResidencyError> {
        let res = self.objects.get(&handle.name).ok_or_else(|| ResidencyError::UnknownObject(handle.name.clone()))?;
        if res.generation != handle.generation {
            return Err(ResidencyError::StaleHandle {
                name: handle.name.clone(),
                expected: handle.generation,
                actual: res.generation,
            });
        }
        Ok(res)
    }

    /// Move an object to another tier. VRAM admission is re-checked; a stale
    /// handle is refused.
    pub fn settle(&mut self, handle: &Handle, tier: Tier) -> Result<(), ResidencyError> {
        let current = self.check(handle)?.clone();
        if tier == Tier::Vram && current.tier != Tier::Vram {
            self.budget
                .admit(self.used_vram_mib() + current.mib)
                .map_err(ResidencyError::Budget)?;
        }
        self.objects.get_mut(&handle.name).unwrap().tier = tier;
        Ok(())
    }

    /// Remove an object. Its handles become stale.
    pub fn evict(&mut self, name: &str) -> Option<Residency> {
        self.objects.remove(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> ResidencyTable {
        ResidencyTable::new(VramBudget { total_mib: 2048, reserve_mib: 512 })
    }

    #[test]
    fn admits_vram_within_budget() {
        let mut t = table();
        let h = t.admit("generator", 900, Tier::Vram).unwrap();
        assert_eq!(t.used_vram_mib(), 900);
        t.admit("vision", 100, Tier::Vram).unwrap();
        assert_eq!(t.available_vram_mib(), 536);
        assert!(t.check(&h).is_ok());
    }

    #[test]
    fn refuses_vram_over_budget_without_side_effect() {
        let mut t = table();
        t.admit("generator", 1400, Tier::Vram).unwrap();
        let err = t.admit("too-big", 200, Tier::Vram).unwrap_err();
        assert_eq!(err, ResidencyError::Budget(BudgetError::ExceedsBudget { required_mib: 1600, available_mib: 1536 }));
        assert!(t.get("too-big").is_none());
        assert_eq!(t.used_vram_mib(), 1400);
    }

    #[test]
    fn stale_handle_fails_closed() {
        let mut t = table();
        let h = t.admit("slot", 10, Tier::Ram).unwrap();
        t.evict("slot");
        let h2 = t.admit("slot", 10, Tier::Ram).unwrap();
        assert_ne!(h.generation, h2.generation);
        assert_eq!(
            t.check(&h),
            Err(ResidencyError::StaleHandle { name: "slot".into(), expected: h.generation, actual: h2.generation })
        );
        assert!(t.check(&h2).is_ok());
    }

    #[test]
    fn settle_to_vram_rechecks_budget() {
        let mut t = table();
        t.admit("big", 1500, Tier::Vram).unwrap();
        let h = t.admit("cold", 100, Tier::Ssd).unwrap();
        assert!(matches!(t.settle(&h, Tier::Vram), Err(ResidencyError::Budget(_))));
        assert_eq!(t.get("cold").unwrap().tier, Tier::Ssd);
    }

    #[test]
    fn duplicate_name_refused() {
        let mut t = table();
        t.admit("x", 1, Tier::Ram).unwrap();
        assert_eq!(t.admit("x", 1, Tier::Ram), Err(ResidencyError::AlreadyPresent("x".into())));
    }
}
