package dev.aratu;

import java.util.concurrent.atomic.AtomicLong;
import java.util.function.Consumer;

/** A Rust closure that takes the first value it is given. */
final class NativeCallback implements Consumer<Object> {
    private final AtomicLong task;

    NativeCallback(long task) {
        this.task = new AtomicLong(task);
    }

    @Override
    public void accept(Object value) {
        long pending = task.getAndSet(0);
        if (pending != 0) {
            Native.runTask(value, pending);
        }
    }
}
