//! Mesh Transformation's lattice: a grid of points, each dragged on its own.

/// Mesh Transformation's lattice: a grid of points over the piece, a
/// chosen number across and down, each dragged on its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Lattice {
    /// Points across, at least 2.
    pub columns: usize,
    /// Points down, at least 2.
    pub rows: usize,
    /// Where each point started, row by row.
    pub from: Vec<[f32; 2]>,
    /// Where each point is now.
    pub to: Vec<[f32; 2]>,
}

impl Lattice {
    /// The most points either way.
    pub const MOST: usize = 33;

    /// A `columns` by `rows` lattice of points (clamped to 2 to
    /// [`Self::MOST`]) spread evenly over `[x0, y0, x1, y1]`.
    #[must_use]
    pub fn over([x0, y0, x1, y1]: [f32; 4], columns: usize, rows: usize) -> Self {
        let (columns, rows) = (columns.clamp(2, Self::MOST), rows.clamp(2, Self::MOST));
        let from: Vec<[f32; 2]> = (0..rows)
            .flat_map(|row| (0..columns).map(move |column| (column, row)))
            .map(|(column, row)| {
                [
                    x0 + (x1 - x0) * column as f32 / (columns - 1) as f32,
                    y0 + (y1 - y0) * row as f32 / (rows - 1) as f32,
                ]
            })
            .collect();
        Self {
            columns,
            rows,
            to: from.clone(),
            from,
        }
    }

    /// Moves point `(column, row)` to `to`.
    pub fn drag(&mut self, column: usize, row: usize, to: [f32; 2]) -> bool {
        if column >= self.columns || row >= self.rows {
            return false;
        }
        self.to[row * self.columns + column] = to;
        true
    }

    /// `source` (RGBA8, `width` by `height`) bent by the lattice.
    #[must_use]
    pub fn apply(&self, source: &[u8], width: u32, height: u32) -> Vec<u8> {
        if self.from == self.to {
            return source.to_vec();
        }
        crate::warp::lattice(
            source,
            width,
            height,
            [self.columns, self.rows],
            &self.from,
            &self.to,
            crate::warp::Interpolation::Smooth,
        )
    }
}
