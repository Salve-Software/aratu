/* A cart of two items whose total is shown: what each change calls, seen from C. */

#include <assert.h>
#include <stdio.h>
#include <stdlib.h>

#include "aratu_reactive.h"

typedef struct {
    int value;
    aratu_signal changes;
} number;

typedef struct {
    number prices[2];
    number unrelated;
    int total;
    aratu_memo total_changes;
    int computed, shown, last_shown, cleaned, dropped;
} cart;

static number number_new(int value) {
    return (number){ value, aratu_signal_new() };
}

static int number_get(const number *number) {
    aratu_signal_read(number->changes);
    return number->value;
}

static void number_set(number *number, int value) {
    number->value = value;
    aratu_signal_changed(number->changes);
}

static bool add_up(void *state) {
    cart *cart = state;
    int total = number_get(&cart->prices[0]) + number_get(&cart->prices[1]);
    bool is_other = cart->computed == 0 || total != cart->total;
    cart->total = total;
    cart->computed++;
    return is_other;
}

static void clean(void *state) { ((cart *)state)->cleaned++; }
static void drop(void *state) { ((cart *)state)->dropped++; }

static void show(void *state) {
    cart *cart = state;
    aratu_memo_read(cart->total_changes);
    cart->last_shown = cart->total;
    cart->shown++;
    aratu_on_cleanup((aratu_function){ .call = clean, .state = cart });
}

static void open(void *state) {
    cart *cart = state;
    cart->total_changes =
        aratu_memo_new((aratu_computation){ .compute = add_up, .state = cart, .drop = drop });
    aratu_effect_new((aratu_function){ .call = show, .state = cart, .drop = drop });
}

static void change_both(void *state) {
    cart *cart = state;
    number_set(&cart->prices[0], 30);
    number_set(&cart->prices[1], 40);
}

static void swap(void *state) {
    cart *cart = state;
    number_set(&cart->prices[0], 40);
    number_set(&cart->prices[1], 30);
}

int main(void) {
    cart cart = { .prices = { number_new(10), number_new(20) }, .unrelated = number_new(0) };
    aratu_scope scope = aratu_scope_new();
    aratu_scope_run(scope, (aratu_function){ .call = open, .state = &cart });
    assert(cart.shown == 1 && cart.last_shown == 30);

    number_set(&cart.unrelated, 1);
    assert(cart.computed == 1);

    number_set(&cart.prices[0], 15);
    assert(cart.shown == 2 && cart.last_shown == 35 && cart.cleaned == 1);

    aratu_batch((aratu_function){ .call = change_both, .state = &cart });
    assert(cart.shown == 3 && cart.last_shown == 70);

    aratu_batch((aratu_function){ .call = swap, .state = &cart });
    assert(cart.computed == 4 && cart.shown == 3);

    aratu_scope_dispose(scope);
    assert(cart.cleaned == 3 && cart.dropped == 2);
    number_set(&cart.prices[0], 1);
    assert(cart.computed == 4 && cart.shown == 3);
    puts("ok");
    return 0;
}
