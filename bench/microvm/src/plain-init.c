// SPDX-License-Identifier: Apache-2.0
// The baseline: an ordinary first process (pid 1) that is as small as one can
// be and still do what Nautra's [invoke] does in the same machine. It listens
// on port 8080 and, for each POST, starts /echo (a static Linux binary built
// from the same Almide source as echo.wasm) as a fresh process with the body
// on its stdin, and answers with what it printed. One request at a time.
//
// Built statically with musl-gcc. Like Nautra as pid 1, it mounts /proc,
// brings up lo and the device `ip=ADDRESS::GATEWAY:NETMASK::DEVICE` names on
// the kernel command line, and prints the time since the kernel started;
// NAUTRA_INIT_REPORT=N makes it print the same memory line every N seconds.

#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <net/if.h>
#include <net/route.h>
#include <sys/ioctl.h>
#include <netinet/in.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mount.h>
#include <sys/reboot.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/time.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static long field(const char *file, const char *name) {
  FILE *f = fopen(file, "r");
  char line[256];
  long value = 0;
  if (!f) return 0;
  while (fgets(line, sizeof line, f))
    if (strncmp(line, name, strlen(name)) == 0) value = atol(line + strlen(name));
  fclose(f);
  return value;
}

static void report(int sig) {
  (void)sig;
  long total = field("/proc/meminfo", "MemTotal:"), available = field("/proc/meminfo", "MemAvailable:");
  fprintf(stderr, "plain-init: report rss_kib=%ld system_used_kib=%ld pid1_rss_kib=%ld\n",
          field("/proc/self/status", "VmRSS:"), total - available, field("/proc/self/status", "VmRSS:"));
}

static void set_addr(int fd, const char *dev, unsigned long which, const char *text) {
  struct ifreq r = {0};
  struct sockaddr_in *a = (struct sockaddr_in *)&r.ifr_addr;
  strncpy(r.ifr_name, dev, IFNAMSIZ - 1);
  a->sin_family = AF_INET;
  inet_pton(AF_INET, text, &a->sin_addr);
  if (ioctl(fd, which, &r)) perror("plain-init: address");
}

static void up(int fd, const char *dev) {
  struct ifreq r = {0};
  strncpy(r.ifr_name, dev, IFNAMSIZ - 1);
  if (ioctl(fd, SIOCGIFFLAGS, &r) == 0) {
    r.ifr_flags |= IFF_UP;
    ioctl(fd, SIOCSIFFLAGS, &r);
  }
}

// lo, and ip=ADDRESS:SERVER:GATEWAY:NETMASK:HOST:DEVICE from /proc/cmdline.
static void network(void) {
  char line[4096] = {0}, *f[7] = {0};
  int fd = socket(AF_INET, SOCK_DGRAM, 0);
  up(fd, "lo");
  FILE *c = fopen("/proc/cmdline", "r");
  if (!c || !fgets(line, sizeof line, c)) return;
  fclose(c);
  char *ip = strstr(line, "ip=");
  if (!ip) return;
  ip += 3;
  ip[strcspn(ip, " \n")] = 0;
  for (int i = 0; i < 7 && ip; i++) {
    f[i] = ip;
    ip = strchr(ip, ':');
    if (ip) *ip++ = 0;
  }
  if (!f[0] || !f[5] || !*f[5]) return;
  set_addr(fd, f[5], SIOCSIFADDR, f[0]);
  if (f[3] && *f[3]) set_addr(fd, f[5], SIOCSIFNETMASK, f[3]);
  up(fd, f[5]);
  if (f[2] && *f[2]) {
    struct rtentry rt = {0};
    ((struct sockaddr_in *)&rt.rt_dst)->sin_family = AF_INET;
    ((struct sockaddr_in *)&rt.rt_genmask)->sin_family = AF_INET;
    ((struct sockaddr_in *)&rt.rt_gateway)->sin_family = AF_INET;
    inet_pton(AF_INET, f[2], &((struct sockaddr_in *)&rt.rt_gateway)->sin_addr);
    rt.rt_flags = RTF_UP | RTF_GATEWAY;
    rt.rt_dev = f[5];
    ioctl(fd, SIOCADDRT, &rt);
  }
  close(fd);
}

// Runs /echo with `body` on stdin; its stdout goes into `out`.
static size_t run_echo(const char *body, size_t len, char *out, size_t cap) {
  int in[2], from[2];
  if (pipe(in) || pipe(from)) return 0;
  pid_t pid = fork();
  if (pid == 0) {
    dup2(in[0], 0);
    dup2(from[1], 1);
    close(in[0]); close(in[1]); close(from[0]); close(from[1]);
    char *argv[] = {"/echo", NULL}, *envp[] = {NULL};
    execve("/echo", argv, envp);
    _exit(127);
  }
  close(in[0]); close(from[1]);
  if (len) { ssize_t w = write(in[1], body, len); (void)w; }
  close(in[1]);
  size_t got = 0;
  ssize_t n;
  while (got < cap && (n = read(from[0], out + got, cap - got)) > 0) got += (size_t)n;
  close(from[0]);
  waitpid(pid, NULL, 0);
  return got;
}

int main(void) {
  struct timespec now;
  mkdir("/proc", 0555);
  mount("proc", "/proc", "proc", MS_NOSUID | MS_NODEV | MS_NOEXEC, NULL);
  network();
  clock_gettime(CLOCK_BOOTTIME, &now);
  fprintf(stderr, "plain-init: pid %d, %.1f ms after the kernel started\n", getpid(), now.tv_sec * 1e3 + now.tv_nsec / 1e6);
  const char *every = getenv("NAUTRA_INIT_REPORT");
  if (every && atoi(every) > 0) {
    struct sigaction sa = {0};
    sa.sa_handler = report;
    sa.sa_flags = SA_RESTART;
    sigaction(SIGALRM, &sa, NULL);
    struct itimerval it = {{atoi(every), 0}, {atoi(every), 0}};
    setitimer(ITIMER_REAL, &it, NULL);
  }
  int s = socket(AF_INET, SOCK_STREAM, 0), one = 1;
  setsockopt(s, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one);
  struct sockaddr_in a = {.sin_family = AF_INET, .sin_port = htons(8080), .sin_addr.s_addr = htonl(INADDR_ANY)};
  if (bind(s, (struct sockaddr *)&a, sizeof a) || listen(s, 64)) {
    perror("plain-init: listen");
    reboot(RB_POWER_OFF);
  }
  fprintf(stderr, "plain-init: serving on port 8080\n");
  static char req[1 << 16], out[1 << 16], head[256];
  for (;;) {
    int c = accept(s, NULL, NULL);
    if (c < 0) continue;
    // Reads the head, then as much of the body as Content-Length says.
    size_t got = 0;
    char *end = NULL;
    ssize_t n;
    while (got < sizeof req - 1 && (n = read(c, req + got, sizeof req - 1 - got)) > 0) {
      got += (size_t)n;
      req[got] = 0;
      if ((end = strstr(req, "\r\n\r\n"))) {
        char *cl = strcasestr(req, "content-length:");
        size_t want = cl ? (size_t)atol(cl + 15) : 0;
        if (got - (size_t)(end + 4 - req) >= want) break;
      }
    }
    if (!end) { close(c); continue; }
    char *body = end + 4;
    size_t len = got - (size_t)(body - req);
    size_t olen = run_echo(body, len, out, sizeof out);
    int h = snprintf(head, sizeof head, "HTTP/1.1 200 OK\r\ncontent-length: %zu\r\nconnection: close\r\n\r\n", olen);
    ssize_t w = write(c, head, (size_t)h);
    w = write(c, out, olen);
    (void)w;
    close(c);
  }
}
