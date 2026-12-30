use crate::scan::{Point, vector};

// From a flat code, in modules, to where the camera sees it.
#[derive(Clone, Copy)]
pub(super) struct Perspective([[f32; 3]; 3]);

impl Perspective {
    pub(super) fn between(from: [Point; 4], to: [Point; 4]) -> Self {
        let (Self(from), Self(to)) = (Self::of_unit_square(from), Self::of_unit_square(to));
        let inverse = adjugate(&from);
        Self(std::array::from_fn(|row| {
            std::array::from_fn(|column| (0..3).map(|at| to[row][at] * inverse[at][column]).sum())
        }))
    }

    fn of_unit_square([a, b, c, d]: [Point; 4]) -> Self {
        let cross = |one: Point, other: Point| one[0] * other[1] - one[1] * other[0];
        let bend = [0, 1].map(|axis| a[axis] - b[axis] + c[axis] - d[axis]);
        let (one, other) = (vector(c, b), vector(c, d));
        let area = cross(one, other);
        let (x, y) = (cross(bend, other) / area, cross(one, bend) / area);
        let row = |axis: usize| {
            [
                b[axis] - a[axis] + x * b[axis],
                d[axis] - a[axis] + y * d[axis],
                a[axis],
            ]
        };
        Self([row(0), row(1), [x, y, 1.0]])
    }

    pub(super) fn map(&self, [x, y]: Point) -> Point {
        let [across, down, depth] = self.0.map(|[a, b, c]| a * x + b * y + c);
        [across / depth, down / depth]
    }
}

fn adjugate(matrix: &[[f32; 3]; 3]) -> [[f32; 3]; 3] {
    let cofactor = |row: usize, column: usize| {
        let [a, b] = [(row + 1) % 3, (row + 2) % 3];
        let [c, d] = [(column + 1) % 3, (column + 2) % 3];
        matrix[c][a] * matrix[d][b] - matrix[c][b] * matrix[d][a]
    };
    std::array::from_fn(|row| std::array::from_fn(|column| cofactor(row, column)))
}
