// Invisible windows as in gputime.m, and no GPU work of its own. Logs the time from the process's
// start to the first frame asked for, every frame's time, and the main thread's allocations between frames.
#import <AppKit/AppKit.h>
#import <QuartzCore/CAMetalLayer.h>
#import <objc/runtime.h>
#include <sys/sysctl.h>
#include <sys/time.h>
#include <pthread.h>
#include <unistd.h>
typedef void (ml_t)(uint32_t, uintptr_t, uintptr_t, uintptr_t, uintptr_t, uint32_t);
extern ml_t *malloc_logger;
static double t0; static int fd = -1; static unsigned long allocs; static id (*orig_next)(id, SEL);
static double now(void){struct timeval t;gettimeofday(&t,0);return t.tv_sec*1e3+t.tv_usec/1e3;}
static void count(uint32_t type, uintptr_t a, uintptr_t b, uintptr_t c, uintptr_t r, uint32_t n){ if((type&2)&&pthread_main_np()) allocs++; }
static id my_next(id s, SEL c){ unsigned long n=allocs; char b[64]; int l=snprintf(b,64,"%.2f %lu\n",now()-t0,n); write(fd,b,l); allocs=0; return orig_next(s,c);}
static void my_front(id self, SEL sel, id x){ NSWindow*w=self; w.alphaValue=0; w.ignoresMouseEvents=YES; w.hasShadow=NO; w.animationBehavior=NSWindowAnimationBehaviorNone; w.level=NSFloatingWindowLevel; [w orderFrontRegardless]; }
static BOOL (*orig_policy)(id,SEL,NSApplicationActivationPolicy);
static BOOL my_policy(id s,SEL c,NSApplicationActivationPolicy p){return orig_policy(s,c,NSApplicationActivationPolicyProhibited);}
static void nop(id s,SEL c){} static void nop1(id s,SEL c,BOOL b){} static BOOL no(id s,SEL c){return NO;}
static NSWindowOcclusionState occ(id s,SEL c){return NSWindowOcclusionStateVisible;}
static CGFloat two(id s,SEL c){return 2;}
static IMP put(Class c,SEL s,IMP f){Method m=class_getInstanceMethod(c,s);return m?method_setImplementation(m,f):0;}
__attribute__((constructor)) static void start(void){
  const char*p=getenv("LAUNCH_OUT"); if(!p) return; unsetenv("DYLD_INSERT_LIBRARIES");
  int mib[4]={CTL_KERN,KERN_PROC,KERN_PROC_PID,getpid()}; struct kinfo_proc k; size_t n=sizeof k; sysctl(mib,4,&k,&n,0,0);
  t0=k.kp_proc.p_starttime.tv_sec*1e3+k.kp_proc.p_starttime.tv_usec/1e3; fd=creat(p,0644);
  Class W=[NSWindow class],A=[NSApplication class];
  put(W,@selector(makeKeyAndOrderFront:),(IMP)my_front);put(W,@selector(orderFront:),(IMP)my_front);
  put(W,@selector(canBecomeKeyWindow),(IMP)no);put(W,@selector(canBecomeMainWindow),(IMP)no);put(W,@selector(occlusionState),(IMP)occ);
  orig_policy=(void*)put(A,@selector(setActivationPolicy:),(IMP)my_policy);put(A,@selector(activate),(IMP)nop);put(A,@selector(activateIgnoringOtherApps:),(IMP)nop1);
  put(W,@selector(backingScaleFactor),(IMP)two);put([NSScreen class],@selector(backingScaleFactor),(IMP)two);
  orig_next=(void*)put([CAMetalLayer class],@selector(nextDrawable),(IMP)my_next);
  if(getenv("LAUNCH_ALLOCS")) malloc_logger=count;
}
