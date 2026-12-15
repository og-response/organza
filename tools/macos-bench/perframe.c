// Counts mallocs on the main thread and prints them every second to PERFRAME_OUT.
#include <stdio.h>
#include <stdlib.h>
#include <pthread.h>
#include <unistd.h>
#include <stdatomic.h>
extern void (*malloc_logger)(unsigned, unsigned long, unsigned long, unsigned long, unsigned long, unsigned);
static pthread_t mainth; static atomic_ulong n;
static void lg(unsigned t, unsigned long a, unsigned long b, unsigned long c, unsigned long r, unsigned s){ if((t&2) && pthread_equal(pthread_self(),mainth)) atomic_fetch_add_explicit(&n,1,memory_order_relaxed); }
static void* tick(void*p){ FILE*f=fopen(getenv("PERFRAME_OUT"),"w"); unsigned long last=0; for(int i=0;i<600;i++){ sleep(1); unsigned long v=atomic_load(&n); fprintf(f,"%lu\n",v-last); fflush(f); last=v;} return 0; }
__attribute__((constructor)) static void start(void){ if(!getenv("PERFRAME_OUT")) return; mainth=pthread_self(); malloc_logger=lg; pthread_t t; pthread_create(&t,0,tick,0); }
