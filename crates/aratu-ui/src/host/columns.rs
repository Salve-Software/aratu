//! Columns by the slot of an element. They have room for a whole screen from the start, or each would
//! be copied four times on the way there. The system gives no memory for what is not written of it.

pub(super) const ROOM_AT_FIRST: usize = 1024;

pub(super) fn lengthen<T: Clone>(column: &mut Vec<T>, len: usize, empty: T) {
    if column.capacity() == 0 {
        column.reserve_exact(len.max(ROOM_AT_FIRST));
    }
    column.resize(len, empty);
}
