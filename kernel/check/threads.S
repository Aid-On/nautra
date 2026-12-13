// SPDX-License-Identifier: Apache-2.0
.equ ROUNDS, 300000

.text
.global _start
_start:
  adrp x20, total
  add x20, x20, :lo12:total
  adrp x21, alive
  add x21, x21, :lo12:alive
  mov w0, #1
  str w0, [x21]
  movz x0, #0x0f00
  movk x0, #0x25, lsl #16
  adrp x1, stack_top
  add x1, x1, :lo12:stack_top
  mov x2, #0
  mov x3, #0
  mov x4, x21
  mov x8, #220
  svc #0
  cmp x0, #0
  b.lt failed
  mov x22, x0
  bl add_up
  cbz x22, leave
wait:
  ldar w2, [x21]
  cbz w2, joined
  mov x0, x21
  mov x1, #0
  mov x3, #0
  mov x8, #98
  svc #0
  b wait
joined:
  ldr x0, [x20]
  ldr x1, =ROUNDS * 2
  cmp x0, x1
  b.ne failed
  adr x1, kept
  mov x2, #(kept_end - kept)
  mov x19, #0
  b say
failed:
  adr x1, lost
  mov x2, #(lost_end - lost)
  mov x19, #1
say:
  mov x0, #1
  mov x8, #64
  svc #0
  mov x0, x19
  mov x8, #94
  svc #0
leave:
  mov x0, #0
  mov x8, #93
  svc #0

add_up:
  ldr x3, =ROUNDS
again:
  ldxr x1, [x20]
  add x1, x1, #1
  nop
  stxr w2, x1, [x20]
  cbnz w2, again
  subs x3, x3, #1
  b.ne again
  ret

kept:
  .ascii "every addition of both threads is kept\n"
kept_end:
lost:
  .ascii "additions were lost\n"
lost_end:
.balign 8
.ltorg

.bss
.balign 16
total:
  .skip 8
alive:
  .skip 8
.balign 16
stack:
  .skip 65536
stack_top:
