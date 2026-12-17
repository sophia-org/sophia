/// Bytes of cursor image this authority will hold at once, across every
/// holder: identifiers, window attributes and anything published. Sixty-four
/// cursors of the largest size RENDER may create here.
pub const X_CURSOR_IMAGE_MAX_TOTAL_BYTES: usize = 64 * 128 * 128 * 4;
/// The share of that total one namespace may hold.
pub const X_CURSOR_IMAGE_MAX_NAMESPACE_BYTES: usize = X_CURSOR_IMAGE_MAX_TOTAL_BYTES / 2;
/// Cursors of every form this authority will hold at once, counted while
/// anything holds them: a freed cursor a window still shows is one.
pub const X_CURSOR_MAX_OBJECTS: usize = 65_536;
/// The share of that count one namespace may hold.
pub const X_CURSOR_MAX_NAMESPACE_OBJECTS: usize = 16_384;

/// What is held, for the authority or for one namespace. Charged when a
/// cursor is made and returned when its last holder here lets go. A copy of
/// the pixels made outside this authority is not charged here.
#[derive(Debug, Default)]
struct XCursorAccount {
    objects: std::sync::atomic::AtomicUsize,
    bytes: std::sync::atomic::AtomicUsize,
}

/// Why a cursor was not made. Nothing was changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum XCursorCreateError {
    Access(XAuthorityRuntimeError),
    /// A count or byte total is spent, or no identity is left to issue.
    OverBudget,
}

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
    /// Pixels a client supplied through RENDER. Shared with whatever is
    /// published, so a publication copies nothing.
    Argb(Arc<XRenderCursorImage>),
    /// A glyph and its mask from the standard cursor font: both fonts were
    /// opened by the name `cursor`, the glyph is even and the mask is the
    /// glyph after it. The number alone would not say this.
    StandardGlyph { source_char: u16 },
    /// A cursor whose appearance was not kept: core bitmaps, and glyphs
    /// from any other font or pairing.
    Unsupported,
    /// RENDER `CreateAnimCursor`: frames shown in turn. Each frame holds its
    /// cursor, so freeing a frame's identifier leaves the animation whole. No
    /// frame is itself animated.
    Animated(Arc<[XAnimCursorFrame]>),
}

/// One frame of an animated cursor and how long it shows.
#[derive(Clone, Debug)]
pub struct XAnimCursorFrame {
    pub cursor: Arc<XCursorObject>,
    pub delay_ms: u32,
}

/// Frames are the same frame when they name the same cursor for the same
/// time; a cursor's identity is never reused.
impl PartialEq for XAnimCursorFrame {
    fn eq(&self, other: &Self) -> bool {
        self.cursor.identity == other.cursor.identity && self.delay_ms == other.delay_ms
    }
}

impl Eq for XAnimCursorFrame {}

/// Why an animated cursor was not made. Nothing was changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum XAnimCursorError {
    IdInUse,
    /// A frame names no cursor this client can reach; carries the id.
    UnknownCursor(u32),
    NoFrames,
    /// A frame is itself animated, which RENDER refuses.
    NestedAnimation,
    OverBudget,
}

/// One cursor, shared by every holder until the last lets go.
#[derive(Debug)]
pub struct XCursorObject {
    identity: XCursorIdentity,
    form: XCursorForm,
    /// XFIXES `SetCursorName`: the atom and the name it stood for when set.
    /// The name is kept because an atom a client interned is forgotten when
    /// the last connection closes, and the cursor can outlive that.
    name: std::sync::Mutex<Option<(crate::XAtom, String)>>,
    accounts: [Arc<XCursorAccount>; 2],
}

impl XCursorObject {
    pub const fn identity(&self) -> XCursorIdentity {
        self.identity
    }

    pub const fn form(&self) -> &XCursorForm {
        &self.form
    }

    /// The cursor whose appearance shows now. An animated cursor shows its
    /// first frame: frames do not advance yet.
    pub fn displayed(&self) -> &Self {
        match &self.form {
            XCursorForm::Animated(frames) => frames.first().map_or(self, |frame| frame.cursor.as_ref()),
            _ => self,
        }
    }

    /// The name XFIXES `SetCursorName` gave this cursor, if any.
    pub fn name(&self) -> Option<(crate::XAtom, String)> {
        self.name.lock().ok().and_then(|name| name.clone())
    }

    pub fn set_name(&self, atom: crate::XAtom, name: String) {
        if let Ok(mut slot) = self.name.lock() {
            *slot = Some((atom, name));
        }
    }

    /// The standard cursor font's name for this glyph, where the pair is one
    /// this authority recognises. A recognised name is a role: it says which
    /// cursor is meant, and not which pixels or colours the font would draw.
    pub fn standard_name(&self) -> Option<&'static str> {
        match self.displayed().form {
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
            XCursorForm::Argb(_) | XCursorForm::Unsupported | XCursorForm::Animated(_) => None,
        }
    }

    fn image_bytes(form: &XCursorForm) -> usize {
        match form {
            XCursorForm::Argb(image) => image.premultiplied_bgra.len(),
            // Each frame is charged as the cursor it is.
            XCursorForm::StandardGlyph { .. } | XCursorForm::Unsupported | XCursorForm::Animated(_) => 0,
        }
    }
}

impl Drop for XCursorObject {
    fn drop(&mut self) {
        for account in &self.accounts {
            account.objects.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
            account.bytes.fetch_sub(Self::image_bytes(&self.form), std::sync::atomic::Ordering::Relaxed);
        }
    }
}

impl XAuthorityRuntime {
    /// Whether one more cursor of this many image bytes is within every
    /// bound, for the authority and for the namespace.
    pub(crate) fn cursor_admits(&self, namespace: NamespaceId, bytes: usize) -> bool {
        let within = |account: &XCursorAccount, objects: usize, total: usize| {
            account.objects.load(std::sync::atomic::Ordering::Relaxed) < objects
                && account.bytes.load(std::sync::atomic::Ordering::Relaxed).saturating_add(bytes) <= total
        };
        within(
            &self.cursor_total,
            X_CURSOR_MAX_OBJECTS,
            X_CURSOR_IMAGE_MAX_TOTAL_BYTES,
        ) && self.cursor_namespaces.get(&namespace).is_none_or(|account| {
            within(
                account,
                X_CURSOR_MAX_NAMESPACE_OBJECTS,
                X_CURSOR_IMAGE_MAX_NAMESPACE_BYTES,
            )
        })
    }

    /// Name a new cursor. Every refusal is decided before anything changes.
    fn insert_cursor(
        &mut self,
        namespace: NamespaceId,
        cursor: crate::XResourceId,
        generation: u64,
        form: XCursorForm,
    ) -> Result<(), XCursorCreateError> {
        let bytes = XCursorObject::image_bytes(&form);
        if !self.cursor_admits(namespace, bytes) {
            return Err(XCursorCreateError::OverBudget);
        }
        let identity = self
            .next_cursor_identity
            .checked_add(1)
            .ok_or(XCursorCreateError::OverBudget)?;
        self.resources
            .insert(cursor, XResourceKind::Cursor, namespace, generation)
            .map_err(|error| XCursorCreateError::Access(error.into()))?;
        self.next_cursor_identity = identity;
        let accounts = [
            Arc::clone(&self.cursor_total),
            Arc::clone(self.cursor_namespaces.entry(namespace).or_default()),
        ];
        for account in &accounts {
            account.objects.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            account.bytes.fetch_add(bytes, std::sync::atomic::Ordering::Relaxed);
        }
        self.cursors.insert(
            cursor,
            Arc::new(XCursorObject {
                identity: XCursorIdentity(identity),
                form,
                name: std::sync::Mutex::new(None),
                accounts,
            }),
        );
        Ok(())
    }

    /// A core bitmap cursor. Its bitmaps are not kept.
    pub fn create_cursor(
        &mut self,
        namespace: NamespaceId,
        cursor: crate::XResourceId,
        generation: u64,
    ) -> Result<(), XCursorCreateError> {
        self.insert_cursor(namespace, cursor, generation, XCursorForm::Unsupported)
    }

    /// A glyph cursor, recognised only as the standard font's own pairing.
    pub fn create_glyph_cursor(
        &mut self,
        namespace: NamespaceId,
        cursor: crate::XResourceId,
        fonts: (crate::XResourceId, Option<crate::XResourceId>),
        chars: (u16, u16),
        generation: u64,
    ) -> Result<(), XCursorCreateError> {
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
    }

    /// RENDER `CreateAnimCursor`, refused in Xorg's order: the identifier,
    /// then each frame, then an empty list, then a frame that is animated.
    pub fn create_anim_cursor(
        &mut self,
        namespace: NamespaceId,
        cursor: crate::XResourceId,
        frames: &[(crate::XResourceId, u32)],
        generation: u64,
    ) -> Result<(), XAnimCursorError> {
        if self.resource_id_in_use(cursor) {
            return Err(XAnimCursorError::IdInUse);
        }
        let frames = frames
            .iter()
            .map(|&(frame, delay_ms)| {
                self.cursor_object(namespace, frame)
                    .map(|object| XAnimCursorFrame {
                        cursor: Arc::clone(object),
                        delay_ms,
                    })
                    .ok_or(XAnimCursorError::UnknownCursor(
                        u32::try_from(frame.local.raw()).unwrap_or(0),
                    ))
            })
            .collect::<Result<Vec<_>, _>>()?;
        if frames.is_empty() {
            return Err(XAnimCursorError::NoFrames);
        }
        if frames
            .iter()
            .any(|frame| matches!(frame.cursor.form, XCursorForm::Animated(_)))
        {
            return Err(XAnimCursorError::NestedAnimation);
        }
        self.insert_cursor(namespace, cursor, generation, XCursorForm::Animated(frames.into()))
            .map_err(|error| match error {
                XCursorCreateError::Access(_) => XAnimCursorError::IdInUse,
                XCursorCreateError::OverBudget => XAnimCursorError::OverBudget,
            })
    }

    /// Forget a namespace's account once nothing of it is held.
    fn prune_cursor_namespace(&mut self, namespace: NamespaceId) {
        if self
            .cursor_namespaces
            .get(&namespace)
            .is_some_and(|account| account.objects.load(std::sync::atomic::Ordering::Relaxed) == 0)
        {
            self.cursor_namespaces.remove(&namespace);
        }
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
        self.prune_cursor_namespace(namespace);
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
        self.cursor_total.bytes.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// How many namespaces have an account: only those holding a cursor.
    pub fn cursor_namespace_accounts(&self) -> usize {
        self.cursor_namespaces.len()
    }

    /// Cursors and image bytes held for one namespace, by every holder.
    pub fn cursor_usage(&self, namespace: NamespaceId) -> (usize, usize) {
        self.cursor_namespaces
            .get(&namespace)
            .map_or((0, 0), |account| {
                (account.objects.load(std::sync::atomic::Ordering::Relaxed), account.bytes.load(std::sync::atomic::Ordering::Relaxed))
            })
    }
}
