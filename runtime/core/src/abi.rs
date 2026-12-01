// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors

//! Shared implementation of the raw ABI. Only app crates export its functions.

use super::{error_response, fault, Runtime};
use serde_json::Value;
use std::collections::BTreeMap;

const MAX_BUFFER: usize = 64 * 1024 * 1024;

pub struct Abi {
    runtime: Runtime,
    buffers: BTreeMap<u32, Box<[u8]>>,
    result_len: u32,
}

impl Abi {
    pub fn new(runtime: Runtime) -> Self {
        Self {
            runtime,
            buffers: BTreeMap::new(),
            result_len: 0,
        }
    }

    pub fn allocate(&mut self, len: u32) -> u32 {
        if len == 0 || len as usize > MAX_BUFFER {
            return 0;
        }
        let mut buffer = Vec::new();
        if buffer.try_reserve_exact(len as usize).is_err() {
            return 0;
        }
        buffer.resize(len as usize, 0);
        let mut buffer = buffer.into_boxed_slice();
        let pointer = buffer.as_mut_ptr() as u32;
        self.buffers.insert(pointer, buffer);
        pointer
    }

    fn respond(&mut self, response: Value) -> u32 {
        let bytes = serde_json::to_vec(&response).expect("JSON Value always serializes");
        let Ok(len) = u32::try_from(bytes.len()) else {
            self.result_len = 0;
            return 0;
        };
        let pointer = self.allocate(len);
        self.result_len = if pointer == 0 { 0 } else { len };
        if let Some(buffer) = self.buffers.get_mut(&pointer) {
            buffer.copy_from_slice(&bytes);
        }
        pointer
    }

    pub fn dispatch(&mut self, pointer: u32, len: u32) -> u32 {
        // Copy only a registered allocation of exactly the original length.
        // No untrusted pointer is ever dereferenced.
        let input = self
            .buffers
            .get(&pointer)
            .filter(|buffer| buffer.len() == len as usize)
            .map(|buffer| buffer.to_vec());
        let response = match input {
            Some(bytes) => self.runtime.dispatch_json(&bytes),
            None => error_response(fault(
                "invalid_buffer",
                "input must be an allocated buffer of exactly len bytes",
            )),
        };
        self.respond(response)
    }

    pub fn result_len(&self) -> u32 {
        self.result_len
    }

    pub fn free(&mut self, pointer: u32, len: u32) {
        if self
            .buffers
            .get(&pointer)
            .is_some_and(|buffer| buffer.len() == len as usize)
        {
            self.buffers.remove(&pointer);
        }
    }
}
