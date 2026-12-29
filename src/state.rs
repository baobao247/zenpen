use crate::geometry::item_hit_test;
use std::time::Instant;

pub const PALETTE_COLORS: [[u8; 3]; 12] = [
    [0xFF, 0x3B, 0x5C], // Coral Red
    [0xFF, 0x8A, 0x00], // Vivid Orange
    [0xFF, 0xD6, 0x0A], // Sun Yellow
    [0x22, 0xC5, 0x5E], // Emerald
    [0x06, 0xB6, 0xD4], // Cyan
    [0x38, 0xBD, 0xF8], // Sky Blue
    [0x63, 0x66, 0xF1], // Electric Indigo
    [0xEC, 0x48, 0x99], // Magenta
    [0xFF, 0xFF, 0xFF], // Pure White
    [0x94, 0xA3, 0xB8], // Warm Gray
    [0x11, 0x18, 0x27], // Ink Black
    [0xA3, 0xE6, 0x35], // Neon Lime
];

pub const SPOTLIGHT_PRESETS: [[u8; 4]; 4] = [
    [250, 204, 21, 140], // Yellow
    [56, 189, 248, 140], // Sky Blue
    [244, 63, 94, 140],  // Rose
    [74, 222, 128, 140], // Mint
];

pub const PRESET_WIDTHS: [f32; 4] = [3.0, 6.0, 12.0, 22.0];
pub const HIGHLIGHTER_WIDTH_MULT: f32 = 2.6;
pub const MIN_BRUSH_WIDTH: f32 = 1.5;
pub const MAX_BRUSH_WIDTH: f32 = 64.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeKind {
    Arrow,
    Line,
    Rectangle,
    Ellipse,
}

impl ShapeKind {
    pub const ALL: [ShapeKind; 4] = [
        Self::Arrow,
        Self::Line,
        Self::Rectangle,
        Self::Ellipse,
    ];

    pub fn next(self) -> Self {
        match self {
            Self::Arrow => Self::Line,
            Self::Line => Self::Rectangle,
            Self::Rectangle => Self::Ellipse,
            Self::Ellipse => Self::Arrow,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Cursor,
    Pen,
    Highlighter,
    Eraser,
    Shape(ShapeKind),
    Text,
    FadingInk,
}

impl Tool {
    pub fn is_click_through(self) -> bool {
        matches!(self, Self::Cursor)
    }

    pub fn is_shape(self) -> bool {
        matches!(self, Self::Shape(_))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoardMode {
    Transparent,
    Whiteboard,
    Blackboard,
}

impl BoardMode {
    pub fn next(self) -> Self {
        match self {
            Self::Transparent => Self::Whiteboard,
            Self::Whiteboard => Self::Blackboard,
            Self::Blackboard => Self::Transparent,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StrokePoint {
    pub x: f32,
    pub y: f32,
    pub pressure: f32,
}

impl StrokePoint {
    pub const fn new(x: f32, y: f32, pressure: f32) -> Self {
        Self { x, y, pressure }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoundingBox {
    pub min_x: f32,
    pub min_y: f32,
    pub max_x: f32,
    pub max_y: f32,
}

impl BoundingBox {
    pub fn empty() -> Self {
        Self {
            min_x: f32::INFINITY,
            min_y: f32::INFINITY,
            max_x: f32::NEG_INFINITY,
            max_y: f32::NEG_INFINITY,
        }
    }

    pub fn from_points(points: &[StrokePoint], pad: f32) -> Self {
        let mut bb = Self::empty();
        for p in points {
            bb.min_x = bb.min_x.min(p.x);
            bb.min_y = bb.min_y.min(p.y);
            bb.max_x = bb.max_x.max(p.x);
            bb.max_y = bb.max_y.max(p.y);
        }
        if bb.is_valid() {
            bb.inflated(pad)
        } else {
            Self {
                min_x: 0.0,
                min_y: 0.0,
                max_x: 0.0,
                max_y: 0.0,
            }
        }
    }

    pub fn from_rect(x1: f32, y1: f32, x2: f32, y2: f32, pad: f32) -> Self {
        Self {
            min_x: x1.min(x2) - pad,
            min_y: y1.min(y2) - pad,
            max_x: x1.max(x2) + pad,
            max_y: y1.max(y2) + pad,
        }
    }

    pub fn is_valid(&self) -> bool {
        self.min_x.is_finite()
            && self.min_y.is_finite()
            && self.max_x.is_finite()
            && self.max_y.is_finite()
            && self.min_x <= self.max_x
            && self.min_y <= self.max_y
    }

    pub fn inflated(&self, pad: f32) -> Self {
        Self {
            min_x: self.min_x - pad,
            min_y: self.min_y - pad,
            max_x: self.max_x + pad,
            max_y: self.max_y + pad,
        }
    }

    pub fn union(&self, other: &Self) -> Self {
        if !self.is_valid() {
            return *other;
        }
        if !other.is_valid() {
            return *self;
        }
        Self {
            min_x: self.min_x.min(other.min_x),
            min_y: self.min_y.min(other.min_y),
            max_x: self.max_x.max(other.max_x),
            max_y: self.max_y.max(other.max_y),
        }
    }

    pub fn intersects(&self, other: &Self) -> bool {
        self.min_x <= other.max_x
            && self.max_x >= other.min_x
            && self.min_y <= other.max_y
            && self.max_y >= other.min_y
    }
}

#[derive(Debug, Clone)]
pub enum DrawableItem {
    Freehand {
        points: Vec<StrokePoint>,
        color: [u8; 3],
        width: f32,
        is_highlighter: bool,
        bounds: BoundingBox,
    },
    Shape {
        kind: ShapeKind,
        start: (f32, f32),
        end: (f32, f32),
        color: [u8; 3],
        width: f32,
        bounds: BoundingBox,
    },
    Text {
        x: f32,
        y: f32,
        text: String,
        color: [u8; 3],
        font_size: f32,
        bounds: BoundingBox,
    },
}

impl DrawableItem {
    pub fn new_freehand(
        points: Vec<StrokePoint>,
        color: [u8; 3],
        width: f32,
        is_highlighter: bool,
    ) -> Self {
        let pad = width * 1.8 + 8.0;
        let bounds = BoundingBox::from_points(&points, pad);
        Self::Freehand {
            points,
            color,
            width,
            is_highlighter,
            bounds,
        }
    }

    pub fn new_shape(
        kind: ShapeKind,
        start: (f32, f32),
        end: (f32, f32),
        color: [u8; 3],
        width: f32,
    ) -> Self {
        let head_pad = if matches!(kind, ShapeKind::Arrow) {
            (width * 4.5 + 18.0).max(26.0)
        } else {
            width * 1.5 + 8.0
        };
        let bounds = BoundingBox::from_rect(start.0, start.1, end.0, end.1, head_pad);
        Self::Shape {
            kind,
            start,
            end,
            color,
            width,
            bounds,
        }
    }

    pub fn new_text(
        x: f32,
        y: f32,
        text: String,
        color: [u8; 3],
        font_size: f32,
        measured_w: f32,
        measured_h: f32,
    ) -> Self {
        let bounds = BoundingBox::from_rect(x, y, x + measured_w, y + measured_h, 6.0);
        Self::Text {
            x,
            y,
            text,
            color,
            font_size,
            bounds,
        }
    }

    pub fn bounds(&self) -> BoundingBox {
        match self {
            Self::Freehand { bounds, .. }
            | Self::Shape { bounds, .. }
            | Self::Text { bounds, .. } => *bounds,
        }
    }
}

#[derive(Debug, Clone)]
pub struct FadingStroke {
    pub points: Vec<StrokePoint>,
    pub color: [u8; 3],
    pub width: f32,
    pub created_at: Instant,
    pub duration_secs: f32,
    pub bounds: BoundingBox,
}

impl FadingStroke {
    pub fn new(
        points: Vec<StrokePoint>,
        color: [u8; 3],
        width: f32,
        created_at: Instant,
        duration_secs: f32,
    ) -> Self {
        let pad = width * 2.8 + 12.0;
        let bounds = BoundingBox::from_points(&points, pad);
        Self {
            points,
            color,
            width,
            created_at,
            duration_secs: duration_secs.max(0.5),
            bounds,
        }
    }

    /// Returns smooth opacity in 0.0..=1.0, or 0.0 once expired.
    pub fn alpha_at(&self, now: Instant) -> f32 {
        let elapsed = now.saturating_duration_since(self.created_at).as_secs_f32();
        if elapsed >= self.duration_secs {
            0.0
        } else {
            let t = 1.0 - (elapsed / self.duration_secs);
            t.powf(1.45).clamp(0.0, 1.0)
        }
    }
}

#[derive(Debug, Clone)]
pub enum HistoryAction {
    Add(DrawableItem),
    EraseBatch(Vec<(usize, DrawableItem)>),
    Clear(Vec<DrawableItem>),
}

#[derive(Debug)]
pub struct AppState {
    pub tool: Tool,
    pub active_shape: ShapeKind,
    pub color_index: usize,
    pub color: [u8; 3],
    pub pen_width: f32,
    pub board_mode: BoardMode,
    pub ink_hidden: bool,
    pub spotlight_enabled: bool,
    pub ghost_mode: bool,
    pub items: Vec<DrawableItem>,
    pub fading_strokes: Vec<FadingStroke>,
    undo_stack: Vec<HistoryAction>,
    redo_stack: Vec<HistoryAction>,
    active_erase_batch: Vec<(usize, DrawableItem)>,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    pub fn new() -> Self {
        Self {
            tool: Tool::Cursor,
            active_shape: ShapeKind::Arrow,
            color_index: 0,
            color: PALETTE_COLORS[0], // Coral Red stands out on both light & dark UIs
            pen_width: PRESET_WIDTHS[1],
            board_mode: BoardMode::Transparent,
            ink_hidden: false,
            spotlight_enabled: false,
            ghost_mode: false,
            items: Vec::new(),
            fading_strokes: Vec::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            active_erase_batch: Vec::new(),
        }
    }

    pub fn effective_width(&self) -> f32 {
        match self.tool {
            Tool::Highlighter => (self.pen_width * HIGHLIGHTER_WIDTH_MULT).clamp(8.0, 96.0),
            Tool::Eraser => (self.pen_width * 2.2).clamp(12.0, 72.0),
            _ => self.pen_width,
        }
    }

    pub fn text_font_size(&self, dpi_scale: f32) -> f32 {
        (16.0 + self.pen_width * 1.45).clamp(16.0, 72.0) * dpi_scale.max(1.0)
    }

    pub fn set_color_index(&mut self, index: usize) {
        let idx = index % PALETTE_COLORS.len();
        self.color_index = idx;
        self.color = PALETTE_COLORS[idx];
    }

    pub fn set_brush_width(&mut self, width: f32) {
        if width.is_finite() {
            self.pen_width = width.clamp(MIN_BRUSH_WIDTH, MAX_BRUSH_WIDTH);
        }
    }

    pub fn adjust_brush_width_by_wheel(&mut self, steps: f32) {
        let factor = 1.15f32.powf(steps);
        self.set_brush_width(self.pen_width * factor);
    }

    pub fn push_item(&mut self, item: DrawableItem) {
        self.items.push(item.clone());
        self.undo_stack.push(HistoryAction::Add(item));
        self.redo_stack.clear();
        self.ink_hidden = false;
    }

    pub fn begin_erase_gesture(&mut self) {
        self.active_erase_batch.clear();
    }

    /// Erases any items intersecting `(x, y)` with `radius`.
    /// Returns the union bounding box of removed items if anything changed.
    pub fn erase_at(&mut self, x: f32, y: f32, radius: f32) -> Option<BoundingBox> {
        let mut dirty = BoundingBox::empty();
        let mut i = 0;
        while i < self.items.len() {
            if item_hit_test(&self.items[i], x, y, radius) {
                let removed = self.items.remove(i);
                dirty = dirty.union(&removed.bounds());
                self.active_erase_batch.push((i, removed));
            } else {
                i += 1;
            }
        }
        if dirty.is_valid() {
            Some(dirty)
        } else {
            None
        }
    }

    pub fn end_erase_gesture(&mut self) {
        if !self.active_erase_batch.is_empty() {
            let batch = std::mem::take(&mut self.active_erase_batch);
            self.undo_stack.push(HistoryAction::EraseBatch(batch));
            self.redo_stack.clear();
        }
    }

    pub fn clear_all(&mut self) -> bool {
        if self.items.is_empty() {
            return false;
        }
        let prev = std::mem::take(&mut self.items);
        self.undo_stack.push(HistoryAction::Clear(prev));
        self.redo_stack.clear();
        true
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(action) = self.undo_stack.pop() else {
            return false;
        };
        match &action {
            HistoryAction::Add(_) => {
                self.items.pop();
            }
            HistoryAction::EraseBatch(batch) => {
                // Reverse the sequential removal order to restore exact indices.
                for (idx, item) in batch.iter().rev() {
                    let insert_at = (*idx).min(self.items.len());
                    self.items.insert(insert_at, item.clone());
                }
            }
            HistoryAction::Clear(prev) => {
                self.items = prev.clone();
            }
        }
        self.redo_stack.push(action);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(action) = self.redo_stack.pop() else {
            return false;
        };
        match &action {
            HistoryAction::Add(item) => {
                self.items.push(item.clone());
            }
            HistoryAction::EraseBatch(batch) => {
                for (idx, _) in batch {
                    if *idx < self.items.len() {
                        self.items.remove(*idx);
                    }
                }
            }
            HistoryAction::Clear(_) => {
                self.items.clear();
            }
        }
        self.undo_stack.push(action);
        true
    }

    pub fn cycle_board_mode(&mut self) -> BoardMode {
        self.board_mode = self.board_mode.next();
        self.board_mode
    }

    pub fn prune_fading_strokes(&mut self, now: Instant) -> bool {
        self.fading_strokes.retain(|s| s.alpha_at(now) > 0.005);
        !self.fading_strokes.is_empty()
    }
}
