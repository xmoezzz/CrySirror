// SPDX-License-Identifier: MPL-2.0
//! The retained layers of one ADV frame. They are compared with the layers of
//! the frame before, and only the changed ones go to the shared layer system.
//! Falling petals, snow and similar pictures move hundreds of elements in every
//! frame, so this path does not use JSON values.
use crysirror_scene::layer::{Blend, GlyphOutline, GlyphOutlineKernel, LayerCommand, LayerSpec, Paint, PositionedGlyph, SpriteTransform};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub enum LayerPaint {
    Group { tint: [u8; 4], add: [f32; 3] },
    Solid([u8; 4]),
    Image(Arc<str>),
    Backdrop,
    /// The first `visible` glyphs of a line layout with the message outline.
    Glyphs { glyphs: Arc<Vec<PositionedGlyph>>, visible: usize, font: String, size: f32, color: [u8; 4] },
}
impl LayerPaint {
    pub const GROUP: Self = Self::Group { tint: [255; 4], add: [0.; 3] };
}
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub id: u32,
    pub parent: Option<u32>,
    pub rect: [f32; 4],
    pub paint: LayerPaint,
    pub opacity: u8,
    pub order: [i32; 2],
    pub scale: [f32; 2],
    pub rotate: f32,
    pub pivot: [f32; 2],
    pub matrix: Option<[f32; 16]>,
    pub clip: Option<[f32; 4]>,
    pub uv: Option<[f32; 4]>,
    pub blend: Blend,
}
impl Layer {
    pub fn new(id: u32, parent: Option<u32>, rect: [f32; 4], paint: LayerPaint, order: [i32; 2]) -> Self {
        Self {
            id,
            parent,
            rect,
            paint,
            opacity: 255,
            order,
            scale: [1.; 2],
            rotate: 0.,
            pivot: [0.; 2],
            matrix: None,
            clip: None,
            uv: None,
            blend: Blend::default(),
        }
    }
    pub fn spec(&self) -> LayerSpec {
        let paint = match &self.paint {
            LayerPaint::Group { tint, add } => Paint::Group { tint: *tint, add: *add },
            LayerPaint::Solid(color) => Paint::Solid { color: *color },
            LayerPaint::Image(asset) => Paint::Image { asset: asset.to_string(), tint: [255; 4] },
            LayerPaint::Backdrop => Paint::Backdrop { history: false, mip_canvas: None },
            LayerPaint::Glyphs { glyphs, visible, font, size, color } => Paint::GlyphRun {
                font: font.clone(),
                size: *size,
                color: *color,
                bold: false,
                glyphs: glyphs[..*visible].to_vec(),
                reveal: None,
                blur: None,
                outline: Some(GlyphOutline { radius: 2, color: [0, 0, 0, 255], kernel: GlyphOutlineKernel::Disk }),
            },
        };
        LayerSpec {
            pose_copies: None,
            clock_paused: false,
            id: self.id,
            parent: self.parent,
            rect: self.rect,
            paint,
            transform: SpriteTransform {
                local_matrix: self.matrix,
                scale_x: self.scale[0],
                scale_y: self.scale[1],
                rotate: self.rotate,
                pivot_x: self.pivot[0],
                pivot_y: self.pivot[1],
                ..Default::default()
            },
            order: self.order,
            tie_order: None,
            clip: self.clip,
            viewport_clip: None,
            source_crop: None,
            opacity: self.opacity,
            visible: true,
            blend: self.blend,
            uv: self.uv,
            sampling: Default::default(),
            filter: None,
        }
    }
}
/// A layer of the scene or a layer of the message window document.
#[derive(Clone, Debug)]
pub enum FrameLayer {
    Own(Layer),
    Document(Arc<LayerSpec>),
}
impl FrameLayer {
    pub fn id(&self) -> u32 {
        match self {
            Self::Own(l) => l.id,
            Self::Document(l) => l.id,
        }
    }
    pub fn parent(&self) -> Option<u32> {
        match self {
            Self::Own(l) => l.parent,
            Self::Document(l) => l.parent,
        }
    }
    pub fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Own(a), Self::Own(b)) => a == b,
            // The document makes new layers when it changes.
            (Self::Document(a), Self::Document(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
    pub fn put(&self) -> LayerCommand {
        let layer = match self {
            Self::Own(l) => l.spec(),
            Self::Document(l) => l.as_ref().clone(),
        };
        LayerCommand::Put { layer }
    }
}
impl From<Layer> for FrameLayer {
    fn from(layer: Layer) -> Self {
        Self::Own(layer)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_typed_layer_is_the_layer_of_the_json_schema() {
        let mut petal = Layer::new(7, Some(1), [10., 20., 30., 40.], LayerPaint::Image("data/picture/petal.dzi".into()), [5, 2]);
        petal.opacity = 128;
        petal.rotate = 0.5;
        petal.pivot = [15., 20.];
        let parsed: LayerSpec = serde_json::from_value(json!({
            "id": 7, "parent": 1, "rect": [10., 20., 30., 40.], "order": [5, 2], "opacity": 128,
            "paint": {"kind": "image", "asset": "data/picture/petal.dzi"},
            "transform": {"rotate": 0.5, "pivot_x": 15., "pivot_y": 20.}
        }))
        .unwrap();
        assert_eq!(serde_json::to_value(petal.spec()).unwrap(), serde_json::to_value(parsed).unwrap());
    }
    #[test]
    fn only_a_changed_layer_differs_from_the_last_frame() {
        let still = Layer::new(1, None, [0., 0., 8., 8.], LayerPaint::Solid([0, 0, 0, 255]), [0, 0]);
        let mut moved = still.clone();
        moved.rect[0] = 1.;
        assert!(FrameLayer::from(still.clone()).same(&still.clone().into()));
        assert!(!FrameLayer::from(moved).same(&still.clone().into()));
        let document = Arc::new(still.spec());
        assert!(FrameLayer::Document(document.clone()).same(&FrameLayer::Document(document.clone())));
        assert!(!FrameLayer::Document(document).same(&FrameLayer::Document(Arc::new(still.spec()))));
    }
}
