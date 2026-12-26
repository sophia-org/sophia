/// One RENDER picture: a format-aware view over a drawable.
///
/// The record carries what compositing needs and nothing the drawable
/// already knows. `format` decides how the 32-bit store slots behind the
/// drawable are read and written; the clip list is kept in destination
/// coordinates exactly as the client sent it, translated at use.
#[derive(Clone, Debug, PartialEq)]
pub struct XRenderPictureRecord {
    pub drawable: crate::XResourceId,
    pub drawable_is_window: bool,
    pub format: crate::XRenderPictFormatKind,
    pub repeat: crate::XRenderRepeat,
    pub clip_rects: Option<Vec<Rect>>,
    pub clip_x_origin: i16,
    pub clip_y_origin: i16,
    pub component_alpha: bool,
    /// The picture's transform, in the 16.16 fixed point the wire carries.
    ///
    /// `None` is identity, which the setter normalises to so that an
    /// untransformed picture keeps the integer sampling path.
    pub transform: Option<[i32; 9]>,
    pub filter: crate::XRenderPictureFilter,
    /// Set when the picture generates its pixels -- a solid fill or a
    /// gradient -- and therefore has no drawable behind it.
    pub generated: Option<crate::XRenderGeneratedSource>,
}

/// Why a RENDER picture request was refused, kept fine-grained because the
/// extension has error codes of its own and a client's fallback logic keys on
/// which one it receives.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum XRenderPictureError {
    /// The named drawable does not exist or belongs to another namespace.
    Drawable,
    /// The chosen picture id is already a live resource.
    IdInUse,
    /// The format id names no format this server offers.
    UnknownFormat,
    /// The format's depth is not the drawable's depth.
    DepthMismatch,
    /// A value outside what the protocol defines for its attribute.
    InvalidValue,
    /// An attribute this server declines by name (alpha maps, pixmap clip
    /// masks) rather than by silently ignoring it.
    RefusedAttribute,
    /// The named picture does not exist or belongs to another namespace.
    UnknownPicture,
    /// An argument that does not fit the request it arrived with -- a filter
    /// that takes no parameters, sent with parameters.
    ParameterMismatch,
}

impl XAuthorityRuntime {
    /// Apply a value set to a record, shared between create and change.
    fn render_apply_picture_values(
        record: &mut XRenderPictureRecord,
        values: &crate::XRenderPictureValueSet,
    ) -> Result<(), XRenderPictureError> {
        if values.invalid_mask {
            return Err(XRenderPictureError::InvalidValue);
        }
        if values.refused_attribute {
            return Err(XRenderPictureError::RefusedAttribute);
        }
        // Validate the entire write before changing any retained clip state.
        let repeat = values
            .repeat
            .map(|value| {
                crate::XRenderRepeat::from_wire(value).ok_or(XRenderPictureError::InvalidValue)
            })
            .transpose()?;
        let component_alpha = values
            .component_alpha
            .map(|value| match value {
                0 => Ok(false),
                1 => Ok(true),
                _ => Err(XRenderPictureError::InvalidValue),
            })
            .transpose()?;
        if values.clear_clip_mask {
            record.clip_rects = None;
        }
        if let Some(repeat) = repeat {
            record.repeat = repeat;
        }
        if let Some(origin) = values.clip_x_origin {
            record.clip_x_origin = origin;
        }
        if let Some(origin) = values.clip_y_origin {
            record.clip_y_origin = origin;
        }
        if let Some(component_alpha) = component_alpha {
            record.component_alpha = component_alpha;
        }
        Ok(())
    }

    pub(crate) fn render_create_picture(
        &mut self,
        namespace: NamespaceId,
        picture: crate::XResourceId,
        drawable: crate::XResourceId,
        format_id: u32,
        values: &crate::XRenderPictureValueSet,
        generation: u64,
    ) -> Result<(), XRenderPictureError> {
        if self.validate_drawable_access(namespace, drawable).is_err() {
            return Err(XRenderPictureError::Drawable);
        }
        if self.resource_id_in_use(picture) {
            return Err(XRenderPictureError::IdInUse);
        }
        let format = crate::XRenderPictFormatKind::from_format_id(format_id)
            .ok_or(XRenderPictureError::UnknownFormat)?;
        // A format is a view over the drawable's slots, so its depth must be
        // the drawable's depth: binding A8 over a depth-24 window would read
        // color bytes as coverage.
        let (depth, drawable_is_window) = if let Ok(depth) = self.pixmap_depth(namespace, drawable)
        {
            (depth, false)
        } else {
            (self.window_visual(drawable).0, true)
        };
        if format.depth() != depth {
            return Err(XRenderPictureError::DepthMismatch);
        }
        let mut record = XRenderPictureRecord {
            drawable,
            drawable_is_window,
            format,
            repeat: crate::XRenderRepeat::default(),
            clip_rects: None,
            clip_x_origin: 0,
            clip_y_origin: 0,
            component_alpha: false,
            transform: None,
            filter: crate::XRenderPictureFilter::default(),
            generated: None,
        };
        Self::render_apply_picture_values(&mut record, values)?;
        self.resources
            .insert(picture, XResourceKind::Picture, namespace, generation)
            .map_err(|_| XRenderPictureError::IdInUse)?;
        self.render_pictures.insert(picture, record);
        Ok(())
    }

    pub(crate) fn render_change_picture(
        &mut self,
        namespace: NamespaceId,
        picture: crate::XResourceId,
        values: &crate::XRenderPictureValueSet,
    ) -> Result<(), XRenderPictureError> {
        self.resources
            .lookup(namespace, picture, XResourceKind::Picture)
            .map_err(|_| XRenderPictureError::UnknownPicture)?;
        let record = self
            .render_pictures
            .get_mut(&picture)
            .ok_or(XRenderPictureError::UnknownPicture)?;
        // Validation precedes mutation, so changing attributes need not copy
        // the retained rectangle list merely to support rollback on error.
        Self::render_apply_picture_values(record, values)
    }

    pub(crate) fn render_set_picture_clip_rectangles(
        &mut self,
        namespace: NamespaceId,
        picture: crate::XResourceId,
        clip_x_origin: i16,
        clip_y_origin: i16,
        rectangles: Vec<Rect>,
    ) -> Result<(), XRenderPictureError> {
        self.resources
            .lookup(namespace, picture, XResourceKind::Picture)
            .map_err(|_| XRenderPictureError::UnknownPicture)?;
        let record = self
            .render_pictures
            .get_mut(&picture)
            .ok_or(XRenderPictureError::UnknownPicture)?;
        record.clip_x_origin = clip_x_origin;
        record.clip_y_origin = clip_y_origin;
        record.clip_rects = Some(rectangles);
        Ok(())
    }

    /// Create a picture that computes its own pixels.
    ///
    /// A solid fill or a gradient has no drawable, so it can only ever be a
    /// source. Its format is nominally ARGB32 because that is what it
    /// produces, and its repeat is Normal, which is what a client expects of
    /// a source with no bounds.
    pub(crate) fn render_create_generated_picture(
        &mut self,
        namespace: NamespaceId,
        picture: crate::XResourceId,
        source: crate::XRenderGeneratedSource,
        generation: u64,
    ) -> Result<(), XRenderPictureError> {
        if self.resource_id_in_use(picture) {
            return Err(XRenderPictureError::IdInUse);
        }
        self.resources
            .insert(picture, XResourceKind::Picture, namespace, generation)
            .map_err(|_| XRenderPictureError::IdInUse)?;
        self.render_pictures.insert(
            picture,
            XRenderPictureRecord {
                drawable: picture,
                drawable_is_window: false,
                format: crate::XRenderPictFormatKind::Argb32,
                repeat: crate::XRenderRepeat::Normal,
                clip_rects: None,
                clip_x_origin: 0,
                clip_y_origin: 0,
                component_alpha: false,
                transform: None,
                filter: crate::XRenderPictureFilter::default(),
                generated: Some(source),
            },
        );
        Ok(())
    }

    /// The plane a picture is sampled through, whether it reads a drawable
    /// or computes its pixels.
    pub(crate) fn render_source_plane(
        &self,
        record: &XRenderPictureRecord,
    ) -> crate::XRenderSamplePlane {
        match &record.generated {
            Some(source) => crate::XRenderSamplePlane::from_generated(
                source.clone(),
                record.repeat,
                crate::XRenderSampleMapping::new(record.transform, record.filter),
            ),
            None => self.software_buffers.render_sample_plane(
                record.drawable,
                record.format,
                record.repeat,
                record.transform,
                record.filter,
            ),
        }
    }

    pub(crate) fn render_set_picture_transform(
        &mut self,
        namespace: NamespaceId,
        picture: crate::XResourceId,
        matrix: [i32; 9],
    ) -> Result<(), XRenderPictureError> {
        self.resources
            .lookup(namespace, picture, XResourceKind::Picture)
            .map_err(|_| XRenderPictureError::UnknownPicture)?;
        let record = self
            .render_pictures
            .get_mut(&picture)
            .ok_or(XRenderPictureError::UnknownPicture)?;
        // Identity is stored as no transform at all, so an untransformed
        // picture keeps the integer sampling path even after a client sets
        // the matrix explicitly -- which toolkits do, to reset one.
        record.transform = (matrix != crate::X_RENDER_IDENTITY_TRANSFORM).then_some(matrix);
        Ok(())
    }

    pub(crate) fn render_set_picture_filter(
        &mut self,
        namespace: NamespaceId,
        picture: crate::XResourceId,
        filter: crate::XRenderPictureFilter,
    ) -> Result<(), XRenderPictureError> {
        self.resources
            .lookup(namespace, picture, XResourceKind::Picture)
            .map_err(|_| XRenderPictureError::UnknownPicture)?;
        let record = self
            .render_pictures
            .get_mut(&picture)
            .ok_or(XRenderPictureError::UnknownPicture)?;
        record.filter = filter;
        Ok(())
    }

    pub(crate) fn render_free_picture(
        &mut self,
        namespace: NamespaceId,
        picture: crate::XResourceId,
    ) -> Result<(), XRenderPictureError> {
        self.resources
            .lookup(namespace, picture, XResourceKind::Picture)
            .map_err(|_| XRenderPictureError::UnknownPicture)?;
        self.render_release_picture(picture);
        Ok(())
    }

    /// Destroying a window destroys its pictures. FreePixmap instead removes
    /// a name and retains backing storage until its last picture is released.
    pub(crate) fn render_drop_pictures_of_drawable(&mut self, drawable: crate::XResourceId) {
        let dead: Vec<crate::XResourceId> = self
            .render_pictures
            .iter()
            .filter(|(_, record)| record.drawable == drawable)
            .map(|(id, _)| *id)
            .collect();
        for picture in dead {
            self.render_release_picture(picture);
        }
    }

    /// The picture's clip list translated into destination coordinates,
    /// ready for the store's per-pixel check. None is unrestricted; an empty
    /// region suppresses drawing.
    fn render_translated_clip(record: &XRenderPictureRecord) -> Option<Vec<Rect>> {
        record.clip_rects.as_ref().map(|rects| {
            rects
                .iter()
                .map(|rect| Rect {
                    x: rect.x.saturating_add(i32::from(record.clip_x_origin)),
                    y: rect.y.saturating_add(i32::from(record.clip_y_origin)),
                    width: rect.width,
                    height: rect.height,
                })
                .collect()
        })
    }

    /// The target size and, for a window, its generation -- the same split
    /// `apply_text_draw` makes, because a pixmap mutation ends in the store
    /// while a window mutation must reach the engine.
    fn render_target_geometry(
        &self,
        namespace: NamespaceId,
        record: &XRenderPictureRecord,
    ) -> Option<(Size, Option<u64>)> {
        if record.drawable_is_window {
            let window = self.windows.get(record.drawable)?;
            Some((
                Size {
                    width: window.geometry.width,
                    height: window.geometry.height,
                },
                Some(window.generation),
            ))
        } else {
            let size = if let Some(retained) = self.retained_pixmap_backings.get(&record.drawable) {
                if retained.namespace != namespace {
                    return None;
                }
                retained.pixmap.size
            } else {
                self.pixmap_size(namespace, record.drawable).ok()?
            };
            Some((size, None))
        }
    }

    /// Look a picture up and return its record, without borrowing the map.
    fn render_picture_record(
        &self,
        namespace: NamespaceId,
        picture: crate::XResourceId,
    ) -> Result<XRenderPictureRecord, XRenderPictureError> {
        self.resources
            .lookup(namespace, picture, XResourceKind::Picture)
            .map_err(|_| XRenderPictureError::UnknownPicture)?;
        self.render_pictures
            .get(&picture)
            .cloned()
            .ok_or(XRenderPictureError::UnknownPicture)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_apply_composite(
        &mut self,
        transaction: TransactionId,
        namespace: NamespaceId,
        op: u8,
        source: crate::XResourceId,
        mask: Option<crate::XResourceId>,
        destination: crate::XResourceId,
        source_origin: (i16, i16),
        mask_origin: (i16, i16),
        destination_origin: (i16, i16),
        width: u16,
        height: u16,
    ) -> Result<XAuthorityResponsePacket, XRenderPictureError> {
        let source_record = self.render_picture_record(namespace, source)?;
        let destination_record = self.render_picture_record(namespace, destination)?;
        let mask_record = match mask {
            Some(mask) => Some(self.render_picture_record(namespace, mask)?),
            None => None,
        };
        if width == 0 || height == 0 {
            return Ok(XAuthorityResponsePacket::accepted(transaction));
        }
        let Some((size, window_generation)) =
            self.render_target_geometry(namespace, &destination_record)
        else {
            return Err(XRenderPictureError::Drawable);
        };
        // Sampled before the destination is touched, so a picture composited
        // onto itself reads its original pixels throughout.
        let source_plane = self.render_source_plane(&source_record);
        let mask_plane = mask_record
            .as_ref()
            .map(|record| self.render_source_plane(record));
        let component_alpha = mask_record
            .as_ref()
            .is_some_and(|record| record.component_alpha);
        let rect = Rect {
            x: i32::from(destination_origin.0),
            y: i32::from(destination_origin.1),
            width: i32::from(width),
            height: i32::from(height),
        };
        // A composite may name a destination region larger than the
        // drawable, which is ordinary for a client blitting near an edge.
        // What lands outside is not drawn and is not an error.
        let Some(visible) = intersect_with_extent(rect, size) else {
            return Ok(XAuthorityResponsePacket::accepted(transaction));
        };
        // Clipping moves where the destination walk starts, so the source
        // and mask reads move with it or the edge samples the wrong pixels.
        let clipped_by = (
            visible.x.saturating_sub(rect.x),
            visible.y.saturating_sub(rect.y),
        );
        let rect = visible;
        let clip = Self::render_translated_clip(&destination_record);
        let Some(result) = self.software_buffers.render_composite(
            destination_record.drawable,
            size,
            op,
            &source_plane,
            mask_plane.as_ref(),
            component_alpha,
            (
                i32::from(source_origin.0).saturating_add(clipped_by.0),
                i32::from(source_origin.1).saturating_add(clipped_by.1),
            ),
            (
                i32::from(mask_origin.0).saturating_add(clipped_by.0),
                i32::from(mask_origin.1).saturating_add(clipped_by.1),
            ),
            rect,
            clip.as_deref(),
            destination_record.format,
        ) else {
            return Ok(XAuthorityResponsePacket::rejected(
                transaction,
                XAuthorityRuntimeError::InvalidResource,
            ));
        };
        let Some(generation) = window_generation else {
            return Ok(XAuthorityResponsePacket::accepted(transaction));
        };
        self.pending_raster_command = Some(XAuthorityRasterCommand::Unsupported(
            XRasterUnsupportedKind::RenderOperation,
        ));
        Ok(self.finish_drawing_update(XDrawingUpdate::core_draw(
            transaction,
            namespace,
            destination_record.drawable,
            result.handle(),
            Region::single(rect),
            generation,
            250,
        )))
    }

    pub(crate) fn render_apply_fill_rectangles(
        &mut self,
        transaction: TransactionId,
        namespace: NamespaceId,
        op: u8,
        picture: crate::XResourceId,
        color: [u16; 4],
        rectangles: &[Rect],
    ) -> Result<XAuthorityResponsePacket, XRenderPictureError> {
        self.resources
            .lookup(namespace, picture, XResourceKind::Picture)
            .map_err(|_| XRenderPictureError::UnknownPicture)?;
        let record = self
            .render_pictures
            .get(&picture)
            .cloned()
            .ok_or(XRenderPictureError::UnknownPicture)?;
        if rectangles.is_empty() {
            return Ok(XAuthorityResponsePacket::accepted(transaction));
        }
        let Some((size, window_generation)) = self.render_target_geometry(namespace, &record)
        else {
            return Err(XRenderPictureError::Drawable);
        };
        if nothing_visible(rectangles, size) {
            return Ok(XAuthorityResponsePacket::accepted(transaction));
        }
        // Wire colors are premultiplied, per the protocol; the store works in
        // premultiplied bytes, so the conversion is a narrowing.
        let color = [
            (color[2] >> 8) as u8,
            (color[1] >> 8) as u8,
            (color[0] >> 8) as u8,
            (color[3] >> 8) as u8,
        ];
        let clip = Self::render_translated_clip(&record);
        let Some(result) = self.software_buffers.render_fill(
            record.drawable,
            size,
            op,
            color,
            rectangles,
            clip.as_deref(),
            record.format,
        ) else {
            return Ok(XAuthorityResponsePacket::rejected(
                transaction,
                XAuthorityRuntimeError::InvalidResource,
            ));
        };
        let Some(generation) = window_generation else {
            return Ok(XAuthorityResponsePacket::accepted(transaction));
        };
        let mut damage = Region::empty();
        for rectangle in rectangles {
            damage.push(*rectangle);
        }
        // RENDER results have no journal representation yet, so the surface's
        // density variants fall back to scaling the 1x raster.
        self.pending_raster_command = Some(XAuthorityRasterCommand::Unsupported(
            XRasterUnsupportedKind::RenderOperation,
        ));
        Ok(self.finish_drawing_update(XDrawingUpdate::core_draw(
            transaction,
            namespace,
            record.drawable,
            result.handle(),
            damage,
            generation,
            250,
        )))
    }
}
