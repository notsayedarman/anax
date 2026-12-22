//! Residency state machine (D10, GOAL.md 6.3, A10): explicit host/device
//! replicas with no implicit copy and no silent fallback.
//!
//! One object moves through explicit states: `Library` (SSD only), `Host`
//! (RAM), `Device` (VRAM), `InTransfer` (pinned during a copy) and `Mirrored`
//! (both replicas exist). A conflicting read, write or transfer is an error
//! with the state named. VRAM is admitted against the budget before a transfer
//! to the device starts.
//!
//! Handles carry a generation. A handle for an evicted and re-admitted name is
//! stale and fails closed.

use crate::budget::{BudgetError, VramBudget};
use std::collections::BTreeMap;

/// Where replicas of one object live.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Replica {
    /// SSD library only, not resident.
    Library,
    /// RAM only.
    Host,
    /// VRAM only.
    Device,
    /// Both RAM and VRAM, identical.
    Mirrored,
    /// Pinned during a copy; reads and writes are refused.
    InTransfer { to_device: bool },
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
    pub replica: Replica,
    pub mib: u32,
    pub generation: u64,
}

impl Residency {
    fn uses_vram(&self) -> bool {
        // A transfer keeps its source replica alive until it completes:
        // a device copy still occupies VRAM while moving back to the host.
        matches!(
            self.replica,
            Replica::Device | Replica::Mirrored | Replica::InTransfer { .. }
        )
    }
}

/// Why a residency operation failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResidencyError {
    UnknownObject(String),
    StaleHandle {
        name: String,
        expected: u64,
        actual: u64,
    },
    AlreadyPresent(String),
    Budget(BudgetError),
    InvalidTransition {
        name: String,
        from: Replica,
        action: &'static str,
    },
    NotResident(String),
    AmbiguousReplica(String),
    InTransfer(String),
}

/// The objects of one Runtime and the VRAM budget they share.
#[derive(Debug, Clone)]
pub struct ResidencyTable {
    budget: VramBudget,
    objects: BTreeMap<String, Residency>,
    next_generation: u64,
}

impl ResidencyTable {
    pub fn new(budget: VramBudget) -> Self {
        ResidencyTable {
            budget,
            objects: BTreeMap::new(),
            next_generation: 1,
        }
    }

    pub fn budget(&self) -> VramBudget {
        self.budget
    }

    pub fn used_vram_mib(&self) -> u32 {
        self.objects
            .values()
            .filter(|r| r.uses_vram())
            .map(|r| r.mib)
            .sum()
    }

    pub fn available_vram_mib(&self) -> u32 {
        self.budget
            .available_mib()
            .saturating_sub(self.used_vram_mib())
    }

    pub fn get(&self, name: &str) -> Option<&Residency> {
        self.objects.get(name)
    }

    fn get_mut_checked(&mut self, handle: &Handle) -> Result<&mut Residency, ResidencyError> {
        let res = self
            .objects
            .get_mut(&handle.name)
            .ok_or_else(|| ResidencyError::UnknownObject(handle.name.clone()))?;
        if res.generation != handle.generation {
            return Err(ResidencyError::StaleHandle {
                name: handle.name.clone(),
                expected: handle.generation,
                actual: res.generation,
            });
        }
        Ok(res)
    }

    fn transition(
        &mut self,
        handle: &Handle,
        action: &'static str,
        allowed: &[Replica],
        next: Replica,
    ) -> Result<(), ResidencyError> {
        let res = self.get_mut_checked(handle)?;
        if !allowed.contains(&res.replica) {
            return Err(ResidencyError::InvalidTransition {
                name: handle.name.clone(),
                from: res.replica,
                action,
            });
        }
        res.replica = next;
        Ok(())
    }

    /// Register an object in the SSD library. Uses no VRAM.
    pub fn admit(&mut self, name: impl Into<String>, mib: u32) -> Result<Handle, ResidencyError> {
        let name = name.into();
        if self.objects.contains_key(&name) {
            return Err(ResidencyError::AlreadyPresent(name));
        }
        let generation = self.next_generation;
        self.next_generation += 1;
        self.objects.insert(
            name.clone(),
            Residency {
                replica: Replica::Library,
                mib,
                generation,
            },
        );
        Ok(Handle { name, generation })
    }

    /// Library -> Host (load into RAM). Explicit: nothing is copied implicitly.
    pub fn load_to_host(&mut self, handle: &Handle) -> Result<(), ResidencyError> {
        self.transition(handle, "load_to_host", &[Replica::Library], Replica::Host)
    }

    /// Host -> InTransfer to device. The VRAM budget is checked first; on
    /// refusal the state is unchanged.
    pub fn begin_transfer_to_device(&mut self, handle: &Handle) -> Result<(), ResidencyError> {
        self.begin_transfer_to_device_checked(handle, None)
    }

    /// Same transfer, also admitted against the memory the device actually
    /// has free right now.
    pub fn begin_transfer_to_device_with_free(
        &mut self,
        handle: &Handle,
        device_free_mib: u32,
    ) -> Result<(), ResidencyError> {
        self.begin_transfer_to_device_checked(handle, Some(device_free_mib))
    }

    fn begin_transfer_to_device_checked(
        &mut self,
        handle: &Handle,
        device_free_mib: Option<u32>,
    ) -> Result<(), ResidencyError> {
        let mib = {
            let res = self.get_mut_checked(handle)?;
            if res.replica != Replica::Host {
                return Err(ResidencyError::InvalidTransition {
                    name: handle.name.clone(),
                    from: res.replica,
                    action: "begin_transfer_to_device",
                });
            }
            res.mib
        };
        let required = self.used_vram_mib() + mib;
        match device_free_mib {
            Some(free) => self.budget.admit_with_device_free(required, free),
            None => self.budget.admit(required),
        }
        .map_err(ResidencyError::Budget)?;
        self.get_mut_checked(handle)?.replica = Replica::InTransfer { to_device: true };
        Ok(())
    }

    /// Device -> InTransfer back to host.
    pub fn begin_transfer_to_host(&mut self, handle: &Handle) -> Result<(), ResidencyError> {
        self.transition(
            handle,
            "begin_transfer_to_host",
            &[Replica::Device],
            Replica::InTransfer { to_device: false },
        )
    }

    /// InTransfer -> Mirrored: both replicas now hold the same bytes.
    pub fn complete_transfer(&mut self, handle: &Handle) -> Result<(), ResidencyError> {
        self.transition(
            handle,
            "complete_transfer",
            &[
                Replica::InTransfer { to_device: true },
                Replica::InTransfer { to_device: false },
            ],
            Replica::Mirrored,
        )
    }

    /// Mirrored -> Device (drop the RAM replica).
    pub fn drop_host_replica(&mut self, handle: &Handle) -> Result<(), ResidencyError> {
        self.transition(
            handle,
            "drop_host_replica",
            &[Replica::Mirrored],
            Replica::Device,
        )
    }

    /// Mirrored -> Host (drop the VRAM replica, freeing budget).
    pub fn drop_device_replica(&mut self, handle: &Handle) -> Result<(), ResidencyError> {
        self.transition(
            handle,
            "drop_device_replica",
            &[Replica::Mirrored],
            Replica::Host,
        )
    }

    /// Host -> Library (spill to SSD).
    pub fn spill_to_library(&mut self, handle: &Handle) -> Result<(), ResidencyError> {
        self.transition(
            handle,
            "spill_to_library",
            &[Replica::Host],
            Replica::Library,
        )
    }

    /// A read is allowed when the object is resident and not transferring.
    pub fn read(&self, handle: &Handle) -> Result<Replica, ResidencyError> {
        let res = self
            .objects
            .get(&handle.name)
            .ok_or_else(|| ResidencyError::UnknownObject(handle.name.clone()))?;
        if res.generation != handle.generation {
            return Err(ResidencyError::StaleHandle {
                name: handle.name.clone(),
                expected: handle.generation,
                actual: res.generation,
            });
        }
        match res.replica {
            Replica::Library => Err(ResidencyError::NotResident(handle.name.clone())),
            Replica::InTransfer { .. } => Err(ResidencyError::InTransfer(handle.name.clone())),
            other => Ok(other),
        }
    }

    /// A write needs one unambiguous replica.
    pub fn write(&mut self, handle: &Handle) -> Result<(), ResidencyError> {
        let res = self.get_mut_checked(handle)?;
        match res.replica {
            Replica::Library => Err(ResidencyError::NotResident(handle.name.clone())),
            Replica::InTransfer { .. } => Err(ResidencyError::InTransfer(handle.name.clone())),
            Replica::Mirrored => Err(ResidencyError::AmbiguousReplica(handle.name.clone())),
            Replica::Host | Replica::Device => Ok(()),
        }
    }

    /// Remove an object. Its handles become stale.
    pub fn evict(&mut self, name: &str) -> Option<Residency> {
        self.objects.remove(name)
    }

    /// Every placed object, sorted by name.
    pub fn objects(&self) -> Vec<(String, Residency)> {
        self.objects
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> ResidencyTable {
        ResidencyTable::new(VramBudget {
            total_mib: 2048,
            reserve_mib: 512,
        })
    }

    fn device_resident() -> (ResidencyTable, Handle) {
        let mut t = table();
        let h = t.admit("model", 900).unwrap();
        t.load_to_host(&h).unwrap();
        t.begin_transfer_to_device(&h).unwrap();
        t.complete_transfer(&h).unwrap();
        (t, h)
    }

    #[test]
    fn explicit_path_library_to_device() {
        let (mut t, h) = device_resident();
        assert_eq!(t.get("model").unwrap().replica, Replica::Mirrored);
        assert_eq!(t.used_vram_mib(), 900);
        t.drop_host_replica(&h).unwrap();
        assert_eq!(t.get("model").unwrap().replica, Replica::Device);
    }

    #[test]
    fn no_implicit_copy_from_library() {
        let mut t = table();
        let h = t.admit("x", 10).unwrap();
        assert!(matches!(
            t.begin_transfer_to_device(&h),
            Err(ResidencyError::InvalidTransition {
                from: Replica::Library,
                ..
            })
        ));
        assert_eq!(t.used_vram_mib(), 0);
    }

    #[test]
    fn budget_refusal_leaves_state_unchanged() {
        let mut t = table();
        let a = t.admit("big", 1400).unwrap();
        t.load_to_host(&a).unwrap();
        t.begin_transfer_to_device(&a).unwrap();
        t.complete_transfer(&a).unwrap();
        let b = t.admit("more", 200).unwrap();
        t.load_to_host(&b).unwrap();
        assert_eq!(
            t.begin_transfer_to_device(&b),
            Err(ResidencyError::Budget(BudgetError::ExceedsBudget {
                required_mib: 1600,
                available_mib: 1536
            }))
        );
        assert_eq!(t.get("more").unwrap().replica, Replica::Host);
    }

    #[test]
    fn conflicting_access_is_an_error() {
        let mut t = table();
        let h = t.admit("x", 10).unwrap();
        assert_eq!(t.read(&h), Err(ResidencyError::NotResident("x".into())));
        t.load_to_host(&h).unwrap();
        t.begin_transfer_to_device(&h).unwrap();
        assert_eq!(t.read(&h), Err(ResidencyError::InTransfer("x".into())));
        assert_eq!(t.write(&h), Err(ResidencyError::InTransfer("x".into())));
        t.complete_transfer(&h).unwrap();
        assert_eq!(
            t.write(&h),
            Err(ResidencyError::AmbiguousReplica("x".into()))
        );
        t.drop_device_replica(&h).unwrap();
        assert_eq!(t.write(&h), Ok(()));
    }

    #[test]
    fn host_transfer_keeps_vram_reserved() {
        let mut t = table();
        let a = t.admit("a", 1400).unwrap();
        t.load_to_host(&a).unwrap();
        t.begin_transfer_to_device(&a).unwrap();
        t.complete_transfer(&a).unwrap();
        t.drop_host_replica(&a).unwrap();
        t.begin_transfer_to_host(&a).unwrap();
        assert_eq!(
            t.used_vram_mib(),
            1400,
            "the device copy still exists during the transfer"
        );
        let b = t.admit("b", 200).unwrap();
        t.load_to_host(&b).unwrap();
        assert_eq!(
            t.begin_transfer_to_device(&b),
            Err(ResidencyError::Budget(BudgetError::ExceedsBudget {
                required_mib: 1600,
                available_mib: 1536
            }))
        );
    }

    #[test]
    fn stale_handle_fails_closed() {
        let mut t = table();
        let h = t.admit("slot", 10).unwrap();
        t.evict("slot");
        let h2 = t.admit("slot", 10).unwrap();
        assert_ne!(h.generation, h2.generation);
        assert_eq!(
            t.read(&h),
            Err(ResidencyError::StaleHandle {
                name: "slot".into(),
                expected: h.generation,
                actual: h2.generation
            })
        );
    }

    #[test]
    fn spill_returns_to_library_and_frees_nothing_implicitly() {
        let mut t = table();
        let h = t.admit("x", 10).unwrap();
        t.load_to_host(&h).unwrap();
        t.spill_to_library(&h).unwrap();
        assert_eq!(t.get("x").unwrap().replica, Replica::Library);
        assert_eq!(t.read(&h), Err(ResidencyError::NotResident("x".into())));
    }

    #[test]
    fn device_free_memory_refuses_even_when_policy_would_admit() {
        let mut t = table();
        let h = t.admit("x", 900).unwrap();
        t.load_to_host(&h).unwrap();
        assert_eq!(
            t.begin_transfer_to_device_with_free(&h, 500),
            Err(ResidencyError::Budget(BudgetError::ExceedsDeviceMemory {
                required_mib: 900,
                device_free_mib: 500
            }))
        );
        assert_eq!(
            t.get("x").unwrap().replica,
            Replica::Host,
            "state unchanged"
        );
        assert_eq!(t.used_vram_mib(), 0);
        assert!(t.begin_transfer_to_device_with_free(&h, 1000).is_ok());
    }
}
