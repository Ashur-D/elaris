use crate::GlassStyle;
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{
    NSGlassEffectView, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState,
    NSVisualEffectView,
};
use objc2_foundation::{NSRect, NSString};
use objc2_quartz_core::{CALayer, CAMetalLayer};

enum Effect {
    Liquid(Retained<NSGlassEffectView>),
    Frosted { view: Retained<NSVisualEffectView>, mask: Retained<CALayer> },
}

impl Effect {
    fn new(mtm: MainThreadMarker, style: GlassStyle) -> Option<Self> {
        match style.resolved() {
            GlassStyle::Liquid => Some(Self::Liquid(NSGlassEffectView::new(mtm))),
            GlassStyle::Frosted => {
                let view = NSVisualEffectView::new(mtm);
                view.setBlendingMode(NSVisualEffectBlendingMode::WithinWindow);
                view.setMaterial(NSVisualEffectMaterial::Popover);
                view.setState(NSVisualEffectState::Active);
                view.setWantsLayer(true);
                let mask = view.layer()?;
                mask.setMasksToBounds(true);
                mask.setCornerCurve(&NSString::from_str("continuous"));
                Some(Self::Frosted { view, mask })
            }
        }
    }

    fn view(&self) -> &NSView {
        match self {
            Self::Liquid(view) => view,
            Self::Frosted { view, .. } => view,
        }
    }

    fn attach(&self, content: &NSView) {
        match self {
            Self::Liquid(view) => view.setContentView(Some(content)),
            Self::Frosted { view, .. } => view.addSubview(content),
        }
    }

    fn detach(&self, content: &NSView) {
        match self {
            Self::Liquid(view) => view.setContentView(None),
            Self::Frosted { .. } => content.removeFromSuperview(),
        }
        self.view().removeFromSuperview();
    }

    fn set_radius(&self, radius: f64) {
        match self {
            Self::Liquid(view) => view.setCornerRadius(radius),
            Self::Frosted { mask, .. } => mask.setCornerRadius(radius),
        }
    }
}

pub struct Panel {
    container: Retained<NSView>,
    content: Retained<NSView>,
    metal: Retained<CAMetalLayer>,
    backing: Retained<CALayer>,
    effect: Effect,
}

impl Panel {
    pub fn new(mtm: MainThreadMarker, style: GlassStyle, container: Retained<NSView>) -> Option<Self> {
        container.setWantsLayer(true);
        let backing = container.layer()?;
        let effect = Effect::new(mtm, style)?;
        let content = NSView::new(mtm);
        let metal = CAMetalLayer::new();
        metal.setOpaque(false);
        metal.setContentsGravity(&NSString::from_str("topLeft"));
        content.setLayer(Some(&metal));
        content.setWantsLayer(true);
        effect.attach(&content);
        container.addSubview(effect.view());
        Some(Self { container, content, metal, backing, effect })
    }

    pub fn container(&self) -> &NSView {
        &self.container
    }

    pub fn content(&self) -> &NSView {
        &self.content
    }

    pub fn layer(&self) -> &CAMetalLayer {
        &self.metal
    }

    pub fn style(&self) -> GlassStyle {
        match self.effect {
            Effect::Liquid(_) => GlassStyle::Liquid,
            Effect::Frosted { .. } => GlassStyle::Frosted,
        }
    }

    pub fn update(
        &mut self,
        mtm: MainThreadMarker,
        style: GlassStyle,
        frame: NSRect,
        scale: f64,
        radius: u32,
        order: usize,
    ) -> Option<()> {
        if self.style() != style.resolved() {
            let next = Effect::new(mtm, style)?;
            self.effect.detach(&self.content);
            next.attach(&self.content);
            self.container.addSubview(next.view());
            self.effect = next;
        }
        self.container.setFrame(frame);
        let bounds = self.container.bounds();
        self.effect.view().setFrame(bounds);
        self.content.setFrame(bounds);
        self.effect.set_radius(f64::from(radius).min(bounds.size.width.min(bounds.size.height) * 0.5));
        self.metal.setContentsScale(scale);
        self.backing.setZPosition(2.0 + order as f64);
        Some(())
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        self.container.removeFromSuperview();
    }
}
