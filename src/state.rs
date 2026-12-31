use crate::config::{FadeStyle, LaserStyle};
use crate::geometry::{item_hit_test, shape_exact_bounds};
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

pub const SPOTLIGHT_PRESETS: [[u8; 4]; 6] = [
    [250, 204, 21, 112], // Yellow
    [56, 189, 248, 112], // Sky Blue
    [244, 63, 94, 112],  // Rose
    [74, 222, 128, 112], // Mint
    [167, 139, 250, 112], // Violet
    [255, 255, 255, 108], // White
];

pub const PRESET_WIDTHS: [f32; 4] = [2.5, 4.5, 9.0, 16.0];
pub const HIGHLIGHTER_WIDTH_MULT: f32 = 3.2;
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShapeStyle {
    pub filled: bool,
    pub dashed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Cursor,
    Pen,
    Highlighter,
    Eraser,
    Shape(ShapeKind),
    StepStamp,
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

    pub fn to_clamped_i32(&self, max_w: u32, max_h: u32) -> Option<(i32, i32, i32, i32)> {
        if !self.is_valid() {
            return None;
        }
        let x0 = (self.min_x.floor() as i32).clamp(0, max_w as i32);
        let y0 = (self.min_y.floor() as i32).clamp(0, max_h as i32);
        let x1 = (self.max_x.ceil() as i32).clamp(0, max_w as i32);
        let y1 = (self.max_y.ceil() as i32).clamp(0, max_h as i32);
        if x1 > x0 && y1 > y0 {
            Some((x0, y0, x1, y1))
        } else {
            None
        }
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
        filled: bool,
        dashed: bool,
        rounded: bool,
        bounds: BoundingBox,
    },
    StepBadge {
        x: f32,
        y: f32,
        number: u32,
        color: [u8; 3],
        radius: f32,
        bounds: BoundingBox,
    },
    Text {
        x: f32,
        y: f32,
        text: String,
        color: [u8; 3],
        font_size: f32,
        bold: bool,
        has_pill: bool,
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
        let pad = width * 1.9 + 8.0;
        let bounds = BoundingBox::from_points(&points, pad);
        Self::Freehand {
            points,
            color,
            width,
            is_highlighter,
            bounds,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_shape_styled(
        kind: ShapeKind,
        start: (f32, f32),
        end: (f32, f32),
        color: [u8; 3],
        width: f32,
        filled: bool,
        dashed: bool,
        rounded: bool,
    ) -> Self {
        let bounds = shape_exact_bounds(kind, start, end, width);
        Self::Shape {
            kind,
            start,
            end,
            color,
            width,
            filled,
            dashed,
            rounded,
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
        Self::new_shape_styled(kind, start, end, color, width, false, false, true)
    }

    pub fn new_step_badge(x: f32, y: f32, number: u32, color: [u8; 3], radius: f32) -> Self {
        let r = radius.clamp(12.0, 38.0);
        let bounds = BoundingBox::from_rect(x - r, y - r, x + r, y + r, 6.0);
        Self::StepBadge {
            x,
            y,
            number,
            color,
            radius: r,
            bounds,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_text_styled(
        x: f32,
        y: f32,
        text: String,
        color: [u8; 3],
        font_size: f32,
        bold: bool,
        has_pill: bool,
        measured_w: f32,
        measured_h: f32,
    ) -> Self {
        let pad = if has_pill { 16.0 } else { 8.0 };
        let bounds = BoundingBox::from_rect(x, y, x + measured_w, y + measured_h, pad);
        Self::Text {
            x,
            y,
            text,
            color,
            font_size,
            bold,
            has_pill,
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
        Self::new_text_styled(x, y, text, color, font_size, false, false, measured_w, measured_h)
    }

    pub fn bounds(&self) -> BoundingBox {
        match self {
            Self::Freehand { bounds, .. }
            | Self::Shape { bounds, .. }
            | Self::StepBadge { bounds, .. }
            | Self::Text { bounds, .. } => *bounds,
        }
    }
}

#[derive(Debug, Clone)]
pub struct FadingStroke {
    pub points: Vec<StrokePoint>,
    pub point_times: Vec<Instant>,
    pub color: [u8; 3],
    pub width: f32,
    pub created_at: Instant,
    pub duration_secs: f32,
    pub laser_style: LaserStyle,
    pub laser_width_scale: f32,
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
        let n = points.len();
        Self::from_timed_points(
            points,
            vec![created_at; n],
            color,
            width,
            duration_secs,
        )
    }

    pub fn from_timed_points(
        points: Vec<StrokePoint>,
        point_times: Vec<Instant>,
        color: [u8; 3],
        width: f32,
        duration_secs: f32,
    ) -> Self {
        Self::from_timed_points_styled(
            points,
            point_times,
            color,
            width,
            duration_secs,
            LaserStyle::NeonGlow,
            1.0,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn from_timed_points_styled(
        points: Vec<StrokePoint>,
        point_times: Vec<Instant>,
        color: [u8; 3],
        width: f32,
        duration_secs: f32,
        laser_style: LaserStyle,
        laser_width_scale: f32,
    ) -> Self {
        let created_at = point_times.last().copied().unwrap_or_else(Instant::now);
        let ws = laser_width_scale.clamp(0.6, 2.2);
        let pad = width * ws * 3.0 + 16.0;
        let bounds = BoundingBox::from_points(&points, pad);
        Self {
            points,
            point_times,
            color,
            width,
            created_at,
            duration_secs: duration_secs.max(0.5),
            laser_style,
            laser_width_scale: ws,
            bounds,
        }
    }

    /// Returns smooth opacity in 0.0..=1.0 for the newest point, or 0.0 once expired.
    pub fn alpha_at(&self, now: Instant) -> f32 {
        let latest = self.point_times.last().copied().unwrap_or(self.created_at);
        let elapsed = now.saturating_duration_since(latest).as_secs_f32();
        if elapsed >= self.duration_secs {
            0.0
        } else {
            let t = 1.0 - (elapsed / self.duration_secs);
            t.powf(1.45).clamp(0.0, 1.0)
        }
    }

    /// Returns smooth opacity for an individual point index (enables real-time comet tail fade!).
    pub fn point_alpha_at(&self, idx: usize, now: Instant) -> f32 {
        let pt_time = self.point_times.get(idx).copied().unwrap_or(self.created_at);
        let elapsed = now.saturating_duration_since(pt_time).as_secs_f32();
        if elapsed >= self.duration_secs {
            0.0
        } else {
            let t = 1.0 - (elapsed / self.duration_secs);
            t.powf(1.45).clamp(0.0, 1.0)
        }
    }
}

/// Universal auto-fading annotation (works for Pen, Highlighter, Shapes, Arrows, Step Badges, AND Text!).
#[derive(Debug, Clone)]
pub struct FadingItem {
    pub item: DrawableItem,
    pub created_at: Instant,
    pub hold_secs: f32,
    pub fade_secs: f32,
    pub fade_style: FadeStyle,
}

impl FadingItem {
    pub fn new(item: DrawableItem, created_at: Instant, hold_secs: f32, fade_secs: f32) -> Self {
        Self::with_style(item, created_at, hold_secs, fade_secs, FadeStyle::HeadToTail)
    }

    pub fn with_style(
        item: DrawableItem,
        created_at: Instant,
        hold_secs: f32,
        fade_secs: f32,
        fade_style: FadeStyle,
    ) -> Self {
        Self {
            item,
            created_at,
            hold_secs: hold_secs.max(0.2),
            fade_secs: fade_secs.max(0.3),
            fade_style,
        }
    }

    /// Stays at full `1.0` during `hold_secs`, then smoothly decays to `0.0` over `fade_secs`
    /// using C2-continuous quintic smootherstep (zero abrupt pop at start/end).
    pub fn alpha_at(&self, now: Instant) -> f32 {
        let elapsed = now.saturating_duration_since(self.created_at).as_secs_f32();
        if elapsed <= self.hold_secs {
            1.0
        } else if elapsed >= self.hold_secs + self.fade_secs {
            0.0
        } else {
            let p = (1.0 - ((elapsed - self.hold_secs) / self.fade_secs)).clamp(0.0, 1.0);
            let sm = p * p * p * (p * (p * 6.0 - 15.0) + 10.0);
            sm.clamp(0.0, 1.0)
        }
    }

    /// Returns progressive opacity for normalized position `u ∈ [0.0, 1.0]` along the item.
    /// In `HeadToTail` mode, head (`u = 0.0`) smoothly dissolves before tail (`u = 1.0`)
    /// with a wide soft feather front (`TRAIL_W = 0.52`) and C2 quintic smootherstep.
    pub fn segment_alpha_at(&self, u: f32, now: Instant) -> f32 {
        if self.fade_style == FadeStyle::Uniform {
            return self.alpha_at(now);
        }
        let elapsed = now.saturating_duration_since(self.created_at).as_secs_f32();
        if elapsed <= self.hold_secs {
            return 1.0;
        }
        if elapsed >= self.hold_secs + self.fade_secs {
            return 0.0;
        }
        let t = ((elapsed - self.hold_secs) / self.fade_secs).clamp(0.0, 1.0);
        const TRAIL_W: f32 = 0.52;
        let u = u.clamp(0.0, 1.0);
        let t_start = u * (1.0 - TRAIL_W);
        let t_end = t_start + TRAIL_W;
        if t <= t_start {
            1.0
        } else if t >= t_end {
            0.0
        } else {
            let p = (1.0 - (t - t_start) / TRAIL_W).clamp(0.0, 1.0);
            let sm = p * p * p * (p * (p * 6.0 - 15.0) + 10.0);
            sm.powf(1.12).clamp(0.0, 1.0)
        }
    }
}

#[derive(Debug, Clone)]
pub enum HistoryAction {
    Add(DrawableItem),
    EraseBatch(Vec<(usize, DrawableItem)>),
    Clear(Vec<DrawableItem>),
}

#[derive(Debug, Clone, Default)]
pub struct CanvasPage {
    pub items: Vec<DrawableItem>,
    pub undo_stack: Vec<HistoryAction>,
    pub redo_stack: Vec<HistoryAction>,
    pub step_counter: u32,
}

#[derive(Debug)]
pub struct AppState {
    pub tool: Tool,
    pub active_shape: ShapeKind,
    pub shape_style: ShapeStyle,
    pub step_counter: u32,
    pub color_index: usize,
    pub color: [u8; 3],
    pub pen_width: f32,
    pub board_mode: BoardMode,
    pub ink_hidden: bool,
    pub spotlight_enabled: bool,
    pub ghost_mode: bool,
    pub auto_fade_mode: bool,
    pub active_page: usize,
    pub items: Vec<DrawableItem>,
    pub fading_strokes: Vec<FadingStroke>,
    pub fading_items: Vec<FadingItem>,
    undo_stack: Vec<HistoryAction>,
    redo_stack: Vec<HistoryAction>,
    pages: [CanvasPage; 3],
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
            shape_style: ShapeStyle::default(),
            step_counter: 1,
            color_index: 0,
            color: PALETTE_COLORS[0], // Coral Red stands out on both light & dark UIs
            pen_width: PRESET_WIDTHS[1],
            board_mode: BoardMode::Transparent,
            ink_hidden: false,
            spotlight_enabled: false,
            ghost_mode: false,
            auto_fade_mode: false,
            active_page: 0,
            items: Vec::new(),
            fading_strokes: Vec::new(),
            fading_items: Vec::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            pages: [
                CanvasPage { step_counter: 1, ..CanvasPage::default() },
                CanvasPage { step_counter: 1, ..CanvasPage::default() },
                CanvasPage { step_counter: 1, ..CanvasPage::default() },
            ],
            active_erase_batch: Vec::new(),
        }
    }

    /// Switches to canvas page `0..3`, preserving each page's drawings, undo/redo stacks & step counter.
    pub fn switch_page(&mut self, idx: usize) -> bool {
        let target = idx % self.pages.len();
        if target == self.active_page {
            return false;
        }
        // Save current active state into its slot.
        let cur = self.active_page;
        self.pages[cur].items = std::mem::take(&mut self.items);
        self.pages[cur].undo_stack = std::mem::take(&mut self.undo_stack);
        self.pages[cur].redo_stack = std::mem::take(&mut self.redo_stack);
        self.pages[cur].step_counter = self.step_counter;

        // Swap target page in.
        self.active_page = target;
        self.items = std::mem::take(&mut self.pages[target].items);
        self.undo_stack = std::mem::take(&mut self.pages[target].undo_stack);
        self.redo_stack = std::mem::take(&mut self.pages[target].redo_stack);
        self.step_counter = self.pages[target].step_counter.max(1);
        self.active_erase_batch.clear();
        self.ink_hidden = false;
        true
    }

    pub fn next_page(&mut self) -> usize {
        let next = (self.active_page + 1) % self.pages.len();
        self.switch_page(next);
        self.active_page
    }

    pub fn prev_page(&mut self) -> usize {
        let prev = (self.active_page + self.pages.len() - 1) % self.pages.len();
        self.switch_page(prev);
        self.active_page
    }

    pub fn page_item_counts(&self) -> [usize; 3] {
        let mut counts = [
            self.pages[0].items.len(),
            self.pages[1].items.len(),
            self.pages[2].items.len(),
        ];
        counts[self.active_page] = self.items.len();
        counts
    }

    pub fn effective_width(&self) -> f32 {
        match self.tool {
            Tool::Highlighter => (self.pen_width * HIGHLIGHTER_WIDTH_MULT).clamp(8.0, 96.0),
            Tool::Eraser => (self.pen_width * 2.8).clamp(14.0, 72.0),
            _ => self.pen_width,
        }
    }

    pub fn step_badge_radius(&self, dpi_scale: f32) -> f32 {
        (13.0 + self.pen_width * 0.45).clamp(14.0, 28.0) * dpi_scale.max(1.0)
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

    pub fn place_step_badge(&mut self, x: f32, y: f32, dpi_scale: f32) -> BoundingBox {
        let num = self.step_counter;
        let radius = self.step_badge_radius(dpi_scale);
        let item = DrawableItem::new_step_badge(x, y, num, self.color, radius);
        let bb = item.bounds();
        self.step_counter = self.step_counter.saturating_add(1);
        self.push_item(item);
        bb
    }

    pub fn reset_step_counter(&mut self) {
        self.step_counter = 1;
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
        self.step_counter = 1;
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
            HistoryAction::Add(item) => {
                self.items.pop();
                if let DrawableItem::StepBadge { number, .. } = item {
                    self.step_counter = (*number).max(1);
                }
            }
            HistoryAction::EraseBatch(batch) => {
                for (idx, item) in batch.iter().rev() {
                    let insert_at = (*idx).min(self.items.len());
                    self.items.insert(insert_at, item.clone());
                }
            }
            HistoryAction::Clear(prev) => {
                self.items = prev.clone();
                // Restore step counter past highest badge present.
                let max_num = self
                    .items
                    .iter()
                    .filter_map(|it| match it {
                        DrawableItem::StepBadge { number, .. } => Some(*number),
                        _ => None,
                    })
                    .max()
                    .unwrap_or(0);
                self.step_counter = max_num + 1;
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
                if let DrawableItem::StepBadge { number, .. } = item {
                    self.step_counter = (*number).saturating_add(1);
                }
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
                self.step_counter = 1;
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
        self.fading_items.retain(|f| f.alpha_at(now) > 0.005);
        !self.fading_strokes.is_empty() || !self.fading_items.is_empty()
    }

    pub fn push_or_fade_item(&mut self, item: DrawableItem, hold_secs: f32, fade_secs: f32) -> bool {
        self.push_or_fade_item_styled(item, hold_secs, fade_secs, FadeStyle::HeadToTail)
    }

    pub fn push_or_fade_item_styled(
        &mut self,
        item: DrawableItem,
        hold_secs: f32,
        fade_secs: f32,
        fade_style: FadeStyle,
    ) -> bool {
        if self.auto_fade_mode {
            self.fading_items.push(FadingItem::with_style(
                item,
                Instant::now(),
                hold_secs,
                fade_secs,
                fade_style,
            ));
            true
        } else {
            self.push_item(item);
            false
        }
    }
}
