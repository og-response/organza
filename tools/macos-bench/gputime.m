// Inserted with DYLD_INSERT_LIBRARIES into each benchmark, with no change to it.
// Times every command buffer the app commits on the GPU (GPUEndTime - GPUStartTime).
// Before each commit it waits for the app's previous buffer, then runs one fixed
// compute job and waits for it: the GPU's clock is up and nothing overlaps.
// The job's own time is logged too, as a check that the clock was the same.
// GPUTIME_SCALE=2 makes windows report a backing scale of 2 (Retina).
// Log lines: "F w h ok" at each nextDrawable, "B app_us job_us status frame" for each buffer, where
// frame is the number of F lines before the buffer was committed. The GPU may finish it after the
// next F line, so the order of the lines does not tell whose it is.
#import <Metal/Metal.h>
#import <QuartzCore/CAMetalLayer.h>
#import <AppKit/AppKit.h>
#import <objc/runtime.h>
#include <pthread.h>
#include <stdio.h>
static FILE *out; static pthread_mutex_t mu = PTHREAD_MUTEX_INITIALIZER;
static void (*orig_commit)(id, SEL); static id (*orig_next)(id, SEL);
static id<MTLCommandQueue> jobq; static id<MTLComputePipelineState> jobp; static id<MTLBuffer> jobb;
static __thread int inside; static id<MTLCommandBuffer> last;
static CGFloat forced; static int frames;
static NSString *src = @"#include <metal_stdlib>\nusing namespace metal;\n"
 "kernel void job(device float *o [[buffer(0)]], uint i [[thread_position_in_grid]]) {"
 " float x = float(i) * 1e-6; for (int k = 0; k < 900; k++) x = fma(x, 0.9999f, sin(x) * 1e-3f); o[i & 1023] = x; }";
static double run_job(void) {
  id<MTLCommandBuffer> c = [jobq commandBuffer]; id<MTLComputeCommandEncoder> e = [c computeCommandEncoder];
  [e setComputePipelineState:jobp]; [e setBuffer:jobb offset:0 atIndex:0];
  [e dispatchThreads:MTLSizeMake(1 << 19, 1, 1) threadsPerThreadgroup:MTLSizeMake(256, 1, 1)];
  [e endEncoding]; orig_commit(c, @selector(commit)); [c waitUntilCompleted];
  return (c.GPUEndTime - c.GPUStartTime) * 1e6;
}
static void my_commit(id self, SEL sel) {
  if (inside) { orig_commit(self, sel); return; }
  inside = 1;
  @autoreleasepool {
    id<MTLCommandBuffer> prev; pthread_mutex_lock(&mu); prev = last; last = self; pthread_mutex_unlock(&mu);
    if (prev) [prev waitUntilCompleted];
    double job = run_job(); pthread_mutex_lock(&mu); int frame = frames; pthread_mutex_unlock(&mu);
    [(id<MTLCommandBuffer>)self addCompletedHandler:^(id<MTLCommandBuffer> b) {
      pthread_mutex_lock(&mu);
      fprintf(out, "B %.2f %.2f %d %d\n", (b.GPUEndTime - b.GPUStartTime) * 1e6, job, (int)b.status, frame);
      pthread_mutex_unlock(&mu); }];
    orig_commit(self, sel);
  }
  inside = 0;
}
static id my_next(id self, SEL sel) {
  id d = orig_next(self, sel);
  CGSize s = ((CAMetalLayer *)self).drawableSize;
  pthread_mutex_lock(&mu); frames++; fprintf(out, "F %.0f %.0f %d\n", s.width, s.height, d != nil); pthread_mutex_unlock(&mu);
  return d;
}
// Windows are invisible, take no mouse, no keyboard and no Dock place, and never bring
// the app forward. They report that they are in view, so every framework keeps drawing.
static void my_front(id self, SEL sel, id sender) {
  NSWindow *w = self; w.alphaValue = 0; w.ignoresMouseEvents = YES; w.hasShadow = NO;
  w.animationBehavior = NSWindowAnimationBehaviorNone;
  w.level = NSFloatingWindowLevel; [w orderFrontRegardless]; }
static BOOL my_policy(id self, SEL sel, NSApplicationActivationPolicy p);
static BOOL (*orig_policy)(id, SEL, NSApplicationActivationPolicy);
static BOOL my_policy(id self, SEL sel, NSApplicationActivationPolicy p) { return orig_policy(self, sel, NSApplicationActivationPolicyProhibited); }
static void my_activate(id self, SEL sel) {}
static void my_activate1(id self, SEL sel, BOOL x) {}
static BOOL my_no(id self, SEL sel) { return NO; }
static NSWindowOcclusionState my_occlusion(id self, SEL sel) { return NSWindowOcclusionStateVisible; }
static IMP put(Class c, SEL s, IMP f) { Method m = class_getInstanceMethod(c, s); return m ? method_setImplementation(m, f) : 0; }
static CGFloat my_scale(id self, SEL sel) { return forced; }
static void finish(void) { pthread_mutex_lock(&mu); fflush(out); pthread_mutex_unlock(&mu); }
__attribute__((constructor)) static void start(void) {
  const char *path = getenv("GPUTIME_OUT"); if (!path) return;
  unsetenv("DYLD_INSERT_LIBRARIES"); // not for helper processes
  out = fopen(path, "w"); if (!out) return; setvbuf(out, 0, _IOLBF, 0); atexit(finish);
  @autoreleasepool {
    id<MTLDevice> d = MTLCreateSystemDefaultDevice(); NSError *err = nil;
    jobq = [d newCommandQueue];
    id<MTLLibrary> l = [d newLibraryWithSource:src options:nil error:&err];
    jobp = [d newComputePipelineStateWithFunction:[l newFunctionWithName:@"job"] error:&err];
    if (!jobp) { fprintf(stderr, "gputime: %s\n", err.description.UTF8String); exit(3); }
    jobb = [d newBufferWithLength:4096 options:MTLResourceStorageModePrivate];
    Method m = class_getInstanceMethod([[jobq commandBuffer] class], @selector(commit));
    orig_commit = (void *)method_setImplementation(m, (IMP)my_commit);
    m = class_getInstanceMethod([CAMetalLayer class], @selector(nextDrawable));
    orig_next = (void *)method_setImplementation(m, (IMP)my_next);
    Class W = [NSWindow class], A = [NSApplication class];
    put(W, @selector(makeKeyAndOrderFront:), (IMP)my_front); put(W, @selector(orderFront:), (IMP)my_front);
    put(W, @selector(canBecomeKeyWindow), (IMP)my_no); put(W, @selector(canBecomeMainWindow), (IMP)my_no);
    put(W, @selector(occlusionState), (IMP)my_occlusion);
    orig_policy = (void *)put(A, @selector(setActivationPolicy:), (IMP)my_policy);
    put(A, @selector(activate), (IMP)my_activate); put(A, @selector(activateIgnoringOtherApps:), (IMP)my_activate1);
    const char *s = getenv("GPUTIME_SCALE");
    if (s) { forced = atof(s);
      method_setImplementation(class_getInstanceMethod([NSWindow class], @selector(backingScaleFactor)), (IMP)my_scale);
      method_setImplementation(class_getInstanceMethod([NSScreen class], @selector(backingScaleFactor)), (IMP)my_scale); }
  }
}
