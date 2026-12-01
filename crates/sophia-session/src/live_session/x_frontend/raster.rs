//! The run loop's handle on the X frontend's raster demand route.
use std::sync::mpsc::TrySendError;

use sophia_protocol::SurfaceRasterRequirements;
use sophia_x_authority::XServerFrontendRasterRouter;

pub(in crate::live_session) struct FrontendRaster {
    router: XServerFrontendRasterRouter,
}

impl FrontendRaster {
    pub(in crate::live_session) fn new(router: XServerFrontendRasterRouter) -> Self {
        Self { router }
    }

    /// Bounded: a full route returns the requirements for the caller to keep.
    pub(in crate::live_session) fn try_route(
        &self,
        requirements: SurfaceRasterRequirements,
    ) -> Result<(), TrySendError<SurfaceRasterRequirements>> {
        self.router.try_route(requirements)
    }
}
