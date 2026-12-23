#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define LEN 44
#define EXITS 6
typedef uint64_t u64;
enum { NOP, FMOV, FIMM, FADD, FSUB, FMUL, FDIV, FMADD, FMSUB, FNEG, FABS, FRINTZ, FCSEL, FSIGN, SCVTF, FCVTZS, FMOVXD, FMOVDX, MOV, IMM, ADD, SUB, ADDI, ADDL, LSL, ASR, LSR, MUL, SMULH, MSUB, SDIV, AND, ORR, EOR, CSET, FCMP, FCMP0, CMP, CMPI, FCCMP, CCMP, LDRD, LDRX, LDRDS, LDRXS, BCOND, CBZ, CBNZ, OPS };
static const char *NAME[] = { "nop", "fmov", "fmov", "fadd", "fsub", "fmul", "fdiv", "fmadd", "fmsub", "fneg", "fabs", "frintz", "fcsel", "bit", "scvtf", "fcvtzs", "fmov", "fmov", "mov", "mov", "add", "sub", "add", "add", "lsl", "asr", "lsr", "mul", "smulh", "msub", "sdiv", "and", "orr", "eor", "cset", "fcmp", "fcmp", "cmp", "cmp", "fccmp", "ccmp", "ldr", "ldr", "ldr", "ldr", "b", "cbz", "cbnz" };
/* operand classes for d, a, b, e: f float, x integer, s shift, i immediate, o offset, - none */
static const char *SHAPE[] = { "----", "ff--", "fi--", "fff-", "fff-", "fff-", "fff-", "ffff", "ffff", "ff--", "ff--", "ff--", "fffc", "fff-", "fx--", "xf--", "xf--", "fx--", "xx--", "xi--", "xxx-", "xxx-", "xxi-", "xxxs", "xxs-", "xxs-", "xxs-", "xxx-", "xxx-", "xxxx", "xxx-", "xxx-", "xxx-", "xxx-", "x--c", "-ff-", "-f--", "-xx-", "-xi-", "-ffc", "-xxc", "fxo-", "xxo-", "fxxs", "xxxs", "---c", "-x--", "-x--" };
static const int COST[] = { 0, 1, 1, 3, 3, 4, 8, 4, 4, 2, 2, 3, 2, 2, 5, 5, 3, 3, 1, 1, 1, 1, 1, 2, 1, 1, 1, 3, 3, 3, 7, 1, 1, 1, 1, 2, 2, 1, 1, 2, 1, 4, 4, 4, 4, 1, 1, 1 };
static const char *COND[] = { "eq", "ne", "hs", "lo", "mi", "pl", "vs", "vc", "hi", "ls", "ge", "lt", "gt", "le" };
typedef struct { uint8_t op, d, a, b, e, c, z, exit; } In;
typedef struct { u64 f[32], x[32]; int exit, crash; } State;
typedef struct { const char *name; int n, exits; u64 fin, fout, xin, xout, fuse, xuse; double fimm[6]; int64_t ximm[6]; In code[LEN]; void (*input)(State *); } Block;

static u64 seed = 88172645463325252ull;
static u64 rnd(void) { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; return seed; }
static unsigned below(unsigned n) { return (unsigned)((rnd() >> 20) % n); }
static double D(u64 v) { double d; memcpy(&d, &v, 8); return d; }
static u64 U(double v) { u64 u; memcpy(&u, &v, 8); return u; }
static u64 mix(u64 v) { v ^= v >> 31; v *= 0x9e3779b97f4a7c15ull; v ^= v >> 29; v *= 0xbf58476d1ce4e5b9ull; return v ^ v >> 32; }

static double shaped(u64 r) {
  static const double odd[] = { 0.0, -0.0, 1.0, -1.0, 0.5, -0.5, 1.5, 2.0, INFINITY, -INFINITY, NAN, 0x1p53, 0x1p53 + 2, -0x1p53, 0x1p52 + 1, 0x1p63, -0x1p63, 0x1p64, 0x1p1023, 5e-324, -5e-324, 2.2250738585072009e-308, 0x1p-1022, 0x1.fffffffffffffp1023, 0.1, 7.0, 4.0, 50.0 };
  u64 v = r >> 8;
  switch (r & 7) {
  case 0: return odd[v % (sizeof odd / sizeof *odd)];
  case 1: return D(mix(r));
  case 2: return D((mix(r) & 0x800fffffffffffffull));
  case 3: return (double)(int64_t)(v % 4001) - 2000.0;
  case 4: return ((double)(v % 100000) - 50000.0) / 1024.0;
  case 5: return D(0x7ff0000000000000ull | (mix(r) & 0x800fffffffffffffull));
  case 6: return ldexp((double)(v % 1024), (int)(v >> 10) % 60) ;
  default: return (double)(v % 64);
  }
}

/* fake memory: numbers at A, a table of {pointer, length} rows at B, row k at P + k * 2^20 */
#define A 0x100000000ull
#define B 0x200000000ull
#define P 0x4000000000ull
static __thread u64 world; static __thread u64 alen, blen;
static u64 rowlen(u64 k) { u64 h = mix(world + k); return (h & 3) ? 1 + (h >> 8) % 40 : (h >> 8) % 4; }
static u64 load(u64 at, int *crash) {
  if (at & 7) { *crash = 1; return 0; }
  if (at >= A && at < A + 8 * alen) return U(shaped(mix(at ^ world)));
  if (at >= B && at < B + 16 * blen) { u64 k = (at - B) >> 4; return at & 8 ? U((double)rowlen(k)) : P + (k << 20); }
  if (at >= P && (at - P) >> 20 < blen && ((at - P) & 0xfffff) < 8 * rowlen((at - P) >> 20)) return U(shaped(mix(at ^ world)));
  *crash = 1; return 0;
}

#define F3(ins) ({ double r_; __asm__(ins " %d0, %d1, %d2" : "=w"(r_) : "w"(D(f[i.a])), "w"(D(f[i.b]))); U(r_); })
#define F1(ins) ({ double r_; __asm__(ins " %d0, %d1" : "=w"(r_) : "w"(D(f[i.a]))); U(r_); })
#define F4(ins) ({ double r_; __asm__(ins " %d0, %d1, %d2, %d3" : "=w"(r_) : "w"(D(f[i.a])), "w"(D(f[i.b])), "w"(D(f[i.e]))); U(r_); })
static int fflags(double p, double q) { return p != p || q != q ? 3 : p == q ? 6 : p < q ? 8 : 2; }
static int iflags(u64 p, u64 q) { u64 r = p - q; return (r >> 63) << 3 | (r == 0) << 2 | (p >= q) << 1 | (int)(((p ^ q) & (p ^ r)) >> 63); }
static int holds(int c, int z) {
  int N = z >> 3 & 1, Z = z >> 2 & 1, C = z >> 1 & 1, V = z & 1, r;
  switch (c >> 1) { case 0: r = Z; break; case 1: r = C; break; case 2: r = N; break; case 3: r = V; break; case 4: r = C && !Z; break; case 5: r = N == V; break; default: r = N == V && !Z; }
  return r ^ (c & 1);
}

static void run(const Block *k, const In *code, int n, State *s) {
  u64 *f = s->f, *x = s->x; int z = (int)(world & 15);
  s->exit = 0; s->crash = 0;
  for (int at = 0; at < n; at++) {
    In i = code[at];
    switch (i.op) {
    case NOP: break;
    case FMOV: f[i.d] = f[i.a]; break;
    case FIMM: f[i.d] = U(k->fimm[i.a]); break;
    case FADD: f[i.d] = F3("fadd"); break;
    case FSUB: f[i.d] = F3("fsub"); break;
    case FMUL: f[i.d] = F3("fmul"); break;
    case FDIV: f[i.d] = F3("fdiv"); break;
    case FMADD: f[i.d] = F4("fmadd"); break;
    case FMSUB: f[i.d] = F4("fmsub"); break;
    case FNEG: f[i.d] = f[i.a] ^ 1ull << 63; break;
    case FABS: f[i.d] = f[i.a] & ~(1ull << 63); break;
    case FRINTZ: f[i.d] = F1("frintz"); break;
    case FCSEL: f[i.d] = holds(i.c, z) ? f[i.a] : f[i.b]; break;
    case FSIGN: f[i.d] = (f[i.a] & ~(1ull << 63)) | (f[i.b] & 1ull << 63); break;
    case SCVTF: f[i.d] = U((double)(int64_t)x[i.a]); break;
    case FCVTZS: { int64_t r; __asm__("fcvtzs %0, %d1" : "=r"(r) : "w"(D(f[i.a]))); x[i.d] = (u64)r; break; }
    case FMOVXD: x[i.d] = f[i.a]; break;
    case FMOVDX: f[i.d] = x[i.a]; break;
    case MOV: x[i.d] = x[i.a]; break;
    case IMM: x[i.d] = (u64)k->ximm[i.a]; break;
    case ADD: x[i.d] = x[i.a] + x[i.b]; break;
    case SUB: x[i.d] = x[i.a] - x[i.b]; break;
    case ADDI: x[i.d] = x[i.a] + (u64)k->ximm[i.b]; break;
    case ADDL: x[i.d] = x[i.a] + (x[i.b] << i.e); break;
    case LSL: x[i.d] = x[i.a] << i.b; break;
    case ASR: x[i.d] = (u64)((int64_t)x[i.a] >> i.b); break;
    case LSR: x[i.d] = x[i.a] >> i.b; break;
    case MUL: x[i.d] = x[i.a] * x[i.b]; break;
    case SMULH: x[i.d] = (u64)((__int128)(int64_t)x[i.a] * (int64_t)x[i.b] >> 64); break;
    case MSUB: x[i.d] = x[i.e] - x[i.a] * x[i.b]; break;
    case SDIV: x[i.d] = x[i.b] == 0 ? 0 : x[i.b] == ~0ull ? -x[i.a] : (u64)((int64_t)x[i.a] / (int64_t)x[i.b]); break;
    case AND: x[i.d] = x[i.a] & x[i.b]; break;
    case ORR: x[i.d] = x[i.a] | x[i.b]; break;
    case EOR: x[i.d] = x[i.a] ^ x[i.b]; break;
    case CSET: x[i.d] = (u64)holds(i.c, z); break;
    case FCMP: z = fflags(D(f[i.a]), D(f[i.b])); break;
    case FCMP0: z = fflags(D(f[i.a]), 0.0); break;
    case CMP: z = iflags(x[i.a], x[i.b]); break;
    case CMPI: z = iflags(x[i.a], (u64)k->ximm[i.b]); break;
    case FCCMP: z = holds(i.c, z) ? fflags(D(f[i.a]), D(f[i.b])) : i.z; break;
    case CCMP: z = holds(i.c, z) ? iflags(x[i.a], x[i.b]) : i.z; break;
    case LDRD: f[i.d] = load(x[i.a] + 8 * i.b, &s->crash); break;
    case LDRX: x[i.d] = load(x[i.a] + 8 * i.b, &s->crash); break;
    case LDRDS: f[i.d] = load(x[i.a] + (x[i.b] << i.e), &s->crash); break;
    case LDRXS: x[i.d] = load(x[i.a] + (x[i.b] << i.e), &s->crash); break;
    case BCOND: if (holds(i.c, z)) { s->exit = i.exit; return; } break;
    case CBZ: if (x[i.a] == 0) { s->exit = i.exit; return; } break;
    case CBNZ: if (x[i.a] != 0) { s->exit = i.exit; return; } break;
    }
    if (s->crash) return;
  }
}

static void print(const Block *k, const In *i) {
  char part[4][24]; int n = 0; const char *shape = SHAPE[i->op]; const uint8_t v[] = { i->d, i->a, i->b, i->e };
  if (i->op == NOP) return;
  if (i->op == BCOND) { printf("  b.%s x%d\n", COND[i->c], i->exit); return; }
  for (int at = 0; at < 4; at++) switch (shape[at]) {
    case 'f': sprintf(part[n++], "d%d", v[at]); break;
    case 'x': sprintf(part[n++], "x%d", v[at]); break;
    case 's': if (i->op == LSL || i->op == ASR || i->op == LSR) sprintf(part[n++], "#%d", v[at]); break;
    case 'i': if (i->op == FIMM) sprintf(part[n++], "#%.8g", k->fimm[v[at]]); else sprintf(part[n++], "#%lld", (long long)k->ximm[v[at]]); break;
    }
  if (i->op >= LDRD && i->op <= LDRXS) {
    if (i->op <= LDRX) printf("  ldr %s, [%s, #%d]\n", part[0], part[1], 8 * i->b);
    else printf("  ldr %s, [%s, %s, lsl #%d]\n", part[0], part[1], part[2], i->e);
    return;
  }
  printf("  %s", NAME[i->op]);
  if (i->op == FSIGN) { printf(" ; copysign d%d, d%d, d%d\n", i->d, i->a, i->b); return; }
  for (int at = 0; at < n; at++) printf("%s%s", at ? ", " : " ", part[at]);
  if (i->op == FCMP0) printf(", #0.0");
  if (i->op == ADDL) printf(", lsl #%d", i->e);
  if (i->op == FCCMP || i->op == CCMP) printf(", #%d", i->z);
  if (strchr(shape, 'c')) printf(", %s", COND[i->c]);
  if (i->op == CBZ || i->op == CBNZ) printf(", x%d", i->exit);
  putchar('\n');
}

#include "blocks.h"

typedef struct { State in, out; u64 world, alen, blen; } Test;
static void fresh(const Block *k, Test *t) {
  world = t->world = rnd();
  for (int r = 0; r < 32; r++) { t->in.f[r] = rnd(); t->in.x[r] = rnd(); }
  k->input(&t->in); t->alen = alen; t->blen = blen;
  t->out = t->in; run(k, k->code, k->n, &t->out);
}
static int wrong(const Block *k, const In *code, int n, const Test *t) {
  State s = t->in; world = t->world; alen = t->alen; blen = t->blen; run(k, code, n, &s);
  if (s.crash) return 200;
  int bad = s.exit == t->out.exit ? 0 : 60;
  for (int r = 0; r < 32; r++) {
    if (k->fout >> r & 1) bad += __builtin_popcountll(s.f[r] ^ t->out.f[r]);
    if (k->xout >> r & 1) bad += __builtin_popcountll(s.x[r] ^ t->out.x[r]);
  }
  return bad;
}
static int price(const In *code, int n) { int c = 0; for (int i = 0; i < n; i++) c += COST[code[i].op]; return c; }

static int pick(u64 set) { int r; do r = below(32); while (!(set >> r & 1)); return r; }
static uint8_t operand(const Block *k, char shape, int dest) {
  switch (shape) {
  case 'f': return (uint8_t)pick(dest ? k->fuse : k->fuse | k->fin);
  case 'x': return (uint8_t)pick(dest ? k->xuse : k->xuse | k->xin);
  case 's': return (uint8_t)(below(2) ? 3 + below(2) : below(64));
  case 'i': return (uint8_t)below(6);
  case 'o': return (uint8_t)below(2);
  default: return 0;
  }
}
static void fix(In *i) {
  if (i->op == ADDL) i->e %= 5;
  if (i->op == LDRDS || i->op == LDRXS) i->e = 3;
}
static In draw(const Block *k) {
  In i = { 0 };
  i.op = (uint8_t)below(OPS);
  const char *s = SHAPE[i.op];
  i.d = operand(k, s[0], 1); i.a = operand(k, s[1], 0); i.b = operand(k, s[2], 0); i.e = operand(k, s[3], 0);
  i.c = (uint8_t)below(14); i.z = (uint8_t)below(16); i.exit = (uint8_t)(1 + below((unsigned)k->exits));
  fix(&i);
  return i;
}
static void mutate(const Block *k, In *code, int n) {
  int at = (int)below((unsigned)n); In *i = &code[at];
  switch (below(6)) {
  case 0: *i = draw(k); break;
  case 1: memset(i, 0, sizeof *i); break;
  case 2: { int to = (int)below((unsigned)n); In t = code[to]; code[to] = *i; *i = t; break; }
  case 3: { for (int tries = 0; tries < 40; tries++) { int op = (int)below(OPS); if (!strcmp(SHAPE[op], SHAPE[i->op])) { i->op = (uint8_t)op; break; } } fix(i); break; }
  case 4: { int to = (int)below((unsigned)n); In t = *i; if (to < at) memmove(i + 1 - (at - to), i - (at - to), sizeof(In) * (size_t)(at - to)); else memmove(i, i + 1, sizeof(In) * (size_t)(to - at)); code[to] = t; break; }
  default: {
    const char *s = SHAPE[i->op];
    switch (below(5)) { case 0: i->d = operand(k, s[0], 1); break; case 1: i->a = operand(k, s[1], 0); break; case 2: i->b = operand(k, s[2], 0); break; case 3: i->e = operand(k, s[3], 0); break; default: i->c = (uint8_t)below(14); i->z = (uint8_t)below(16); }
    fix(i);
  } }
}

#define QUICK 24
#define FULL 4000
#define FINAL 2000000
int main(int argc, char **argv) {
  const Block *k = NULL;
  for (size_t b = 0; b < sizeof BLOCKS / sizeof *BLOCKS; b++) if (argc > 1 && !strcmp(argv[1], BLOCKS[b].name)) k = &BLOCKS[b];
  if (!k) { fprintf(stderr, "usage: search block [candidates] [restarts] [seed]\n"); return 2; }
  long total = argc > 2 ? atol(argv[2]) : 10000000; int restarts = argc > 3 ? atoi(argv[3]) : 8;
  if (argc > 4) seed ^= mix((u64)atol(argv[4]));
  static Test tests[FULL + 4096]; int count = FULL;
  for (int t = 0; t < count; t++) fresh(k, &tests[t]);
  int exits[EXITS + 1] = { 0 }; for (int t = 0; t < count; t++) { exits[tests[t].out.exit]++; if (tests[t].out.crash) { puts("the original crashes on a test"); return 1; } }
  int first = price(k->code, k->n), best = first; In winner[LEN]; memcpy(winner, k->code, sizeof winner);
  printf("block %s: %d instructions, cost %d; tests by exit:", k->name, k->n, first); for (int e = 0; e <= k->exits; e++) printf(" %d", exits[e]); putchar('\n');
  long valid = 0, late = 0, rare = 0;
  for (int r = 0; r < restarts; r++) {
    In now[LEN], next[LEN]; memcpy(now, r % 2 ? winner : k->code, sizeof now);
    int n = k->n + 3 < LEN ? k->n + 3 : LEN; double cost = price(now, n), beta = 0.15 + 0.1 * (r % 4);
    for (long step = 0; step < total / restarts; step++) {
      memcpy(next, now, sizeof next);
      do mutate(k, next, n); while (below(3) == 0);
      int p = price(next, n); double limit = cost - log((double)((rnd() >> 11) + 1) * 0x1p-53) / beta, c = p;
      int hot = 0;
      for (; hot < QUICK && c <= limit; hot++) c += wrong(k, next, n, &tests[(hot * 167 + (int)(step >> 16)) % count]);
      if (c > limit) continue;
      memcpy(now, next, sizeof now); cost = c;
      if (c > p || p >= best) continue;
      int bad = 0; for (int t = 0; t < count && !bad; t++) bad = wrong(k, next, n, &tests[t]);
      if (bad) { late++; continue; }
      Test extra; for (int t = 0; t < FINAL && !bad; t++) { fresh(k, &extra); bad = wrong(k, next, n, &extra); }
      if (bad) { rare++; if (count < FULL + 4096) tests[count++] = extra; continue; }
      valid++; best = p; memcpy(winner, next, sizeof winner);
      printf("restart %d step %ld: cost %d\n", r, step, p); fflush(stdout);
    }
  }
  printf("best cost %d of %d; %ld improvements kept, %ld passed %d inputs and failed on %d, %ld passed those and failed within %d more\n", best, first, valid, late, QUICK, FULL, rare, FINAL);
  puts("original:"); for (int i = 0; i < k->n; i++) print(k, &k->code[i]);
  puts("best:"); for (int i = 0; i < LEN; i++) print(k, &winner[i]);
}
