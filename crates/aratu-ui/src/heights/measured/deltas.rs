//! Sparse height corrections with a Fenwick tree in each allocated block.

const BLOCK_ROWS: usize = 64;

#[derive(Debug, PartialEq)]
pub(super) struct Deltas {
    count: usize,
    span: usize,
    root: Option<Node>,
}

#[derive(Debug, PartialEq)]
enum Node {
    Branch(Box<Branch>),
    Block(Box<Block>),
}

#[derive(Debug, Default, PartialEq)]
struct Branch {
    left: Option<Node>,
    right: Option<Node>,
    total: f64,
}

#[derive(Debug, PartialEq)]
struct Block([f64; BLOCK_ROWS]);

impl Deltas {
    pub(super) fn new(count: usize) -> Self {
        Self {
            count,
            span: 1,
            root: None,
        }
    }

    pub(super) fn count(&self) -> usize {
        self.count
    }

    pub(super) fn is_empty(&self) -> bool {
        self.root.is_none()
    }

    pub(super) fn clear(&mut self) {
        self.root = None;
        self.span = 1;
    }

    pub(super) fn resize(&mut self, count: usize) {
        let before = std::mem::replace(&mut self.count, count);
        if count < before {
            truncate(&mut self.root, self.span, count);
            self.compact();
        }
    }

    pub(super) fn set(&mut self, index: usize, height: f32, estimate: f64) -> bool {
        let estimated = f64::from(height) == estimate;
        let wanted = block_span(index + 1);
        if wanted > self.span {
            if estimated {
                return false;
            }
            self.grow(wanted);
        }
        let changed = set(&mut self.root, self.span, index, height, estimate);
        if changed && estimated {
            self.compact();
        }
        changed
    }

    pub(super) fn prefix(&self, count: usize) -> f64 {
        prefix(self.root.as_ref(), self.span, count)
    }

    /// Goes over the corrections there are, in order.
    pub(super) fn each(&self, f: &mut impl FnMut(usize, f64)) {
        each(self.root.as_ref(), self.span, 0, f);
    }

    fn grow(&mut self, wanted: usize) {
        if let Some(mut root) = self.root.take() {
            while self.span < wanted {
                root = Node::Branch(Box::new(Branch {
                    total: root.total(),
                    left: Some(root),
                    right: None,
                }));
                self.span *= 2;
            }
            self.root = Some(root);
        }
        self.span = wanted;
    }

    fn compact(&mut self) {
        while let Some(Node::Branch(branch)) = &mut self.root {
            if branch.right.is_some() {
                break;
            }
            self.root = branch.left.take();
            self.span /= 2;
        }
        if self.root.is_none() {
            self.span = 1;
        }
    }

    /// Finds the greatest prefix length satisfying the bound on its accumulated pitch.
    pub(super) fn bound(&self, point: f64, pitch: f64, inclusive: bool) -> usize {
        let passes = |rows: usize, delta: f64| {
            let end = rows as f64 * pitch + delta;
            end < point || (inclusive && end == point)
        };
        let (mut node, mut span) = (self.root.as_ref(), self.span);
        if span <= self.count / BLOCK_ROWS {
            let head = span * BLOCK_ROWS;
            let sum = total(node);
            if passes(head, sum) {
                return estimate_bound(head, self.count, |index| passes(index, sum));
            }
        }
        let (mut start, mut delta) = (0, 0.0);
        while span > 1 {
            let (left, right) = match node {
                Some(Node::Branch(branch)) => (branch.left.as_ref(), branch.right.as_ref()),
                _ => (None, None),
            };
            span /= 2;
            let split = start + span * BLOCK_ROWS;
            let sum = delta + total(left);
            if split <= self.count && passes(split, sum) {
                (start, delta, node) = (split, sum, right);
            } else {
                node = left;
            }
        }
        let block = match node {
            Some(Node::Block(block)) => Some(block),
            _ => None,
        };
        let mut rows = 0;
        let mut step = BLOCK_ROWS;
        while step != 0 {
            let count = rows + step;
            if count <= BLOCK_ROWS && count <= self.count - start {
                let sum = delta + block.map_or(0.0, |block| block.0[count - 1]);
                if passes(start + count, sum) {
                    (rows, delta) = (count, sum);
                }
            }
            step >>= 1;
        }
        start + rows
    }
}

fn estimate_bound(mut first: usize, mut last: usize, passes: impl Fn(usize) -> bool) -> usize {
    while first < last {
        let mid = first + (last - first).div_ceil(2);
        if passes(mid) {
            first = mid;
        } else {
            last = mid - 1;
        }
    }
    first
}

impl Node {
    fn total(&self) -> f64 {
        match self {
            Self::Branch(branch) => branch.total,
            Self::Block(block) => block.0[BLOCK_ROWS - 1],
        }
    }

    fn is_empty(&self) -> bool {
        match self {
            Self::Branch(branch) => branch.left.is_none() && branch.right.is_none(),
            Self::Block(block) => block.0.iter().all(|&delta| delta == 0.0),
        }
    }
}

impl Branch {
    fn refresh(&mut self) {
        self.total = total(self.left.as_ref()) + total(self.right.as_ref());
    }
}

impl Block {
    fn prefix(&self, mut count: usize) -> f64 {
        let mut delta = 0.0;
        while count != 0 {
            delta += self.0[count - 1];
            count &= count - 1;
        }
        delta
    }

    fn point(&self, index: usize) -> f64 {
        let first = index & (index + 1);
        let mut delta = self.0[index];
        let mut end = index;
        while end > first {
            delta -= self.0[end - 1];
            end &= end - 1;
        }
        delta
    }

    fn set(&mut self, index: usize, height: f32, estimate: f64) -> bool {
        let old = estimate + self.point(index);
        if old as f32 == height {
            return false;
        }
        let change = f64::from(height) - old;
        let mut end = index + 1;
        while end <= BLOCK_ROWS {
            self.0[end - 1] += change;
            end += end & end.wrapping_neg();
        }
        true
    }

    fn truncate(&mut self, count: usize) {
        let sum = self.prefix(count);
        for end in count + 1..=BLOCK_ROWS {
            let first = end & (end - 1);
            self.0[end - 1] = if first < count {
                sum - self.prefix(first)
            } else {
                0.0
            };
        }
    }
}

fn total(node: Option<&Node>) -> f64 {
    node.map_or(0.0, Node::total)
}

fn block_span(count: usize) -> usize {
    count.div_ceil(BLOCK_ROWS).next_power_of_two()
}

fn set(slot: &mut Option<Node>, span: usize, index: usize, height: f32, estimate: f64) -> bool {
    let estimated = f64::from(height) == estimate;
    if slot.is_none() && estimated {
        return false;
    }
    let node = slot.get_or_insert_with(|| {
        if span == 1 {
            Node::Block(Box::new(Block([0.0; BLOCK_ROWS])))
        } else {
            Node::Branch(Box::default())
        }
    });
    let changed = match node {
        Node::Branch(branch) => {
            let half = span / 2;
            let rows = half * BLOCK_ROWS;
            let changed = if index < rows {
                set(&mut branch.left, half, index, height, estimate)
            } else {
                set(&mut branch.right, half, index - rows, height, estimate)
            };
            if changed {
                branch.refresh();
            }
            changed
        }
        Node::Block(block) => block.set(index, height, estimate),
    };
    if changed && estimated && node.is_empty() {
        *slot = None;
    }
    changed
}

fn prefix(node: Option<&Node>, span: usize, count: usize) -> f64 {
    if count == 0 {
        return 0.0;
    }
    if count / BLOCK_ROWS >= span {
        return total(node);
    }
    match node {
        Some(Node::Branch(branch)) => {
            let half = span / 2;
            let rows = half * BLOCK_ROWS;
            if count <= rows {
                prefix(branch.left.as_ref(), half, count)
            } else {
                total(branch.left.as_ref()) + prefix(branch.right.as_ref(), half, count - rows)
            }
        }
        Some(Node::Block(block)) => block.prefix(count),
        None => 0.0,
    }
}

fn each(node: Option<&Node>, span: usize, first: usize, f: &mut impl FnMut(usize, f64)) {
    match node {
        Some(Node::Branch(branch)) => {
            let half = span / 2;
            each(branch.left.as_ref(), half, first, f);
            each(branch.right.as_ref(), half, first + half * BLOCK_ROWS, f);
        }
        Some(Node::Block(block)) => {
            let deltas = (0..BLOCK_ROWS).map(|index| (first + index, block.point(index)));
            deltas
                .filter(|(_, delta)| *delta != 0.0)
                .for_each(|(index, delta)| f(index, delta));
        }
        None => {}
    }
}

fn truncate(slot: &mut Option<Node>, span: usize, count: usize) {
    if count == 0 {
        *slot = None;
        return;
    }
    if count / BLOCK_ROWS >= span {
        return;
    }
    let Some(node) = slot else {
        return;
    };
    match node {
        Node::Branch(branch) => {
            let half = span / 2;
            let rows = half * BLOCK_ROWS;
            if count <= rows {
                branch.right = None;
                truncate(&mut branch.left, half, count);
            } else {
                truncate(&mut branch.right, half, count - rows);
            }
            branch.refresh();
        }
        Node::Block(block) => block.truncate(count),
    }
    if node.is_empty() {
        *slot = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaves(node: Option<&Node>) -> usize {
        match node {
            Some(Node::Branch(branch)) => {
                leaves(branch.left.as_ref()) + leaves(branch.right.as_ref())
            }
            Some(Node::Block(_)) => 1,
            None => 0,
        }
    }

    #[test]
    fn a_sparse_billion_row_list_allocates_only_the_blocks_that_change() {
        let count = 1_000_000_003;
        let mut deltas = Deltas::new(count);
        assert!(!deltas.set(900_000_000, 50.0, 50.0));
        assert!(deltas.set(63, 55.0, 50.0));
        assert!(deltas.set(62, 45.0, 50.0));
        assert!(deltas.set(count - 1, 73.0, 50.0));
        assert_eq!(leaves(deltas.root.as_ref()), 2);
        assert_eq!(deltas.prefix(63), -5.0);
        assert_eq!(deltas.prefix(64), 0.0);
        assert_eq!(deltas.prefix(count - 1), 0.0);
        assert_eq!(deltas.prefix(count), 23.0);
        assert_eq!(
            deltas.bound((count - 1) as f64 * 50.0, 50.0, true),
            count - 1
        );
    }

    #[test]
    fn width_invalidation_releases_all_blocks() {
        let mut deltas = Deltas::new(100_000);
        deltas.set(92_032, 55.0, 50.0);
        deltas.clear();
        assert!(deltas.is_empty());
        assert_eq!(deltas.prefix(deltas.count()), 0.0);
        assert_eq!(deltas.count(), 100_000);
        assert_eq!(deltas.span, 1);
    }

    #[test]
    fn the_tree_grows_with_corrections_instead_of_the_row_count() {
        let mut deltas = Deltas::new(64);
        assert!(deltas.set(7, 60.0, 40.0));
        deltas.resize(1_000_000);
        assert!(!deltas.set(500_000, 40.0, 40.0));
        assert_eq!(deltas.span, 1);
        assert_eq!(deltas.bound(40_000_020.0, 40.0, true), 1_000_000);
        assert_eq!(deltas.bound(40_000_020.0, 40.0, false), 999_999);

        assert!(deltas.set(500_000, 80.0, 40.0));
        assert!(deltas.span > 1);
        assert!(deltas.set(500_000, 40.0, 40.0));
        assert_eq!(deltas.span, 1);
        assert_eq!(deltas.prefix(1_000_000), 20.0);
    }
}
