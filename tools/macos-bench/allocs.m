// Who allocates on the main thread between frames: stacks from malloc_logger, frames 60 to 160.
#import <AppKit/AppKit.h>
#import <QuartzCore/CAMetalLayer.h>
#import <objc/runtime.h>
#include <execinfo.h>
#include <pthread.h>
typedef void (ml_t)(uint32_t, uintptr_t, uintptr_t, uintptr_t, uintptr_t, uint32_t);
extern ml_t *malloc_logger;
#define N 400000
#define D 26
static void *(*st)[D]; static unsigned char *dep; static uint32_t *sz; static int n; static int frame; static int in;
static id (*orig_next)(id,SEL);
static void lg(uint32_t t,uintptr_t a,uintptr_t b,uintptr_t c,uintptr_t r,uint32_t h){ if(!(t&2)||!pthread_main_np()||in||frame<60||frame>=160||n>=N)return; in=1; dep[n]=backtrace(st[n],D); sz[n]=(uint32_t)((t&4)?c:b); n++; in=0; }
static void fin(void); static id my_next(id s,SEL c){ if(++frame==161) fin(); return orig_next(s,c);}
static void fin(void){ malloc_logger=0; FILE*f=fopen(getenv("ALLOC_OUT"),"w"); for(int i=0;i<n;i++){ fprintf(f,"%u",sz[i]); for(int j=1;j<dep[i];j++) fprintf(f," %p",st[i][j]); fputc('\n',f);} 
 extern const struct mach_header* _dyld_get_image_header(uint32_t); extern const char*_dyld_get_image_name(uint32_t); extern uint32_t _dyld_image_count(void);
 for(uint32_t i=0;i<_dyld_image_count();i++) fprintf(f,"I %p %s\n",_dyld_get_image_header(i),_dyld_get_image_name(i)); fclose(f);}
__attribute__((constructor)) static void start(void){ if(!getenv("ALLOC_OUT"))return; st=calloc(N,sizeof *st);dep=calloc(N,1);sz=calloc(N,4);
 orig_next=(void*)method_setImplementation(class_getInstanceMethod([CAMetalLayer class],@selector(nextDrawable)),(IMP)my_next); void*w[2];backtrace(w,2); malloc_logger=lg;}
