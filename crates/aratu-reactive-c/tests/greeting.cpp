// The signals as a framework in C++ would wrap them.

#include <cassert>
#include <cstdio>
#include <string>
#include <utility>

#include "aratu_reactive.h"

template <typename T>
class Signal {
public:
    explicit Signal(T value) : value_(std::move(value)), changes_(aratu_signal_new()) {}

    const T &get() const {
        aratu_signal_read(changes_);
        return value_;
    }

    void set(T value) {
        if (value == value_) return;
        value_ = std::move(value);
        aratu_signal_changed(changes_);
    }

private:
    T value_;
    aratu_signal changes_;
};

template <typename F>
aratu_function function_of(F run) {
    return {
        [](void *state) { (*static_cast<F *>(state))(); },
        new F(std::move(run)),
        [](void *state) { delete static_cast<F *>(state); },
    };
}

int main() {
    Signal<std::string> name("Ana");
    Signal<int> messages(1);
    std::string shown;
    int times = 0;
    aratu_effect effect = aratu_effect_new(function_of([&] {
        shown = name.get() + ": " + std::to_string(messages.get());
        times++;
    }));
    assert(shown == "Ana: 1");

    name.set("Ana");
    assert(times == 1);

    aratu_batch(function_of([&] {
        name.set("Bia");
        messages.set(2);
    }));
    assert(shown == "Bia: 2" && times == 2);

    aratu_effect_dispose(effect);
    messages.set(3);
    assert(times == 2);
    std::puts("ok");
}
