/*
 * Fine-grained signals for any language.
 *
 * The values stay in the language that uses the library. The library knows what was read by what,
 * and calls again only the functions that read something that changed:
 *
 *     static int count = 0;
 *     static aratu_signal count_changes;
 *
 *     static void show(void *unused) {
 *         aratu_signal_read(count_changes);
 *         printf("%d\n", count);
 *     }
 *
 *     count_changes = aratu_signal_new();
 *     aratu_effect_new((aratu_function){ .call = show });
 *     count = 1;
 *     aratu_signal_changed(count_changes);
 *
 * Each thread has a graph of its own. What is made on a thread is only used on it.
 */

#ifndef ARATU_REACTIVE_H
#define ARATU_REACTIVE_H

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* A function with its state. `drop`, which can be null, is called once, when nothing can call the
 * function anymore. */
typedef struct {
    void (*call)(void *state);
    void *state;
    void (*drop)(void *state);
} aratu_function;

/* Like `aratu_function`, for a derived value: it keeps the new value where the language wants it,
 * and tells whether it is another one. */
typedef struct {
    bool (*compute)(void *state);
    void *state;
    void (*drop)(void *state);
} aratu_computation;

typedef struct { uint64_t id; } aratu_signal;
typedef struct { uint64_t id; } aratu_memo;
typedef struct { uint64_t id; } aratu_effect;
typedef struct { uint64_t id; } aratu_scope;

/* A value that is read and that changes. */
aratu_signal aratu_signal_new(void);
/* To be called where the value is read. */
void aratu_signal_read(aratu_signal signal);
/* To be called after the value changed. The effects that depend on it run before it returns. */
void aratu_signal_changed(aratu_signal signal);

/* A value derived from others, computed when it is read and only if one of them changed. */
aratu_memo aratu_memo_new(aratu_computation computation);
/* To be called before the value is read: it is up to date when this returns. */
void aratu_memo_read(aratu_memo memo);

/* Calls the function now, and again each time that something it read changes. */
aratu_effect aratu_effect_new(aratu_function function);
void aratu_effect_dispose(aratu_effect effect);

/* A scope owns what is made while its functions run. Disposing it disposes all of that. */
aratu_scope aratu_scope_new(void);
void aratu_scope_run(aratu_scope scope, aratu_function function);
void aratu_scope_dispose(aratu_scope scope);

/* Calls the function when the effect or the scope that is running runs again or is disposed. */
void aratu_on_cleanup(aratu_function function);

/* Runs the effects once, after all the changes that the function makes. */
void aratu_batch(aratu_function function);
/* What the function reads is not a dependency of who calls this. */
void aratu_untrack(aratu_function function);

#ifdef __cplusplus
}
#endif

#endif
