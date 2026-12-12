// SPDX-License-Identifier: Apache-2.0

pub fn nk_load(_space: i64, _m: &[u8], _code: &[u8], _heads: &[u8], _spans: &[u8]) -> i64 {
    -1
}

pub fn nk_enter(_space: i64, _m: &[u8], _regs: &[u8], _cache: &[u8], _budget: i64) -> i64 {
    -1
}

pub fn nk_drop(_id: i64) -> i64 {
    -1
}

pub fn nk_ready(_id: i64) -> i64 {
    -1
}

pub fn nk_clear(_space: i64, _lo: i64, _hi: i64) -> i64 {
    -1
}
