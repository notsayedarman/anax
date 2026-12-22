//! Rust adapter over llama.cpp sequence state save/restore.
//!
//! The C shim (`shim.cpp`) keeps `llama.h` structs on the C++ side; this crate
//! owns opaque handles and exposes safe save/restore for branching KV memory.
//! A restored state must reproduce the next-token logits bit-for-bit; the
//! integration test checks exactly that.

pub mod branching;
pub use branching::BranchingKv;

use std::ffi::{CString, c_char, c_float, c_int, c_void};

unsafe extern "C" {
    fn kv_load_model(path: *const c_char) -> *mut c_void;
    fn kv_free_model(m: *mut c_void);
    fn kv_vocab_size(m: *mut c_void) -> c_int;
    fn kv_new_ctx(
        m: *mut c_void,
        n_ctx: c_int,
        n_batch: c_int,
        n_seq_max: c_int,
        threads: c_int,
    ) -> *mut c_void;
    fn kv_free_ctx(c: *mut c_void);
    fn kv_tokenize(m: *mut c_void, text: *const c_char, out: *mut c_int, cap: c_int) -> c_int;
    fn kv_decode_prompt(c: *mut c_void, toks: *const c_int, n: c_int) -> c_int;
    fn kv_decode_one(
        c: *mut c_void,
        tok: c_int,
        pos: c_int,
        seq: c_int,
        out: *mut c_float,
        n_vocab: c_int,
    ) -> c_int;
    fn kv_last_logits(c: *mut c_void, out: *mut c_float, n_vocab: c_int) -> c_int;
    fn kv_state_size(c: *mut c_void, seq: c_int) -> u64;
    fn kv_state_save(c: *mut c_void, seq: c_int, dst: *mut c_void, cap: u64) -> u64;
    fn kv_state_restore(c: *mut c_void, seq: c_int, src: *const c_void, size: u64) -> u64;
    fn kv_model_size(m: *mut c_void) -> u64;
    fn kv_ctx_state_size(c: *mut c_void) -> u64;
    fn kv_seq_rm(c: *mut c_void, seq: c_int) -> c_int;
    fn kv_device_count() -> c_int;
    fn kv_device_info(
        index: c_int,
        name: *mut c_char,
        name_cap: c_int,
        free_bytes: *mut u64,
        total_bytes: *mut u64,
    ) -> c_int;
}

/// One compute device as the linked ggml build reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceMemory {
    pub name: String,
    pub free_bytes: u64,
    pub total_bytes: u64,
}

impl DeviceMemory {
    pub fn free_mib(&self) -> u32 {
        (self.free_bytes / (1024 * 1024)) as u32
    }

    pub fn total_mib(&self) -> u32 {
        (self.total_bytes / (1024 * 1024)) as u32
    }
}

/// Every backend device of the linked ggml build, with its real memory.
/// This is the allocator's own view, not a caller-supplied budget.
pub fn device_memory() -> Vec<DeviceMemory> {
    let count = unsafe { kv_device_count() };
    let mut out = Vec::new();
    for index in 0..count {
        let mut name = vec![0u8; 128];
        let (mut free, mut total) = (0u64, 0u64);
        let ok = unsafe {
            kv_device_info(
                index,
                name.as_mut_ptr() as *mut c_char,
                name.len() as c_int,
                &mut free,
                &mut total,
            )
        };
        if ok == 0 {
            continue;
        }
        let name: String = name
            .iter()
            .take_while(|b| **b != 0)
            .map(|b| *b as char)
            .collect();
        out.push(DeviceMemory {
            name,
            free_bytes: free,
            total_bytes: total,
        });
    }
    out
}

/// A loaded model plus one context with `n_seq_max` addressable sequences.
pub struct KvRuntime {
    model: *mut c_void,
    ctx: *mut c_void,
    n_vocab: usize,
}

// llama.cpp contexts are not thread-safe, but the handle can move between
// threads: the engine daemon serializes every access through its state mutex,
// so no two calls ever use the context concurrently.
unsafe impl Send for KvRuntime {}

impl KvRuntime {
    /// Load a GGUF model and create a CPU context.
    pub fn load(
        model_path: &str,
        n_ctx: i32,
        n_batch: i32,
        n_seq_max: i32,
        threads: i32,
    ) -> Option<Self> {
        let path = CString::new(model_path).ok()?;
        let model = unsafe { kv_load_model(path.as_ptr()) };
        if model.is_null() {
            return None;
        }
        let ctx = unsafe { kv_new_ctx(model, n_ctx, n_batch, n_seq_max, threads) };
        if ctx.is_null() {
            unsafe { kv_free_model(model) };
            return None;
        }
        let n_vocab = unsafe { kv_vocab_size(model) } as usize;
        Some(KvRuntime {
            model,
            ctx,
            n_vocab,
        })
    }

    pub fn n_vocab(&self) -> usize {
        self.n_vocab
    }

    /// Bytes held by the loaded model weights.
    pub fn model_size_bytes(&self) -> u64 {
        unsafe { kv_model_size(self.model) }
    }

    /// Bytes held by the context: the KV cache and runtime state allocated at
    /// load. This is the real in-process allocation a budget must cover.
    pub fn context_size_bytes(&self) -> u64 {
        unsafe { kv_ctx_state_size(self.ctx) }
    }

    /// Drop one sequence's tokens from the KV cache (branch eviction).
    pub fn remove_sequence(&self, seq: i32) -> bool {
        unsafe { kv_seq_rm(self.ctx, seq) != 0 }
    }

    /// Bytes currently held by one sequence's KV state.
    pub fn state_size_bytes(&self, seq: i32) -> u64 {
        unsafe { kv_state_size(self.ctx, seq) }
    }

    /// Tokenize text. Returns none on invalid UTF-8 input or tokenizer failure.
    pub fn tokenize(&self, text: &str) -> Option<Vec<i32>> {
        let c = CString::new(text).ok()?;
        let mut buf = vec![0i32; 64];
        let n =
            unsafe { kv_tokenize(self.model, c.as_ptr(), buf.as_mut_ptr(), buf.len() as c_int) };
        if n < 0 {
            let needed = (-n) as usize;
            buf.resize(needed, 0);
            let n2 = unsafe {
                kv_tokenize(self.model, c.as_ptr(), buf.as_mut_ptr(), buf.len() as c_int)
            };
            if n2 < 0 {
                return None;
            }
            buf.truncate(n2 as usize);
        } else {
            buf.truncate(n as usize);
        }
        Some(buf)
    }

    /// Decode a prompt on sequence 0.
    pub fn decode_prompt(&mut self, tokens: &[i32]) -> bool {
        unsafe { kv_decode_prompt(self.ctx, tokens.as_ptr(), tokens.len() as c_int) != 0 }
    }

    /// Logits of the last decoded token.
    pub fn last_logits(&self) -> Option<Vec<f32>> {
        let mut out = vec![0.0f32; self.n_vocab];
        let ok = unsafe { kv_last_logits(self.ctx, out.as_mut_ptr(), self.n_vocab as c_int) };
        (ok != 0).then_some(out)
    }

    /// Decode one token at `pos` on sequence `seq`, returning the new logits.
    pub fn decode_one(&mut self, token: i32, pos: i32, seq: i32) -> Option<Vec<f32>> {
        let mut out = vec![0.0f32; self.n_vocab];
        let ok = unsafe {
            kv_decode_one(
                self.ctx,
                token,
                pos,
                seq,
                out.as_mut_ptr(),
                self.n_vocab as c_int,
            )
        };
        (ok != 0).then_some(out)
    }

    /// Save the KV state of one sequence (the branch snapshot).
    pub fn save_state(&self, seq: i32) -> Option<Vec<u8>> {
        let size = unsafe { kv_state_size(self.ctx, seq) };
        if size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        let written =
            unsafe { kv_state_save(self.ctx, seq, buf.as_mut_ptr() as *mut c_void, size) };
        if written == 0 {
            return None;
        }
        buf.truncate(written as usize);
        Some(buf)
    }

    /// Restore a saved state into a (fresh) sequence: the branch fork.
    pub fn restore_state(&mut self, seq: i32, state: &[u8]) -> bool {
        if state.is_empty() {
            return false;
        }
        unsafe {
            kv_state_restore(
                self.ctx,
                seq,
                state.as_ptr() as *const c_void,
                state.len() as u64,
            ) != 0
        }
    }
}

impl Drop for KvRuntime {
    fn drop(&mut self) {
        unsafe {
            kv_free_ctx(self.ctx);
            kv_free_model(self.model);
        }
    }
}
