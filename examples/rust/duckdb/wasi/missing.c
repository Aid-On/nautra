// SPDX-License-Identifier: Apache-2.0
// Functions wasi-libc declares and does not have, which DuckDB links
// against. Each answers that there is no such thing here; none of them is
// on the path of a query. And one it has, answered otherwise: fcntl, asked
// for a file lock.
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <ifaddrs.h>
#include <stdarg.h>
#include <stddef.h>
#include <sys/mman.h>

// WASI has no file locks, and wasi-libc's fcntl says *Invalid argument* to a
// request for one. DuckDB asks for a lock on every file it opens to write,
// and on a database it opens at all, and stops if it is not given: so
// nothing could be written. The linker puts this in fcntl's place
// (build.rs: --wrap=fcntl), and a lock asked for is said to be held. Nothing
// holds it. Keeping two runs from one database file is src/main.rs's work.
int __real_fcntl(int fd, int command, ...);

int __wrap_fcntl(int fd, int command, ...) {
	va_list rest;
	va_start(rest, command);
	int value = va_arg(rest, int);
	va_end(rest);
	if (command == F_SETLK || command == F_SETLKW) {
		return 0;
	}
	return __real_fcntl(fd, command, value);
}

// Memory that is not locked, synced or advised about is still memory.
int mlock(const void *address, size_t length) {
	(void)address;
	(void)length;
	errno = ENOSYS;
	return -1;
}

int munlock(const void *address, size_t length) {
	(void)address;
	(void)length;
	errno = ENOSYS;
	return -1;
}

int msync(void *address, size_t length, int flags) {
	(void)address;
	(void)length;
	(void)flags;
	errno = ENOSYS;
	return -1;
}

int madvise(void *address, size_t length, int advice) {
	(void)address;
	(void)length;
	(void)advice;
	return 0;
}

// No network interfaces to list.
int getifaddrs(struct ifaddrs **list) {
	(void)list;
	errno = ENOSYS;
	return -1;
}

void freeifaddrs(struct ifaddrs *list) {
	(void)list;
}

// This program is linked whole and loads no code once it runs: an extension
// is linked in or it is absent.
void *dlopen(const char *file, int mode) {
	(void)file;
	(void)mode;
	return NULL;
}

void *dlsym(void *restrict handle, const char *restrict name) {
	(void)handle;
	(void)name;
	return NULL;
}

char *dlerror(void) {
	return "this build loads no code once it runs";
}

int dlclose(void *handle) {
	(void)handle;
	return 0;
}
