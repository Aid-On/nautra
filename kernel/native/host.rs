// SPDX-License-Identifier: Apache-2.0

pub fn nk_load(_space: i64, _code: &[u8], _heads: &[u8]) -> i64 {
    -1
}

pub fn nk_enter(_space: i64, _m: &[u8], _regs: &[u8], _budget: i64) -> i64 {
    -1
}

pub fn nk_drop(_id: i64) -> i64 {
    -1
}

pub fn nk_ready(_id: i64) -> i64 {
    -1
}
