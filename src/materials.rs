//! Block counts needed to build a grid.

use crate::grid::BlockGrid;

pub struct Line {
    pub block: &'static str,
    pub count: u32,
    /// Full stacks of 64.
    pub stacks: u32,
    pub rest: u32,
}

/// One line per block, most used first.
pub fn materials(g: &BlockGrid) -> Vec<Line> {
    count(g, &g.cells)
}

/// The same for one layer, counted from the bottom.
pub fn materials_layer(g: &BlockGrid, y: u32) -> Vec<Line> {
    let area = g.size[0] as usize * g.size[2] as usize;
    let cells = g.cells.chunks(area.max(1)).nth(y as usize);
    count(g, cells.unwrap_or_default())
}

fn count(g: &BlockGrid, cells: &[u16]) -> Vec<Line> {
    // Slot 0 counts air.
    let mut counts = vec![0u32; g.palette.len() + 1];
    for &k in cells {
        if let Some(n) = counts.get_mut(usize::from(k)) {
            *n += 1;
        }
    }
    let mut lines: Vec<Line> = g
        .palette
        .iter()
        .zip(&counts[1..])
        .map(|(block, &count)| Line {
            block: block.id,
            count,
            stacks: count / 64,
            rest: count % 64,
        })
        .filter(|l| l.count > 0)
        .collect();
    lines.sort_by_key(|l| std::cmp::Reverse(l.count));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::filler;

    fn grid(cells: Vec<u16>) -> BlockGrid {
        BlockGrid {
            size: [cells.len() as u32, 1, 1],
            palette: vec![filler(); 2],
            cells,
        }
    }

    #[test]
    fn materials_stacks() {
        let lines = materials(&grid(vec![1; 130]));
        assert_eq!(lines.len(), 1);
        let l = &lines[0];
        assert_eq!(
            (l.block, l.count, l.stacks, l.rest),
            ("minecraft:cobblestone", 130, 2, 2)
        );
    }

    #[test]
    fn layers_add_up_to_the_total() {
        let mut g = grid(vec![0, 1, 1, 1, 1, 0]);
        g.size = [2, 3, 1];
        let layer = |y| materials_layer(&g, y).iter().map(|l| l.count).sum::<u32>();
        assert_eq!([layer(0), layer(1), layer(2), layer(3)], [1, 2, 1, 0]);
        assert_eq!(materials(&g)[0].count, 4);
    }

    #[test]
    fn materials_sum_equals_nonair() {
        let lines = materials(&grid(vec![0, 1, 2, 2, 0, 2]));
        let counts: Vec<u32> = lines.iter().map(|l| l.count).collect();
        assert_eq!(counts, [3, 1]);
    }
}
