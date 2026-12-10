// SPDX-License-Identifier: Apache-2.0
// WASI has no Unix-domain sockets, and its sockaddr_un has no path. Code that
// only compiles against the usual one is given it; a socket of that family is
// still refused when it is asked for.
#ifndef NAUTRA_WASI_SYS_UN_H
#define NAUTRA_WASI_SYS_UN_H
#include <sys/socket.h>
#define __wasilibc___struct_sockaddr_un_h
#ifdef __cplusplus
extern "C" {
#endif
struct sockaddr_un {
	sa_family_t sun_family;
	char sun_path[108];
};
#ifdef __cplusplus
}
#endif
#endif
