//! Flowing-row layout: every image keeps its own shape (aspect ratio) and
//! shares a common row height, wrapping like words in a paragraph.
//!
//! Pure geometry, independent of any UI toolkit, so it can be tested here and
//! reused by the arranging view, the page preview and, later, the exporter.

use std::ops::Range;

/// A placed image: top-left corner and size, relative to the layout origin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Flow {
    pub items: Vec<Placed>,
    /// Indices of the items on each row, top to bottom.
    pub rows: Vec<Range<usize>>,
    /// Distance from the top of one row to the top of the next.
    pub row_pitch: f32,
    pub row_height: f32,
    /// Horizontal space between neighbours.
    pub gap: f32,
    /// Total height of the laid-out block.
    pub height: f32,
}

/// Lay out images with the given aspect ratios (width / height).
///
/// `below` is extra space reserved under each row, e.g. for wall labels.
/// An image wider than `width` at `row_height` is scaled down to fit.
pub fn flow(aspects: &[f32], width: f32, row_height: f32, gap: f32, below: f32) -> Flow {
    let row_pitch = row_height + below + gap;
    let mut items = Vec::with_capacity(aspects.len());
    let mut rows = Vec::new();
    let mut row_start = 0;
    let mut x = 0.0;
    let mut y = 0.0;

    for (i, &aspect) in aspects.iter().enumerate() {
        let aspect = if aspect.is_finite() && aspect > 0.0 {
            aspect
        } else {
            1.0
        };
        let mut w = row_height * aspect;
        let mut h = row_height;
        if w > width {
            w = width.max(1.0);
            h = w / aspect;
        }
        if i > row_start && x + w > width {
            rows.push(row_start..i);
            row_start = i;
            x = 0.0;
            y += row_pitch;
        }
        items.push(Placed { x, y, w, h });
        x += w + gap;
    }
    if row_start < aspects.len() {
        rows.push(row_start..aspects.len());
    }
    let height = if rows.is_empty() {
        0.0
    } else {
        y + row_height + below
    };
    Flow {
        items,
        rows,
        row_pitch,
        row_height,
        gap,
        height,
    }
}

/// Uniform tiles, `cols` to a row, filling `width`, each with the given
/// `aspect` (width / height, e.g. 0.8 for 4:5). `below` is extra space
/// under each row.
pub fn grid(count: usize, width: f32, cols: usize, aspect: f32, gap: f32, below: f32) -> Flow {
    let cols = cols.max(1);
    let w = ((width - gap * (cols - 1) as f32) / cols as f32).max(1.0);
    grid_sized(count, cols, w, aspect, gap, below)
}

/// How many tiles of width `tile` fit across `width`.
pub fn columns_for(width: f32, tile: f32, gap: f32) -> usize {
    // A hair of tolerance so that exactly five across stays five.
    (((width + gap) / (tile + gap)) + 1e-3).floor().max(1.0) as usize
}

/// Uniform tiles of a given width, `cols` to a row, from the left.
pub fn grid_sized(count: usize, cols: usize, tile: f32, aspect: f32, gap: f32, below: f32) -> Flow {
    let cols = cols.max(1);
    let aspect = if aspect.is_finite() && aspect > 0.0 {
        aspect
    } else {
        1.0
    };
    let w = tile.max(1.0);
    let h = w / aspect;
    let row_pitch = h + below + gap;
    let items = (0..count)
        .map(|i| Placed {
            x: (i % cols) as f32 * (w + gap),
            y: (i / cols) as f32 * row_pitch,
            w,
            h,
        })
        .collect();
    let rows: Vec<Range<usize>> = (0..count)
        .step_by(cols)
        .map(|start| start..(start + cols).min(count))
        .collect();
    let height = if rows.is_empty() {
        0.0
    } else {
        (rows.len() - 1) as f32 * row_pitch + h + below
    };
    Flow {
        items,
        rows,
        row_pitch,
        row_height: h,
        gap,
        height,
    }
}

impl Flow {
    /// The item nearest to a point (inside it, or closest to its edge).
    pub fn nearest(&self, px: f32, py: f32) -> Option<usize> {
        let distance = |p: &Placed| {
            let dx = (p.x - px).max(0.0).max(px - (p.x + p.w));
            let dy = (p.y - py).max(0.0).max(py - (p.y + p.h));
            dx * dx + dy * dy
        };
        (0..self.items.len())
            .min_by(|&a, &b| distance(&self.items[a]).total_cmp(&distance(&self.items[b])))
    }
}

/// Where a dragged image would land if released at a point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DropTarget {
    /// Insert before this index (`0..=len`), counted before the dragged item
    /// is removed. Feed it to [`crate::drop_slot_to_index`].
    pub slot: usize,
    /// Row to draw the insertion marker on.
    pub row: usize,
    /// Horizontal position of the insertion marker.
    pub marker_x: f32,
}

impl Flow {
    /// The gap nearest to point (`px`, `py`), relative to the layout origin.
    pub fn drop_target(&self, px: f32, py: f32) -> Option<DropTarget> {
        if self.rows.is_empty() {
            return None;
        }
        let row = ((py / self.row_pitch).floor().max(0.0) as usize).min(self.rows.len() - 1);
        let range = self.rows[row].clone();
        let slot = range
            .clone()
            .find(|&i| {
                let it = &self.items[i];
                px < it.x + it.w / 2.0
            })
            .unwrap_or(range.end);
        let marker_x = if slot < range.end {
            self.items[slot].x - self.gap / 2.0
        } else {
            let last = &self.items[range.end - 1];
            last.x + last.w + self.gap / 2.0
        };
        Some(DropTarget {
            slot,
            row,
            marker_x,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_shapes_and_wraps() {
        // Row height 100, width 350: a 2:1, a 1:1 and a 1:2 fit (200+100+50
        // plus gaps of 10 = 370 > 350, so the third wraps).
        let f = flow(&[2.0, 1.0, 0.5], 350.0, 100.0, 10.0, 20.0);
        assert_eq!(
            f.items[0],
            Placed {
                x: 0.0,
                y: 0.0,
                w: 200.0,
                h: 100.0
            }
        );
        assert_eq!(
            f.items[1],
            Placed {
                x: 210.0,
                y: 0.0,
                w: 100.0,
                h: 100.0
            }
        );
        assert_eq!(
            f.items[2],
            Placed {
                x: 0.0,
                y: 130.0,
                w: 50.0,
                h: 100.0
            }
        );
        assert_eq!(f.rows, vec![0..2, 2..3]);
        assert_eq!(f.height, 130.0 + 100.0 + 20.0);
    }

    #[test]
    fn very_wide_image_is_scaled_to_fit() {
        let f = flow(&[10.0], 300.0, 100.0, 10.0, 0.0);
        assert_eq!(
            f.items[0],
            Placed {
                x: 0.0,
                y: 0.0,
                w: 300.0,
                h: 30.0
            }
        );
    }

    #[test]
    fn bad_aspect_falls_back_to_square() {
        let f = flow(&[0.0, f32::NAN], 1000.0, 50.0, 0.0, 0.0);
        assert_eq!(f.items[0].w, 50.0);
        assert_eq!(f.items[1].w, 50.0);
    }

    #[test]
    fn uniform_grid() {
        let f = grid(7, 520.0, 5, 0.8, 10.0, 0.0);
        assert_eq!(
            f.items[0],
            Placed {
                x: 0.0,
                y: 0.0,
                w: 96.0,
                h: 120.0
            }
        );
        assert_eq!(
            f.items[4],
            Placed {
                x: 424.0,
                y: 0.0,
                w: 96.0,
                h: 120.0
            }
        );
        assert_eq!(
            f.items[5],
            Placed {
                x: 0.0,
                y: 130.0,
                w: 96.0,
                h: 120.0
            }
        );
        assert_eq!(f.rows, vec![0..5, 5..7]);
        assert_eq!(f.height, 250.0);
        // Drop targets work the same way as for the flowing layout.
        assert_eq!(f.drop_target(500.0, 10.0).unwrap().slot, 5);
        assert_eq!(f.drop_target(200.0, 200.0).unwrap().slot, 7);
        assert!(grid(0, 520.0, 5, 0.8, 10.0, 0.0).rows.is_empty());
    }

    #[test]
    fn sized_grid_and_columns() {
        // Five across exactly, despite floating point.
        let width = 1076.0;
        let tile = (width - 4.0 * 10.0) / 5.0;
        assert_eq!(columns_for(width, tile, 10.0), 5);
        assert_eq!(columns_for(width, tile * 1.3, 10.0), 3);
        assert_eq!(columns_for(width, width * 2.0, 10.0), 1);
        let f = grid_sized(4, 3, 100.0, 1.0, 10.0, 0.0);
        assert_eq!(
            f.items[3],
            Placed {
                x: 0.0,
                y: 110.0,
                w: 100.0,
                h: 100.0
            }
        );
        assert_eq!(f.nearest(105.0, 50.0), Some(0)); // in the gap, nearer the first
        assert_eq!(f.nearest(250.0, 400.0), Some(3));
        assert_eq!(
            grid_sized(0, 3, 100.0, 1.0, 10.0, 0.0).nearest(0.0, 0.0),
            None
        );
    }

    #[test]
    fn empty() {
        let f = flow(&[], 100.0, 100.0, 10.0, 0.0);
        assert!(f.items.is_empty() && f.rows.is_empty());
        assert_eq!(f.height, 0.0);
        assert_eq!(f.drop_target(5.0, 5.0), None);
    }

    #[test]
    fn drop_targets() {
        // Row 0: items 0 (x 0..200) and 1 (x 210..310). Row 1: item 2 (x 0..50).
        let f = flow(&[2.0, 1.0, 0.5], 350.0, 100.0, 10.0, 20.0);
        let slot = |x, y| f.drop_target(x, y).unwrap().slot;
        assert_eq!(slot(-50.0, 50.0), 0);
        assert_eq!(slot(99.0, 50.0), 0);
        assert_eq!(slot(101.0, 50.0), 1);
        assert_eq!(slot(300.0, 50.0), 2); // after item 1, end of row 0
        assert_eq!(slot(10.0, 140.0), 2);
        assert_eq!(slot(40.0, 140.0), 3); // end of the sequence
        assert_eq!(slot(10.0, 9999.0), 2); // below everything: last row
        assert_eq!(slot(10.0, -50.0), 0); // above everything: first row

        let t = f.drop_target(101.0, 50.0).unwrap();
        assert_eq!((t.row, t.marker_x), (0, 205.0));
        let t = f.drop_target(300.0, 50.0).unwrap();
        assert_eq!(t.marker_x, 315.0);
        let t = f.drop_target(40.0, 140.0).unwrap();
        assert_eq!((t.row, t.marker_x), (1, 55.0));
    }
}
