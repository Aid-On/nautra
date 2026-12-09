// SPDX-License-Identifier: Apache-2.0

//! Links what DuckDB needs and cargo does not find by itself: wasi-sdk's C++
//! runtime built with exceptions, the two libraries with which wasi-libc
//! emulates `mmap` and `getpid`, and `wasi/missing.c`, which also answers
//! DuckDB's requests for a file lock.

fn main() {
    println!("cargo:rerun-if-env-changed=WASI_SDK_PATH");
    println!("cargo:rerun-if-changed=wasi/missing.c");
    let Ok(sdk) = std::env::var("WASI_SDK_PATH") else {
        println!("cargo:warning=WASI_SDK_PATH names no wasi-sdk: DuckDB is C++ and cannot be compiled for WASI without one");
        return;
    };
    let target = std::env::var("TARGET").unwrap_or_default();
    let libraries = format!("{sdk}/share/wasi-sysroot/lib/{target}");

    cc::Build::new().file("wasi/missing.c").define("_WASI_EMULATED_MMAN", None).warnings(false).compile("wasi_missing");

    // Only the directory of C++ libraries is searched: the C library is the
    // one Rust links, and wasi-sdk's must not be found before it.
    println!("cargo:rustc-link-search=native={libraries}/eh");
    println!("cargo:rustc-link-lib=static=c++");
    println!("cargo:rustc-link-lib=static=c++abi");
    println!("cargo:rustc-link-lib=static=unwind");
    for emulated in ["mman", "getpid"] {
        println!("cargo:rustc-link-arg={libraries}/libwasi-emulated-{emulated}.a");
    }
    // A request for a file lock is answered in wasi/missing.c.
    println!("cargo:rustc-link-arg=--wrap=fcntl");
}
