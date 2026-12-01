/// Bytes of cursor image this authority will hold at once, across every
/// holder: identifiers, window attributes and anything published. Sixty-four
/// cursors of the largest size RENDER may create here.
pub const X_CURSOR_IMAGE_MAX_TOTAL_BYTES: usize = 64 * 128 * 128 * 4;

/// A cursor's identity for as long as anything shows it.
///
/// Issued here and never reused. An X identifier is not this: `FreeCursor`
/// ends the identifier and a later cursor may take the same number while a
/// window still shows the old one.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct XCursorIdentity(u64);

impl XCursorIdentity {
    pub const fn raw(self) -> u64 {
        self.0
    }
}

/// What a cursor looks like, as far as this authority kept it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum XCursorForm {
    /// Pixels a client supplied through RENDER.
    Argb(XRenderCursorImage),
    /// A glyph and its mask from the standard cursor font: both fonts were
    /// opened by the name `cursor`, the glyph is even and the mask is the
    /// glyph after it. The number alone would not say this.
    StandardGlyph { source_char: u16 },
    /// A cursor whose appearance was not kept: core bitmaps, and glyphs
    /// from any other font or pairing.
    Unsupported,
}

/// One cursor, shared by every holder until the last lets go.
#[derive(Debug)]
pub struct XCursorObject {
    identity: XCursorIdentity,
    form: XCursorForm,
    held_bytes: Arc<std::sync::atomic::AtomicUsize>,
}

impl XCursorObject {
    pub const fn identity(&self) -> XCursorIdentity {
        self.identity
    }

    pub const fn form(&self) -> &XCursorForm {
        &self.form
    }

    /// The standard cursor font's name for this glyph, where the pair is one
    /// this authority recognises. A recognised name is a role: it says which
    /// cursor is meant, and not which pixels or colours the font would draw.
    pub const fn standard_name(&self) -> Option<&'static str> {
        match self.form {
            XCursorForm::StandardGlyph { source_char } => match source_char {
                34 => Some("crosshair"),
                52 => Some("fleur"),
                60 => Some("hand2"),
                68 => Some("left_ptr"),
                108 => Some("sb_h_double_arrow"),
                116 => Some("sb_v_double_arrow"),
                150 => Some("watch"),
                152 => Some("xterm"),
                _ => None,
            },
            XCursorForm::Argb(_) | XCursorForm::Unsupported => None,
        }
    }

    fn image_bytes(form: &XCursorForm) -> usize {
        match form {
            XCursorForm::Argb(image) => image.premultiplied_bgra.len(),
            XCursorForm::StandardGlyph { .. } | XCursorForm::Unsupported => 0,
        }
    }
}

impl Drop for XCursorObject {
    fn drop(&mut self) {
        self.held_bytes.fetch_sub(
            Self::image_bytes(&self.form),
            std::sync::atomic::Ordering::Relaxed,
        );
    }
}

impl XAuthorityRuntime {
    /// Name a new cursor. Refused with `None` when its image would take the
    /// authority past its total, counting cursors that are freed and still
    /// shown.
    fn insert_cursor(
        &mut self,
        namespace: NamespaceId,
        cursor: crate::XResourceId,
        generation: u64,
        form: XCursorForm,
    ) -> Result<Option<()>, XAuthorityRuntimeError> {
        let bytes = XCursorObject::image_bytes(&form);
        let held = self
            .cursor_image_bytes
            .load(std::sync::atomic::Ordering::Relaxed);
        if held.saturating_add(bytes) > X_CURSOR_IMAGE_MAX_TOTAL_BYTES {
            return Ok(None);
        }
        self.resources
            .insert(cursor, XResourceKind::Cursor, namespace, generation)?;
        self.cursor_image_bytes
            .fetch_add(bytes, std::sync::atomic::Ordering::Relaxed);
        self.next_cursor_identity = self.next_cursor_identity.saturating_add(1);
        self.cursors.insert(
            cursor,
            Arc::new(XCursorObject {
                identity: XCursorIdentity(self.next_cursor_identity),
                form,
                held_bytes: Arc::clone(&self.cursor_image_bytes),
            }),
        );
        Ok(Some(()))
    }

    /// A core bitmap cursor. Its bitmaps are not kept.
    pub fn create_cursor(
        &mut self,
        namespace: NamespaceId,
        cursor: crate::XResourceId,
        generation: u64,
    ) -> Result<(), XAuthorityRuntimeError> {
        self.insert_cursor(namespace, cursor, generation, XCursorForm::Unsupported)
            .map(|_| ())
    }

    /// A glyph cursor, recognised only as the standard font's own pairing.
    pub fn create_glyph_cursor(
        &mut self,
        namespace: NamespaceId,
        cursor: crate::XResourceId,
        fonts: (crate::XResourceId, Option<crate::XResourceId>),
        chars: (u16, u16),
        generation: u64,
    ) -> Result<(), XAuthorityRuntimeError> {
        let standard = |font: crate::XResourceId| {
            self.fonts
                .get(&font)
                .is_some_and(|record| record.standard_cursor)
        };
        let (source_char, mask_char) = chars;
        let paired = source_char % 2 == 0 && source_char.checked_add(1) == Some(mask_char);
        let form = if paired && standard(fonts.0) && fonts.1.is_some_and(standard) {
            XCursorForm::StandardGlyph { source_char }
        } else {
            XCursorForm::Unsupported
        };
        self.insert_cursor(namespace, cursor, generation, form)
            .map(|_| ())
    }

    /// End a cursor's identifier.
    ///
    /// Only the identifier: a window that shows this cursor keeps showing it
    /// until its own attribute changes or the window goes, and the number is
    /// free to name something else meanwhile.
    pub fn free_cursor(
        &mut self,
        namespace: NamespaceId,
        cursor: crate::XResourceId,
    ) -> Result<(), XAuthorityRuntimeError> {
        self.resources
            .lookup(namespace, cursor, XResourceKind::Cursor)?;
        self.resources.remove(cursor);
        self.cursors.remove(&cursor);
        Ok(())
    }

    pub fn validate_cursor_access(
        &self,
        namespace: NamespaceId,
        cursor: crate::XResourceId,
    ) -> Result<(), XAuthorityRuntimeError> {
        self.resources
            .lookup(namespace, cursor, XResourceKind::Cursor)
            .map(|_| ())
            .map_err(Into::into)
    }

    /// The cursor an identifier names now, if this namespace can reach it.
    pub fn cursor_object(
        &self,
        namespace: NamespaceId,
        cursor: crate::XResourceId,
    ) -> Option<&Arc<XCursorObject>> {
        self.validate_cursor_access(namespace, cursor).ok()?;
        self.cursors.get(&cursor)
    }

    /// Bytes of cursor image held by every holder.
    pub fn cursor_image_bytes(&self) -> usize {
        self.cursor_image_bytes
            .load(std::sync::atomic::Ordering::Relaxed)
    }
}
