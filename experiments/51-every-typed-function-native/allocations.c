#include <stdlib.h>
#include <stdio.h>
#include <stdatomic.h>
static atomic_long n, r, f;
static void *m(size_t s){ atomic_fetch_add_explicit(&n,1,memory_order_relaxed); return malloc(s);}
static void *c(size_t a,size_t s){ atomic_fetch_add_explicit(&n,1,memory_order_relaxed); return calloc(a,s);}
static void *re(void*p,size_t s){ atomic_fetch_add_explicit(&r,1,memory_order_relaxed); return realloc(p,s);}
__attribute__((destructor)) static void out(void){ fprintf(stderr,"malloc %ld realloc %ld\n",n,r);}
#define I(a,b) __attribute__((used,section("__DATA,__interpose"))) static struct{const void*x;const void*y;} i_##b={(const void*)a,(const void*)b}
I(m,malloc); I(c,calloc); I(re,realloc);
