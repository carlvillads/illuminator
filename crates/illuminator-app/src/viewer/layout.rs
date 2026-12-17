//! Viewer layout.

use gpui::{Context, Pixels, Point, Size, Window, point, size};
use illuminator_core::geometry::ViewPlane;
use illuminator_core::slicer::fit_size;

use super::{Layout, Panel, View, ViewHit, Viewer, view_area};

const LIGHTBOX_SLOT_OFFSET: usize = 6;

impl Viewer {
    /// The scan that the labels of layer `index` are drawn on top of when side by side
    pub(super) fn scan_of(&self, index: usize) -> Option<usize> {
        let layer = self.layers.get(index)?;
        let scan = layer.scan.filter(|_| layer.display.label_mode())?;
        self.layers
            .iter()
            .position(|layer| layer.load_id == scan && !layer.display.label_mode())
    }

    /// Layer whose view shows the layer `index`
    pub(super) fn base_layer(&self, index: usize) -> usize {
        if self.layout.is_overlaid() {
            0
        } else {
            self.scan_of(index).unwrap_or(index)
        }
    }

    /// Layers that have their own view
    pub(super) fn base_layers(&self) -> Vec<usize> {
        (0..self.layers.len())
            .filter(|&index| self.base_layer(index) == index)
            .collect()
    }

    /// Layers drawn together in the view of layer `base`. Lowest first.
    pub(super) fn stack(&self, base: usize) -> Vec<usize> {
        let bases: Vec<usize> = (0..self.layers.len())
            .map(|index| self.base_layer(index))
            .collect();
        stack_on(base, &bases)
    }

    /// Every view on screen in reading order
    pub(super) fn views(&self, window: &Window) -> Vec<View> {
        let count = self.layers.len();
        if count == 0 {
            return Vec::new();
        }
        let area = view_area(window).size;
        let mut orthogonal_cells: Vec<ViewCell> = ViewPlane::ALL
            .map(|axis| ViewCell {
                base: 0,
                axis,
                mip: false,
                slice: None,
            })
            .to_vec();
        if self.show_mip {
            orthogonal_cells.push(ViewCell {
                base: 0,
                axis: ViewPlane::Coronal,
                mip: true,
                slice: None,
            });
        }
        let mip = self.show_mip;
        let bases = self.base_layers();
        let cells: Vec<ViewCell> = match self.layout {
            Layout::Orthogonal => orthogonal_cells,
            Layout::Compare => orthogonal_cells
                .iter()
                .flat_map(|&cell| bases.iter().map(move |&base| ViewCell { base, ..cell }))
                .collect(),
            Layout::Grid(axis) => bases
                .iter()
                .map(|&base| ViewCell {
                    base,
                    axis,
                    mip,
                    slice: None,
                })
                .collect(),
            Layout::Single { axis, layer } => {
                let base = self.base_layer(layer.filter(|&index| index < count).unwrap_or(0));
                vec![ViewCell {
                    base,
                    axis,
                    mip,
                    slice: None,
                }]
            }
            Layout::Lightbox(axis) => {
                let (current, slices) = self.layers[0].display.slice_position(axis);
                let (columns, rows) = self.lightbox_grid;
                lightbox_slices(current, slices, self.lightbox_step, columns * rows)
                    .into_iter()
                    .map(|slice| ViewCell {
                        base: 0,
                        axis,
                        mip: false,
                        slice: Some(slice),
                    })
                    .collect()
            }
        };
        let (columns, rows) = match self.layout {
            // a short last page keeps the size of the views
            Layout::Lightbox(_) => self.lightbox_grid,
            Layout::Compare => (bases.len(), cells.len().div_ceil(bases.len())),
            _ => {
                let columns = optimal_grid_columns(cells.len(), area);
                (columns, cells.len().div_ceil(columns))
            }
        };
        let cell_size = size(area.width / columns as f32, area.height / rows as f32);
        let scale = window.scale_factor();
        cells
            .into_iter()
            .enumerate()
            .map(|(n, cell)| {
                let ViewCell {
                    base,
                    axis,
                    mip,
                    slice,
                } = cell;
                let display = &self.layers[base].display;
                let plane = match slice {
                    Some(slice) => display.slice_plane(axis, slice, self.radiological),
                    None => display.plane(axis, self.radiological),
                };
                let (width, height) = (
                    (cell_size.width * scale) as usize,
                    (cell_size.height * scale) as usize,
                );
                let full_size = fit_size(&plane, width, height);
                let fit = (
                    full_size.0 as f64 / width.max(1) as f64,
                    full_size.1 as f64 / height.max(1) as f64,
                );
                let zoom = self.zoom[axis.index()];
                let visible = zoom.visible(fit);
                // the visible part may have another shape than the whole plane so fit it again
                let image_pixels = fit_size(&visible.apply(plane), width, height);
                View {
                    origin: point(
                        (n % columns) as f32 * cell_size.width,
                        (n / columns) as f32 * cell_size.height,
                    ),
                    size: cell_size,
                    axis,
                    base_layer: base,
                    layers: self.stack(base),
                    image_pixels,
                    image_size: size(image_pixels.0 as f32 / scale, image_pixels.1 as f32 / scale),
                    zoom,
                    fit_scale: fit,
                    visible_region: visible,
                    mip,
                    slot: match slice {
                        Some(_) => LIGHTBOX_SLOT_OFFSET + n,
                        None => axis.index() + if mip { 3 } else { 0 },
                    },
                    plane,
                    lightbox_slice: slice,
                    shows_cursor_slice: slice
                        .is_none_or(|slice| slice == display.slice_position(axis).0),
                }
            })
            .collect()
    }

    pub(super) fn hit(&self, position: Point<Pixels>, window: &Window) -> Option<ViewHit> {
        let origin = view_area(window).origin;
        let (x, y) = (
            f32::from(position.x) - origin.x,
            f32::from(position.y) - origin.y,
        );
        self.views(window).into_iter().find_map(|view| {
            let (local_x, local_y) = (x - view.origin.x, y - view.origin.y);
            if local_x < 0.0
                || local_y < 0.0
                || local_x >= view.size.width
                || local_y >= view.size.height
            {
                return None;
            }
            let offset = view.image_offset();
            let in_view = (
                f64::from((local_x - offset.x) / view.image_size.width),
                f64::from(1.0 - (local_y - offset.y) / view.image_size.height),
            );
            let (s, t) = view.visible_region.view_to_plane(in_view);
            Some(ViewHit {
                base: view.base_layer,
                axis: view.axis,
                mip: view.mip,
                s,
                t,
                view_position: in_view,
                image_size: view.image_size,
                fit: view.fit_scale,
                plane: view.plane,
            })
        })
    }

    pub(super) fn set_lightbox_grid(&mut self, grid: (usize, usize), cx: &mut Context<Self>) {
        self.lightbox_grid = grid;
        // images of views that are gone
        let keep = LIGHTBOX_SLOT_OFFSET + grid.0 * grid.1;
        let unused: Vec<Panel> = self
            .layers
            .iter_mut()
            .flat_map(|layer| layer.panels.split_off(keep.min(layer.panels.len())))
            .collect();
        self.release_panels(unused);
        cx.notify();
    }

    pub(super) fn slice_stride(&self) -> f64 {
        match self.layout {
            Layout::Lightbox(_) => self.lightbox_step as f64,
            _ => 1.0,
        }
    }

    /// Steps per Shift+arrow
    pub(super) fn slice_page_length(&self) -> f64 {
        match self.layout {
            Layout::Lightbox(_) => (self.lightbox_grid.0 * self.lightbox_grid.1) as f64,
            _ => 10.0,
        }
    }
}

/// What one view on screen shows before it gets a place and a size.
#[derive(Clone, Copy)]
struct ViewCell {
    /// The layer whose plane the view shows
    base: usize,
    axis: ViewPlane,
    mip: bool,
    /// The slice in lightbox views
    slice: Option<usize>,
}

/// Layers drawn together in the view of layer `base`, lowest first.
/// `bases` has the layer whose view shows it for each layer
fn stack_on(base: usize, bases: &[usize]) -> Vec<usize> {
    let on_top = (0..bases.len()).filter(|&index| index != base && bases[index] == base);
    std::iter::once(base).chain(on_top).collect()
}

fn lightbox_slices(current: usize, count: usize, step: usize, cells: usize) -> Vec<usize> {
    let (step, cells) = (step.max(1), cells.max(1));
    let phase = current % step;
    let page = (current - phase) / step / cells;
    let first = phase + page * cells * step;
    (0..cells)
        .map(|n| first + n * step)
        .take_while(|&slice| slice < count)
        .collect()
}

fn optimal_grid_columns(count: usize, area: Size<f32>) -> usize {
    let cell_side_length = |columns: usize| {
        let rows = count.div_ceil(columns);
        (area.width / columns as f32).min(area.height / rows as f32)
    };
    (1..=count.max(1))
        .max_by(|&a, &b| cell_side_length(a).total_cmp(&cell_side_length(b)))
        .unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::{lightbox_slices, optimal_grid_columns, size, stack_on};

    #[test]
    fn label_maps_are_drawn_on_top_of_their_scan() {
        let bases = [2, 1, 2, 1];
        assert_eq!(stack_on(2, &bases), [2, 0]);
        assert_eq!(stack_on(1, &bases), [1, 3]);
        // overlaid layers keep their order
        assert_eq!(stack_on(0, &[0, 0, 0]), [0, 1, 2]);
    }

    #[test]
    fn lightbox_pages_hold_the_cursor() {
        assert_eq!(lightbox_slices(0, 10, 1, 4), [0, 1, 2, 3]);
        assert_eq!(lightbox_slices(5, 10, 1, 4), [4, 5, 6, 7]);
        assert_eq!(lightbox_slices(9, 10, 1, 4), [8, 9]);
        assert_eq!(lightbox_slices(5, 10, 2, 4), [1, 3, 5, 7]);
        assert_eq!(lightbox_slices(9, 10, 2, 4), [9]);
        assert_eq!(lightbox_slices(4, 10, 2, 4), [0, 2, 4, 6]);
    }

    #[test]
    fn grids_make_cells_as_large_as_possible() {
        let laptop = size(1120.0, 840.0);
        assert_eq!(optimal_grid_columns(1, laptop), 1);
        assert_eq!(optimal_grid_columns(3, laptop), 2);
        assert_eq!(optimal_grid_columns(4, laptop), 2);
        assert_eq!(optimal_grid_columns(3, size(1600.0, 500.0)), 3);
    }
}
