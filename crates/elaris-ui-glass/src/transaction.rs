/// Suspends Core Animation's implicit animations until dropped, so the layer jumps to its new
/// bounds with the drawable instead of tweening a stale one.
pub struct NoActions(std::marker::PhantomData<*mut ()>);

impl NoActions {
    pub fn begin() -> Self {
        objc2_quartz_core::CATransaction::begin();
        objc2_quartz_core::CATransaction::setDisableActions(true);
        Self(std::marker::PhantomData)
    }
}

impl Drop for NoActions {
    fn drop(&mut self) {
        objc2_quartz_core::CATransaction::commit();
    }
}
