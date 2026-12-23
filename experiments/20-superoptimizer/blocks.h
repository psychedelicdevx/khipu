#define F(r) (1ull << (r))
#define EQ 0
#define MI 4
#define PL 5
#define LS 9
#define GE 10
#define N_(c) (int)(sizeof(c) / sizeof(In))

static u64 count_(void) { return rnd() & 1 ? rnd() % 60 : (rnd() & 7) ? rnd() % 100000 : rnd() >> (12 + rnd() % 52); }
static void any(State *s) { for (int r = 0; r < 32; r++) s->f[r] = U(shaped(rnd())); }

static void in_loop(State *s) { any(s); s->f[20] = U(1.0); }

static void in_nested(State *s) {
  any(s);
  s->x[27] = count_(); s->x[20] = s->x[27] + (rnd() % 8 ? 1 + rnd() % 50 : 0);
  s->x[22] = s->x[24] = s->x[25] = 1; s->x[26] = 7;
  s->x[16] = 0x4924924924924925ull; s->f[20] = U(0x1p53);
}

static void in_matrix(State *s) {
  any(s);
  alen = 1 + rnd() % 40; blen = 1 + rnd() % 40;
  u64 j = rnd() % 24;
  s->x[12] = rnd() % 44; s->x[6] = rnd() % 8 ? 44 : rnd() % 44; s->x[8] = A; s->x[5] = B; s->x[11] = j; s->x[10] = 1;
  s->f[16] = U((double)alen); s->f[2] = U((double)blen); s->f[31] = U((double)j);
  s->x[16] = alen; s->x[17] = blen;
}

static void in_mandel(State *s) {
  any(s);
  if (rnd() % 4) { s->f[3] = U((double)(rnd() % 52)); for (int r = 16; r < 18; r++) s->f[r] = U((double)(int64_t)(rnd() % 4096) / 1024.0 - 2.0); }
  s->f[20] = U(50.0); s->f[21] = U(4.0); s->f[22] = U(1.0);
}

static const Block BLOCKS[] = {
  { "loop", 6, 1, F(30) | F(1) | F(2) | F(20), F(30) | F(1) | F(2) | F(20), 0, 0, F(30) | F(2) | F(28) | F(29), F(0), { 1, 2, 0.5, 4, 3, 10 }, { 1, 0, 2, 3, 8, -1 },
    { { FCMP, 0, 30, 1 }, { BCOND, .c = PL, .exit = 1 }, { FIMM, 29, 0 }, { FADD, 29, 30, 29 }, { FADD, 2, 2, 30 }, { FMOV, 30, 29 } }, in_loop },
  { "fib_iterative", 7, 1, F(16) | F(29) | F(0) | F(17) | F(20), F(16) | F(29) | F(0) | F(17) | F(20), 0, 0, F(16) | F(0) | F(17) | F(26) | F(27), F(0), { 1, 2, 0.5, 4, 3, 10 }, { 1, 0, 2, 3, 8, -1 },
    { { FCMP, 0, 16, 29 }, { BCOND, .c = PL, .exit = 1 }, { FIMM, 26, 0 }, { FADD, 16, 16, 26 }, { FADD, 26, 0, 17 }, { FMOV, 0, 17 }, { FMOV, 17, 26 } }, in_loop },
  { "nested_loops", 25, 3, F(1) | F(4) | F(20), F(1) | F(4) | F(20), F(27) | F(20) | F(22) | F(24) | F(25) | F(26) | F(16), F(27) | F(20) | F(26) | F(16), F(4) | F(0) | F(2) | F(3) | F(5), F(27) | F(0) | F(1) | F(2) | F(3), { 1, 7, 0.5, 2, 4, 3 }, { 1, 0x4340000000000000, 7, 0, 63, -1 },
    { { CMP, 0, 27, 20 }, { BCOND, .c = GE, .exit = 1 }, { SCVTF, 0, 27 }, { FMUL, 0, 1, 0 }, { FRINTZ, 2, 0 }, { FCMP, 0, 0, 2 }, { CSET, 0, .c = EQ }, { AND, 0, 0, 22 }, { FABS, 2, 0 }, { IMM, 1, 1 }, { FMOVDX, 3, 1 }, { FCMP, 0, 2, 3 }, { CSET, 1, .c = MI }, { AND, 1, 1, 24 }, { AND, 0, 0, 1 }, { AND, 0, 0, 25 }, { CBZ, 0, 0, .exit = 2 }, { FCVTZS, 0, 0 }, { CBZ, 0, 26, .exit = 3 }, { SDIV, 1, 0, 26 }, { MSUB, 0, 1, 26, 0 }, { SCVTF, 2, 0 }, { FSIGN, 2, 2, 0 }, { FADD, 4, 4, 2 }, { ADDI, 27, 27, 0 } }, in_nested },
  { "matrix", 32, 4, F(4) | F(16) | F(2) | F(31), F(4) | F(16) | F(2) | F(31), F(12) | F(6) | F(8) | F(5) | F(11) | F(10) | F(16) | F(17), F(12) | F(6) | F(8) | F(5) | F(11) | F(16) | F(17), F(4) | F(5) | F(0) | F(6), F(12) | F(13) | F(14) | F(15), { 0, 1, 2, 0.5, 4, 3 }, { 1, 0, 8, 16, 2, -1 },
    { { CMP, 0, 12, 6 }, { BCOND, .c = GE, .exit = 1 }, { SCVTF, 5, 12 }, { FRINTZ, 0, 5 }, { FCMP, 0, 5, 0 }, { CSET, 13, .c = EQ }, { FIMM, 0, 0 }, { FCMP, 0, 5, 0 }, { CSET, 14, .c = GE }, { AND, 13, 13, 14 }, { FCMP, 0, 5, 16 }, { CSET, 14, .c = MI }, { AND, 14, 13, 14 }, { CBZ, 0, 14, .exit = 2 }, { FCVTZS, 14, 5 }, { LDRDS, 0, 8, 14, 3 }, { FCMP, 0, 5, 2 }, { CSET, 15, .c = MI }, { AND, 13, 13, 15 }, { CBZ, 0, 13, .exit = 3 }, { LSL, 13, 14, 4 }, { ADDL, 14, 5, 14, 4 }, { LDRXS, 13, 5, 13, 0 }, { LDRD, 5, 14, 1 }, { FCMP, 0, 31, 5 }, { CSET, 14, .c = MI }, { AND, 14, 10, 14 }, { CBZ, 0, 14, .exit = 4 }, { LDRDS, 5, 13, 11, 3 }, { ADDI, 12, 12, 0 }, { FMUL, 5, 0, 5 }, { FADD, 4, 4, 5 } }, in_matrix },
  { "mandelbrot", 23, 1, F(3) | F(16) | F(17) | F(4) | F(5) | F(20) | F(21) | F(22), F(3) | F(16) | F(17) | F(4) | F(5) | F(20) | F(21) | F(22), 0, 0, F(3) | F(16) | F(17) | F(0) | F(7) | F(18) | F(19) | F(23), F(7) | F(8), { 1, 4, 2, 0.5, 3, 0 }, { 0x4049000000000000, 1, 0, 2, 3, -1 },
    { { IMM, 7, 0 }, { FMOVDX, 0, 7 }, { FCMP, 0, 3, 0 }, { CSET, 7, .c = MI }, { CBZ, 0, 7, .exit = 1 }, { FMUL, 0, 16, 16 }, { FMUL, 7, 17, 17 }, { FADD, 0, 0, 7 }, { FIMM, 7, 1 }, { FCMP, 0, 0, 7 }, { CSET, 7, .c = LS }, { CBZ, 0, 7, .exit = 1 }, { FIMM, 7, 0 }, { FADD, 3, 3, 7 }, { FMUL, 7, 16, 16 }, { FMUL, 18, 17, 17 }, { FSUB, 7, 7, 18 }, { FADD, 7, 7, 4 }, { FIMM, 18, 2 }, { FMUL, 16, 18, 16 }, { FMUL, 16, 16, 17 }, { FADD, 17, 16, 5 }, { FMOV, 16, 7 } }, in_mandel },
};
