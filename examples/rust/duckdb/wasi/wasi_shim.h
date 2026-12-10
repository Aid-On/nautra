// SPDX-License-Identifier: Apache-2.0
// What DuckDB asks of POSIX that WASI does not have, each answered "there is
// none": no limit on open files to read, no terminal to measure, no other
// process to look for, no CPU number.
#ifndef NAUTRA_WASI_SHIM_H
#define NAUTRA_WASI_SHIM_H
#include <errno.h>
#include <sys/types.h>

struct rlimit {
	unsigned long long rlim_cur;
	unsigned long long rlim_max;
};
#define RLIMIT_NOFILE 7
#define RLIM_INFINITY (~0ULL)
static inline int getrlimit(int what, struct rlimit *limit) {
	(void)what;
	(void)limit;
	errno = ENOSYS;
	return -1;
}

struct winsize {
	unsigned short ws_row, ws_col, ws_xpixel, ws_ypixel;
};
#define TIOCGWINSZ 0x5413

static inline int kill(pid_t pid, int signal) {
	(void)pid;
	(void)signal;
	errno = ESRCH;
	return -1;
}

static inline int sched_getcpu(void) {
	return -1;
}
#endif
