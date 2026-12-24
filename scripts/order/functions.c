/* Linked into an app whose functions were built to say that they run: tells each one once, in the
 * order they first ran, to the log. */
#include <android/log.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <unistd.h>

#define MOST 100000
#define SECONDS 13

static uintptr_t ran[MOST];
static unsigned count;

void __sanitizer_cov_trace_pc_guard_init(uint32_t *start, uint32_t *stop) {
    while (start < stop) *start++ = 1;
}

void __sanitizer_cov_trace_pc_guard(uint32_t *guard) {
    if (!*guard) return;
    *guard = 0;
    unsigned at = __atomic_fetch_add(&count, 1, __ATOMIC_RELAXED);
    if (at < MOST) ran[at] = (uintptr_t)__builtin_return_address(0);
}

static void *tell(void *nothing) {
    sleep(SECONDS);
    uintptr_t here = (uintptr_t)&__sanitizer_cov_trace_pc_guard;
    unsigned all = count < MOST ? count : MOST;
    for (unsigned at = 0; at < all; at++) {
        __android_log_print(ANDROID_LOG_INFO, "aratu-ran", "%ld", (long)(ran[at] - here));
        if (at % 100 == 0) usleep(2000);
    }
    __android_log_print(ANDROID_LOG_INFO, "aratu-ran", "end");
    return nothing;
}

__attribute__((constructor)) static void begin(void) {
    pthread_t thread;
    pthread_create(&thread, 0, tell, 0);
}
