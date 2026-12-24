/* Linked into an app as it is built for release: closes every page of its code, and tells the
 * address that opened each one to the log. It finds what `functions.c` cannot see. */
#define _GNU_SOURCE
#include <android/log.h>
#include <link.h>
#include <pthread.h>
#include <signal.h>
#include <stdint.h>
#include <sys/mman.h>
#include <unistd.h>

#define MOST 10000
#define SECONDS 13
#define PAGE 4096ul
#define STAYS_OPEN __attribute__((section(".stays_open"), used))

static uintptr_t start, end, opened[MOST];
static unsigned count;
static struct sigaction before;

STAYS_OPEN __attribute__((aligned(PAGE))) void aratu_page_closed(int number, siginfo_t *info, void *context) {
    uintptr_t at = (uintptr_t)info->si_addr;
    if (at < start || at >= end) {
        sigaction(SIGSEGV, &before, 0);
        return;
    }
    unsigned one = __atomic_fetch_add(&count, 1, __ATOMIC_RELAXED);
    if (one < MOST) opened[one] = at;
    mprotect((void *)(at & ~(PAGE - 1)), PAGE, PROT_READ | PROT_EXEC);
}

STAYS_OPEN static void *tell(void *nothing) {
    sleep(SECONDS);
    uintptr_t here = (uintptr_t)&aratu_page_closed;
    for (unsigned at = 0; at < count && at < MOST; at++) {
        __android_log_print(ANDROID_LOG_INFO, "aratu-ran", "%ld", (long)(opened[at] - here));
        if (at % 100 == 0) usleep(2000);
    }
    __android_log_print(ANDROID_LOG_INFO, "aratu-ran", "end");
    return nothing;
}

STAYS_OPEN static int find_code(struct dl_phdr_info *library, size_t size, void *nothing) {
    uintptr_t here = (uintptr_t)&aratu_page_closed - library->dlpi_addr;
    for (int at = 0; at < library->dlpi_phnum; at++) {
        const ElfW(Phdr) *part = &library->dlpi_phdr[at];
        int has_this = here >= part->p_vaddr && here < part->p_vaddr + part->p_memsz;
        if (part->p_type == PT_LOAD && (part->p_flags & PF_X) && has_this) {
            start = library->dlpi_addr + part->p_vaddr;
            end = start + part->p_memsz;
        }
    }
    return 0;
}

STAYS_OPEN __attribute__((constructor)) static void begin(void) {
    dl_iterate_phdr(find_code, 0);
    struct sigaction action = {0};
    action.sa_sigaction = aratu_page_closed;
    action.sa_flags = SA_SIGINFO | SA_NODEFER | SA_ONSTACK;
    sigaction(SIGSEGV, &action, &before);
    pthread_t thread;
    pthread_create(&thread, 0, tell, 0);
    uintptr_t first = start & ~(PAGE - 1), here = (uintptr_t)&aratu_page_closed;
    mprotect((void *)first, here - first, PROT_NONE);
}
