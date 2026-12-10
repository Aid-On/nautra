// SPDX-License-Identifier: Apache-2.0
// WASI has no network interfaces to name.
#ifndef NAUTRA_WASI_NET_IF_H
#define NAUTRA_WASI_NET_IF_H
#define IF_NAMESIZE 16
#ifdef __cplusplus
extern "C" {
#endif
static inline unsigned int if_nametoindex(const char *name) { (void)name; return 0; }
#ifdef __cplusplus
}
#endif
#endif
