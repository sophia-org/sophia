/// What a ReparentWindow did (t184), for the dispatcher to report.
#[derive(Clone, Debug)]
pub struct XWindowReparent {
    pub old_parent: crate::XResourceId,
    pub was_mapped: bool,
    pub override_redirect: bool,
    /// The surfaces the Engine applies, in the order the protocol performs
    /// the steps: the unmap, the placement, the remap.
    pub surfaces: Vec<AuthoritySurface>,
}

impl XAuthorityRuntime {
     pub fn resource_count(&self) -> usize {
         self.resources.len()
     }

     /// Where a window's origin sits in root coordinates.
     pub fn window_root_position(&self, window: crate::XResourceId) -> Option<(i32, i32)> {
         self.windows.root_position(window).ok()
     }

     pub fn resource_id_in_use(&self, resource: crate::XResourceId) -> bool {
         matches!(
             u32::try_from(resource.local.raw()),
             Ok(crate::X_SETUP_DEFAULT_ROOT | crate::X_SETUP_DEFAULT_COLORMAP)
         ) || self.resources.get(resource).is_some()
             || self.graphics_contexts.contains(resource)
             // GLX contexts and drawables are ids a client chose too. Creating one
             // already refuses a collision with the tables above; omitting them here
             // let the reverse happen, so a pixmap could shadow a live pbuffer.
             || self.glx_contexts.contains_key(&resource)
             || self.glx_drawables.contains_key(&resource)
     }
 
     pub fn window_count(&self) -> usize {
         self.windows.len()
     }
 
     pub fn shm_segment_count(&self) -> usize {
         self.shm_segments.len()
     }
 
     pub fn attach_shm_segment(
         &mut self,
         namespace: NamespaceId,
         segment: crate::XResourceId,
         shmid: u32,
         read_only: bool,
         generation: u64,
     ) -> Result<(), XAuthorityRuntimeError> {
         // Attach is the client's fallback boundary. Do not acknowledge an
         // inaccessible OS segment and defer its failure until the first draw.
         let mapping = self.shm_mappings.get(&shmid).and_then(Weak::upgrade)
             .map(Ok)
             .unwrap_or_else(|| sophia_sysv_shm::ClientMapping::attach_sysv(shmid)
                 .map(Arc::new)
                 .map_err(|_| XAuthorityRuntimeError::InvalidResource))?;
         self.shm_segments
             .attach(
                 namespace,
                 segment,
                 crate::XShmBacking::Sysv(shmid),
                 read_only,
                 generation,
             )
             .map_err(XAuthorityRuntimeError::from)?;
         // The runtime permits replacing a record. Its old mapping cannot
         // answer requests for the new backing, even with the same XID.
         self.shm_mappings.insert(shmid, Arc::downgrade(&mapping));
         self.shm_segment_mappings.insert(segment, mapping);
         self.shm_mappings.retain(|_, mapping| mapping.strong_count() != 0);
         Ok(())
     }

     /// Records a segment the client named with a descriptor.
     ///
     /// The mapping is already made -- validating the descriptor is the
     /// caller's business, because only it knows whether the descriptor came
     /// from the client or from us.
     pub fn attach_shm_descriptor_segment(
         &mut self,
         namespace: NamespaceId,
         segment: crate::XResourceId,
         mapping: std::sync::Arc<sophia_sysv_shm::ClientMapping>,
         read_only: bool,
         generation: u64,
     ) -> Result<(), XAuthorityRuntimeError> {
         self.shm_segments
             .attach(
                 namespace,
                 segment,
                 crate::XShmBacking::Descriptor,
                 read_only,
                 generation,
             )
             .map_err(XAuthorityRuntimeError::from)?;
         self.shm_segment_mappings.insert(segment, mapping);
         self.shm_mappings.retain(|_, mapping| mapping.strong_count() != 0);
         Ok(())
     }

     /// Allocates a segment the server owns, for `CreateSegment`.
     ///
     /// The descriptor is kept until the socket layer takes it for the reply,
     /// because only that layer can put one on the wire.
     pub fn create_shm_descriptor_segment(
         &mut self,
         namespace: NamespaceId,
         segment: crate::XResourceId,
         size: u32,
         read_only: bool,
         generation: u64,
     ) -> Result<(), XAuthorityRuntimeError> {
         let len = usize::try_from(size).map_err(|_| XAuthorityRuntimeError::InvalidResource)?;
         let (mapping, descriptor) = sophia_sysv_shm::DescriptorMapping::create_sealed(len)
             .map_err(|_| XAuthorityRuntimeError::InvalidResource)?;
         self.attach_shm_descriptor_segment(
             namespace,
             segment,
             std::sync::Arc::new(sophia_sysv_shm::ClientMapping::Descriptor(mapping)),
             read_only,
             generation,
         )?;
         self.shm_reply_descriptors.insert(segment, descriptor);
         Ok(())
     }

     /// Takes the descriptor a `CreateSegment` reply owes the client.
     pub fn take_shm_reply_descriptor(
         &mut self,
         segment: crate::XResourceId,
     ) -> Option<std::os::fd::OwnedFd> {
         self.shm_reply_descriptors.remove(&segment)
     }

     /// The mapping behind a segment, whichever way it was named.
     ///
     /// This is what lets the image paths stop knowing about SysV ids: a
     /// segment answers with memory, not with the name it was given.
     pub fn shm_segment_mapping(
         &mut self,
         namespace: NamespaceId,
         segment: crate::XResourceId,
     ) -> Result<std::sync::Arc<sophia_sysv_shm::ClientMapping>, XAuthorityRuntimeError> {
         let record = self.shm_segments.lookup(namespace, segment)?;
         if let Some(mapping) = self.shm_segment_mappings.get(&segment) {
             return Ok(Arc::clone(mapping));
         }
         let mapping = match record.backing {
             crate::XShmBacking::Descriptor => return Err(XAuthorityRuntimeError::UnknownResource),
             crate::XShmBacking::Sysv(shmid) => {
                 if let Some(mapping) = self.shm_mappings.get(&shmid).and_then(Weak::upgrade) {
                     mapping
                 } else {
                     let mapping = sophia_sysv_shm::ClientMapping::attach_sysv(shmid)
                         .map(Arc::new)
                         .map_err(|_| XAuthorityRuntimeError::InvalidResource)?;
                     self.shm_mappings.insert(shmid, Arc::downgrade(&mapping));
                     mapping
                 }
             }
         };
         // Requests borrow the mapping; the attachment owns it between them.
         self.shm_segment_mappings.insert(segment, Arc::clone(&mapping));
         Ok(mapping)
     }
 
     pub fn detach_shm_segment(
         &mut self,
         namespace: NamespaceId,
         segment: crate::XResourceId,
     ) -> Result<(), XAuthorityRuntimeError> {
         self.shm_segments.detach(namespace, segment)?;
         // Dropping the mapping is what unmaps it. A pixmap still bound to the
         // same memory holds its own reference, so this detaches the segment
         // without pulling the memory out from under it.
         self.shm_segment_mappings.remove(&segment);
         self.shm_mappings.retain(|_, mapping| mapping.strong_count() != 0);
         Ok(())
     }
 
     pub fn validate_shm_segment_access(
         &self,
         namespace: NamespaceId,
         segment: crate::XResourceId,
     ) -> Result<(), XAuthorityRuntimeError> {
         self.shm_segments
             .lookup(namespace, segment)
             .map(|_| ())
             .map_err(Into::into)
     }
 
     /// Whether a segment refuses writes, which `GetImage` has to ask before
     /// it reads pixels into one.
     pub fn shm_segment_is_read_only(
         &self,
         namespace: NamespaceId,
         segment: crate::XResourceId,
     ) -> Result<bool, XAuthorityRuntimeError> {
         self.shm_segments
             .lookup(namespace, segment)
             .map(|record| record.read_only)
             .map_err(Into::into)
     }
 
     /// The surface a window is presented through, if it is one this
     /// namespace may see.
     ///
     /// `None` for the root, which is no client's window and has no surface:
     /// it is the output, not something presented on it. A caller that needs
     /// to inject at the bare root asks for that explicitly rather than
     /// getting a surface that does not exist.
     pub(crate) fn window_surface(
         &self,
         namespace: NamespaceId,
         window: crate::XResourceId,
     ) -> Option<sophia_protocol::SurfaceId> {
         self.resources
             .lookup(namespace, window, XResourceKind::Window)
             .ok()?;
         self.windows.get(window).map(|record| record.surface)
     }

     pub fn validate_window_access(
         &self,
         namespace: NamespaceId,
         window: crate::XResourceId,
     ) -> Result<(), XAuthorityRuntimeError> {
         // The window `_NET_SUPPORTING_WM_CHECK` names is authority-owned.
         // A client must be able to read its properties to
         // confirm a manager is live, and must never be able to hold or destroy
         // it, so it answers here rather than from the client resource table.
         if window.local.raw() == u64::from(crate::X_SETUP_WM_CHECK_WINDOW) {
             return Ok(());
         }
         self.resources
             .lookup(namespace, window, XResourceKind::Window)
             .map(|_| ())
             .map_err(Into::into)
     }
 
     pub fn window_geometry(
         &self,
         namespace: NamespaceId,
         window: crate::XResourceId,
     ) -> Result<Rect, XAuthorityRuntimeError> {
         self.resources
             .lookup(namespace, window, XResourceKind::Window)?;
         self.windows
             .get(window)
             .map(|record| record.geometry)
             .ok_or(XAuthorityRuntimeError::UnknownResource)
     }

     pub fn window_override_redirect(
         &self,
         namespace: NamespaceId,
         window: crate::XResourceId,
     ) -> Result<bool, XAuthorityRuntimeError> {
         self.resources
             .lookup(namespace, window, XResourceKind::Window)?;
         self.windows
             .get(window)
             .map(|record| record.override_redirect)
             .ok_or(XAuthorityRuntimeError::UnknownResource)
     }

     pub fn set_window_override_redirect(
         &mut self,
         namespace: NamespaceId,
         window: crate::XResourceId,
         override_redirect: bool,
     ) -> Result<AuthoritySurface, XAuthorityRuntimeError> {
         self.resources
             .lookup(namespace, window, XResourceKind::Window)?;
         self.windows
             .set_override_redirect(window, override_redirect)
             .map_err(Into::into)
     }

     pub fn set_window_constraints(
         &mut self,
         namespace: NamespaceId,
         window: crate::XResourceId,
         constraints: sophia_protocol::SurfaceConstraints,
     ) -> Result<AuthoritySurface, XAuthorityRuntimeError> {
         self.resources
             .lookup(namespace, window, XResourceKind::Window)?;
         self.windows
             .set_constraints(window, constraints)
             .map_err(Into::into)
     }

    pub fn set_window_transient_for(
        &mut self,
        namespace: NamespaceId,
        window: crate::XResourceId,
        owner: Option<crate::XResourceId>,
    ) -> Result<AuthoritySurface, XAuthorityRuntimeError> {
        self.resources
            .lookup(namespace, window, XResourceKind::Window)?;
        let transient_for = owner.is_some();
        let owner_surface = owner.and_then(|owner| {
            self.resources
                .lookup(namespace, owner, XResourceKind::Window)
                .ok()?;
            let (root, _, _) = self.windows.presentation_root_and_offset(owner).ok()?;
            self.windows.get(root).map(|record| record.surface)
        });
        self.windows
            .set_transient_for(window, transient_for, owner_surface)
            .map_err(Into::into)
    }

    pub fn set_window_type_facts(
        &mut self,
        namespace: NamespaceId,
        window: crate::XResourceId,
        facts: crate::XWindowTypeFacts,
    ) -> Result<AuthoritySurface, XAuthorityRuntimeError> {
        self.resources
            .lookup(namespace, window, XResourceKind::Window)?;
        self.windows
            .set_window_type_facts(window, facts)
            .map_err(Into::into)
    }

    pub fn set_window_parent(
         &mut self,
         namespace: NamespaceId,
         window: crate::XResourceId,
         parent: crate::XResourceId,
     ) -> Result<(), XAuthorityRuntimeError> {
         self.resources
             .lookup(namespace, window, XResourceKind::Window)?;
         if parent.local.raw() != u64::from(crate::X_SETUP_DEFAULT_ROOT) {
             self.resources
                 .lookup(namespace, parent, XResourceKind::Window)?;
         }
        self.change_pointer_anchor_geometry(namespace, |runtime| {
            runtime.windows.set_parent(window, parent).map_err(Into::into)
        })?;
        // A new parent that is not viewable takes a whole subtree with it,
        // without anything in it being unmapped.
        self.revert_focus_if_unviewable(namespace);
        Ok(())
    }

    /// ReparentWindow as the protocol orders it (t184): a mapped window is
    /// unmapped first, given its new parent and position, and mapped again.
    /// The outcome names what the dispatcher reports and the surfaces the
    /// Engine applies, in that order.
    pub fn reparent_window(
        &mut self,
        namespace: NamespaceId,
        window: crate::XResourceId,
        parent: crate::XResourceId,
        x: i16,
        y: i16,
        generation: u64,
    ) -> Result<XWindowReparent, XAuthorityRuntimeError> {
        self.resources
            .lookup(namespace, window, XResourceKind::Window)?;
        let old_parent = self
            .windows
            .get(window)
            .ok_or(XAuthorityRuntimeError::UnknownResource)?
            .parent;
        let was_mapped = !matches!(
            self.window_map_state(namespace, window)?,
            crate::XMapState::Unmapped
        );
        let mut surfaces = Vec::new();
        if was_mapped && let Some(surface) = self.unmap_window(namespace, window)? {
            surfaces.push(surface);
        }
        self.set_window_parent(namespace, window, parent)?;
        surfaces.push(self.configure_window_geometry_observed(
            namespace,
            window,
            XWindowGeometryUpdate {
                x: Some(x),
                y: Some(y),
                generation,
                ..XWindowGeometryUpdate::default()
            },
        )?);
        if was_mapped {
            let record_generation = self.windows.get(window).map_or(0, |record| record.generation);
            if let Some(surface) = self.windows.apply(XWindowLifecycleEvent::Mapped {
                id: window,
                generation: record_generation,
            })? {
                surfaces.push(surface);
            }
        }
        Ok(XWindowReparent {
            old_parent,
            was_mapped,
            override_redirect: self.window_override_redirect(namespace, window).unwrap_or(false),
            surfaces,
        })
    }

    pub fn restack_window(
        &mut self,
        namespace: NamespaceId,
        window: crate::XResourceId,
        sibling: Option<crate::XResourceId>,
        stack_mode: Option<u8>,
    ) -> Result<AuthoritySurface, XAuthorityRuntimeError> {
        self.resources
            .lookup(namespace, window, XResourceKind::Window)?;
        if let Some(sibling) = sibling {
            self.resources
                .lookup(namespace, sibling, XResourceKind::Window)?;
        }
        self.windows
            .restack(window, sibling, stack_mode)
            .map_err(Into::into)
    }

    pub fn window_presentation_root_and_offset(
        &self,
        namespace: NamespaceId,
        window: crate::XResourceId,
    ) -> Result<(crate::XResourceId, sophia_protocol::SurfaceId, i32, i32), XAuthorityRuntimeError>
    {
        self.resources
            .lookup(namespace, window, XResourceKind::Window)?;
        let (root, x, y) = self.windows.presentation_root_and_offset(window)?;
        let record = self
            .windows
            .get(root)
            .ok_or(XAuthorityRuntimeError::UnknownResource)?;
        Ok((root, record.surface, x, y))
    }

    pub(crate) fn window_absolute_position(
        &self,
        namespace: NamespaceId,
        window: crate::XResourceId,
    ) -> Result<(i32, i32), XAuthorityRuntimeError> {
        self.resources
            .lookup(namespace, window, XResourceKind::Window)?;
        let (root, offset_x, offset_y) = self.windows.presentation_root_and_offset(window)?;
        let root_geometry = self
            .windows
            .get(root)
            .map(|record| record.interior_geometry())
            .ok_or(XAuthorityRuntimeError::UnknownResource)?;
        Ok((
            root_geometry.x.saturating_add(offset_x),
            root_geometry.y.saturating_add(offset_y),
        ))
    }

     pub fn window_parent_and_children(
         &self,
         namespace: NamespaceId,
         window: crate::XResourceId,
     ) -> Result<(crate::XResourceId, Vec<crate::XResourceId>), XAuthorityRuntimeError> {
         if window.local.raw() == u64::from(crate::X_SETUP_DEFAULT_ROOT) {
             return Ok((
                 crate::XResourceId::NONE,
                 // QueryTree lists children bottom to top in stacking order,
                 // which a CirculateWindow or a restack makes differ from
                 // the order they were created in.
                 self.windows.direct_children_bottom_to_top(namespace, window),
             ));
         }
         self.resources
             .lookup(namespace, window, XResourceKind::Window)?;
         let parent = self
             .windows
             .get(window)
             .ok_or(XAuthorityRuntimeError::UnknownResource)?
             .parent;
         Ok((
             parent,
             self.windows.direct_children_bottom_to_top(namespace, window),
         ))
     }
 
     pub fn set_window_visual(
         &mut self,
         window: crate::XResourceId,
         depth: u8,
         visual: u32,
         colormap: crate::XResourceId,
     ) {
         self.window_visuals
             .insert(window, (depth, visual, colormap));
     }
 
     pub fn window_visual(&self, window: crate::XResourceId) -> (u8, u32, crate::XResourceId) {
         self.window_visuals.get(&window).copied().unwrap_or((
             24,
             crate::X_SETUP_DEFAULT_VISUAL,
             crate::XResourceId::new(u64::from(crate::X_SETUP_DEFAULT_COLORMAP), 1),
         ))
     }

     /// Record whether a window was created InputOnly.
     pub fn set_window_input_only(&mut self, window: crate::XResourceId, input_only: bool) {
         if input_only {
             self.input_only_windows.insert(window);
         } else {
             self.input_only_windows.remove(&window);
         }
     }

     /// Whether a window was created InputOnly: it has no pixels, so it can
     /// be neither drawn into nor read back, and no context can match it.
     pub fn window_is_input_only(&self, window: crate::XResourceId) -> bool {
         self.input_only_windows.contains(&window)
     }

     /// The client that took a selection, once its SetSelectionOwner stood.
     pub fn note_selection_requester(&mut self, namespace: NamespaceId, selection: crate::XAtom, requester: u64) {
         self.selections.set_requester(selection, Some(namespace), requester);
     }

     /// End every ownership a departing client took, whichever window it
     /// named; the socket layer routes the SelectionClear these owe.
     pub fn retire_selections_requested_by(&mut self, requester: u64) -> Vec<crate::XSelectionOwnerUpdate> {
         self.selections.clear_requester_ownerships(
             requester,
             &self.windows,
             crate::XSelectionChangeKind::SelectionClientClosed,
         )
     }

     /// Record the border width a window was created or configured with.
     /// Borders reserve space without painting pixels. Keep the pointer's
     /// root position stationary when changing its surface's inside origin.
     pub fn set_window_border_width(&mut self, window: crate::XResourceId, border_width: u16) {
         if let Some(namespace) = self.windows.get(window).map(|record| record.namespace) {
             let _ = self.change_pointer_anchor_geometry(namespace, |runtime| {
                 runtime.windows.set_border_width(window, border_width);
                 Ok(())
             });
         }
     }

     pub fn window_border_width(&self, window: crate::XResourceId) -> u16 {
         self.windows.get(window).map_or(0, |record| record.border_width)
     }

     pub fn window_map_state(
         &self,
         namespace: NamespaceId,
         window: crate::XResourceId,
     ) -> Result<crate::XMapState, XAuthorityRuntimeError> {
         self.resources
             .lookup(namespace, window, XResourceKind::Window)?;
         self.windows
             .get(window)
             .map(|record| record.map_state)
             .ok_or(XAuthorityRuntimeError::UnknownResource)
     }

     pub fn window_policy_map_pending(
         &self,
         namespace: NamespaceId,
         window: crate::XResourceId,
     ) -> Result<bool, XAuthorityRuntimeError> {
         self.resources
             .lookup(namespace, window, XResourceKind::Window)?;
         self.windows
             .get(window)
             .map(|record| record.policy_map_pending)
             .ok_or(XAuthorityRuntimeError::UnknownResource)
     }

     /// Whether an X client may directly mutate this window's geometry.
     /// Once a policy-managed toplevel is mapped, geometry belongs to the
     /// Engine/WM control path; children and override-redirect windows retain
     /// normal client geometry authority.
     pub fn client_controls_window_geometry(
         &self,
         namespace: NamespaceId,
         window: crate::XResourceId,
     ) -> Result<bool, XAuthorityRuntimeError> {
         self.resources
             .lookup(namespace, window, XResourceKind::Window)?;
         let record = self
             .windows
             .get(window)
             .ok_or(XAuthorityRuntimeError::UnknownResource)?;
         // A viewable, policy-managed toplevel is placed by the policy, and
         // its own request is answered with the placement kept, unless this
         // host has no policy at all and lets clients place themselves (t189).
         Ok(self.client_places_toplevels
             || record.map_state != crate::XMapState::Viewable
             || record.presentation_role()
                 != sophia_protocol::SurfacePresentationRole::PolicyManaged)
     }
 
     pub fn configure_window_geometry(
         &mut self,
         namespace: NamespaceId,
         window: crate::XResourceId,
         update: XWindowGeometryUpdate,
     ) -> Result<(), XAuthorityRuntimeError> {
         self.configure_window_geometry_observed(namespace, window, update)
             .map(drop)
     }

     pub(crate) fn configure_window_geometry_observed(
         &mut self,
         namespace: NamespaceId,
         window: crate::XResourceId,
         update: XWindowGeometryUpdate,
     ) -> Result<AuthoritySurface, XAuthorityRuntimeError> {
         self.resources
             .lookup(namespace, window, XResourceKind::Window)?;
         self.change_pointer_anchor_geometry(namespace, |runtime| runtime.windows.apply(XWindowLifecycleEvent::Configured {
             id: window,
             x: update.x,
             y: update.y,
             width: update.width,
             height: update.height,
             generation: update.generation,
         })?
         .ok_or(XAuthorityRuntimeError::UnknownResource))
     }
 
     /// Ends an X11 window's lifetime and returns the Sophia surface that the
     /// Engine must remove from its committed snapshot.
     /// Destroy a window and everything below it, descendants first.
     ///
     /// The protocol destroys the whole subtree, and a subtree outliving its
     /// parent is both a lifecycle defect and the reason no descendant
     /// notification could be emitted: nothing was being destroyed to report.
     /// Returned in destruction order so the caller's notifications follow it.
     pub fn destroy_window_subtree(
         &mut self,
         namespace: NamespaceId,
         window: crate::XResourceId,
     ) -> Result<Vec<XDestroyedWindow>, XAuthorityRuntimeError> {
         // The root is a valid window with no parent, so destroying it is a
         // request that succeeds and destroys nothing. Refusing it would be a
         // Window error for a window that plainly exists, and would tell the
         // client its own windows had gone down with it.
         if window.local.raw() == u64::from(crate::X_SETUP_DEFAULT_ROOT) {
             return Ok(Vec::new());
         }
         // Resolve the whole subtree before destroying any of it. Walking and
         // destroying together would read a tree the destruction is mutating.
         let mut order = Vec::new();
         let mut pending = vec![window];
         while let Some(next) = pending.pop() {
             order.push(next);
             pending.extend(self.windows.direct_children(namespace, next));
         }
         self.revert_focus_before_destruction(namespace, &[window]);
         // Deepest first: a parent is destroyed only after its children.
         order.reverse();

         let mut destroyed = Vec::with_capacity(order.len());
         for id in order {
             // Read the map state before destroying: X11 unmaps a mapped
             // window as part of destroying it, and the caller owes its
             // watchers that unmap. Afterwards there is nothing left to ask.
             let was_mapped = self
                 .window_map_state(namespace, id)
                 .is_ok_and(|state| state != crate::XMapState::Unmapped);
             destroyed.push(XDestroyedWindow {
                 window: id,
                 surface: self.destroy_window(namespace, id)?,
                 was_mapped,
                 is_subtree_root: id == window,
             });
         }
         Ok(destroyed)
     }

     pub fn destroy_window(
         &mut self,
         namespace: NamespaceId,
         window: crate::XResourceId,
     ) -> Result<sophia_protocol::SurfaceId, XAuthorityRuntimeError> {
         // Validate before publication invalidation; an invalid request has no
         // native effect. Every subtree/teardown destruction reaches this source.
         self.resources.lookup(namespace, window, XResourceKind::Window)?;
         #[cfg(unix)]
         if let Some(source) = self.private_focus_source.clone() {
             return source.destroy_window(self, namespace, window);
         }
         self.destroy_window_effect(namespace, window)
     }

     #[cfg(unix)]
     pub(crate) fn destroy_window_private_effect(
         &mut self,
         namespace: NamespaceId,
         window: crate::XResourceId,
         _permit: &crate::x11_socket::XPrivateWindowDestructionPermit,
     ) -> Result<sophia_protocol::SurfaceId, XAuthorityRuntimeError> {
         self.destroy_window_effect(namespace, window)
     }

     fn destroy_window_effect(
         &mut self,
         namespace: NamespaceId,
         window: crate::XResourceId,
     ) -> Result<sophia_protocol::SurfaceId, XAuthorityRuntimeError> {
         self.resources
             .lookup(namespace, window, XResourceKind::Window)?;
         let surface = self
             .windows
             .get(window)
             .ok_or(XAuthorityRuntimeError::UnknownResource)?
             .surface;
         let cleared = self.selections.clear_window_owner(
             window,
             &self.windows,
             crate::XSelectionChangeKind::SelectionWindowDestroyed,
         );
         self.retired_selection_ownerships.extend(cleared);
         self.retire_clipboard_recipient_window(namespace, window);
         self.cancel_window_prepared_presents(window);
         self.retire_pixmap_export_drawable(window);
         self.windows
             .apply(XWindowLifecycleEvent::Destroyed { id: window })?;
         self.resources.remove(window);
         self.xdnd_retire_ineligible();
         self.window_allocation.hints.remove(&surface);
         self.window_allocation.preferences.remove(&surface);
         self.input_authority_mut().forget_query_window(namespace, window);
         self.software_buffers.remove(window);
         self.retire_window_frame(window);
         self.raster_store.remove(window);
         self.render_drop_pictures_of_drawable(window);
         self.forget_window_shapes(window);
         self.window_backgrounds.remove(&window);
         self.window_visuals.remove(&window);
         self.window_gravities.remove(&window);
         self.window_bit_gravities.remove(&window);
         self.release_window_cursor(namespace, window);
         self.input_only_windows.remove(&window);
         self.glx_drawables.retain(|_, record| match record.backing {
             XGlxDrawableBacking::Window(underlying) => underlying != window,
             // Neither borrows a window, so neither is disturbed by one going.
             XGlxDrawableBacking::Pbuffer(_) | XGlxDrawableBacking::Pixmap { .. } => true,
         });
         // Gone rather than merely unviewable, so the focus cannot stay. Only
         // the private path and a window destroyed by itself still have it
         // here; a subtree and a leaving client moved it before.
         if self.input_focus(namespace).0 == window {
             self.revert_focus_if_unviewable(namespace);
         }
         Ok(surface)
     }
 
     /// Reclaims every supported resource created from a disconnected client's
     /// XID range. Existing-resource references are intentionally not used as
     /// ownership evidence: classic shared-X clients may refer to one another's
     /// resources, while allocation is constrained by the setup range.
     pub fn release_client_resource_range(
         &mut self,
         namespace: NamespaceId,
         range: crate::XWireClientResourceRange,
     ) -> Result<XAuthorityClientResourceRelease, XAuthorityRuntimeError> {
         self.release_client_resource_range_with_save_set(namespace, range, &[])
     }

     /// The save-set walks before the destroy loop: a saved window lives
     /// inside the departing client's subtree, which that loop destroys
     /// whole. Each saved window still alive and outside the range is given
     /// to its nearest ancestor outside the range (the root when none) and
     /// re-mapped if it was mapped, as the protocol has a departing window
     /// manager's clients survive it.
     pub fn release_client_resource_range_with_save_set(
         &mut self,
         namespace: NamespaceId,
         range: crate::XWireClientResourceRange,
         save_set: &[crate::XResourceId],
     ) -> Result<XAuthorityClientResourceRelease, XAuthorityRuntimeError> {
         if !namespace.is_valid() {
             return Err(XAuthorityRuntimeError::InvalidNamespace);
         }
 
         let mut release = XAuthorityClientResourceRelease::default();
         self.apply_save_set(namespace, range, save_set, &mut release)?;
         self.glx_contexts.retain(|id, (owner, _, _)| {
             let owned = *owner == namespace
                 && u32::try_from(id.local.raw()).is_ok_and(|raw| range.owns_new_resource(raw));
             if owned {
                 release.released_glx_contexts = release.released_glx_contexts.saturating_add(1);
             }
             !owned
         });
         // A GLX pixmap going here may be the last referent of a retained
         // backing, and a disconnect must settle that account like any other
         // release. Collected first because the accounting needs `&mut self`.
         let mut dropped_pixmap_backings = Vec::new();
         self.glx_drawables.retain(|id, record| {
             let owned = record.owner == namespace
                 && u32::try_from(id.local.raw()).is_ok_and(|raw| range.owns_new_resource(raw));
             if owned {
                 release.released_glx_windows = release.released_glx_windows.saturating_add(1);
                 if let XGlxDrawableBacking::Pixmap { pixmap: backing, .. } = record.backing {
                     dropped_pixmap_backings.push(backing);
                 }
             }
             !owned
         });
         for backing in dropped_pixmap_backings {
             self.release_retained_referent(backing, false);
         }
         for gc in self
             .graphics_contexts
             .ids_for_namespace_in_client_range(namespace, range)
         {
             self.free_graphics_context(namespace, gc)?;
             release.released_graphics_contexts =
                 release.released_graphics_contexts.saturating_add(1);
         }
         for segment in self
             .shm_segments
             .ids_for_namespace_in_client_range(namespace, range)
         {
             self.detach_shm_segment(namespace, segment)?;
             release.released_shm_segments = release.released_shm_segments.saturating_add(1);
         }
 
         // A departing client's selections end because the client went away,
         // not because someone destroyed a window. Ending them here, before
         // the windows are destroyed, is what makes that the reported cause:
         // the destroy below then finds nothing left to clear.
         let closing_windows: Vec<_> = self
             .resources
             .records_for_namespace_in_client_range(namespace, range)
             .into_iter()
             .filter(|record| record.kind == XResourceKind::Window)
             .map(|record| record.id)
             .collect();
         self.revert_focus_before_destruction(namespace, &closing_windows);
         for window in closing_windows {
             let cleared = self.selections.clear_window_owner(
                 window,
                 &self.windows,
                 crate::XSelectionChangeKind::SelectionClientClosed,
             );
             // Kept with this release, not put on the shared queue: it is
             // drained by whichever request next reaches it, which could route
             // this teardown out of order or before the release completes.
             release.retired_selection_ownerships.extend(cleared);
         }

         // Resource records come back in XID allocation order, which is
         // ordinarily parent-before-child: the exact reverse of what a window
         // vanishing owes its watchers. Order the client's windows deepest-first
         // before destroying any of them, so the notifications this drives
         // report descendants before their ancestors.
         let mut records = self
             .resources
             .records_for_namespace_in_client_range(namespace, range);
         records.sort_by_key(|record| {
             core::cmp::Reverse(match record.kind {
                 XResourceKind::Window => self.windows.depth(record.id),
                 _ => 0,
             })
         });

         for (index, record) in records.into_iter().enumerate() {
             #[cfg(test)]
             if FAIL_RANGE_RELEASE_AT.lock().unwrap().get(&namespace) == Some(&index) {
                 return Err(XAuthorityRuntimeError::UnknownResource);
             }
             let _ = index;
             match record.kind {
                 XResourceKind::Window => {
                     // The subtree, not just the named window. A window
                     // contains whatever was reparented into it, including
                     // another client's, and those inferiors cannot outlive
                     // the container that held them: destroying only the named
                     // window would leave a peer's child parented to something
                     // that no longer exists.
                     //
                     // Already destroyed if a deeper record took it as part of
                     // its own subtree, which the deepest-first order makes
                     // ordinary rather than exceptional.
                     if self
                         .resources
                         .lookup(namespace, record.id, XResourceKind::Window)
                         .is_err()
                     {
                         continue;
                     }
                     for destroyed in self.destroy_window_subtree(namespace, record.id)? {
                         release.destroyed_windows.push(destroyed.window);
                         release.removed_surfaces.push(destroyed.surface);
                     }
                 }
                 XResourceKind::Pixmap => {
                     if let Some(handle) = self.free_pixmap(namespace, record.id)? {
                         release.released_dma_bufs.push(handle);
                     }
                     release.released_pixmaps = release.released_pixmaps.saturating_add(1);
                 }
                 XResourceKind::Font => {
                     self.close_font(namespace, record.id)?;
                     release.released_fonts = release.released_fonts.saturating_add(1);
                 }
                 XResourceKind::Cursor => {
                     self.free_cursor(namespace, record.id)?;
                     release.released_cursors = release.released_cursors.saturating_add(1);
                 }
                 XResourceKind::Colormap => {
                     let changes = self.free_colormap_with_changes(namespace, record.id).map_err(|error| match error {
                         crate::XColormapError::Access(error) => error.into(),
                         crate::XColormapError::DuplicateId
                         | crate::XColormapError::UnknownVisual => {
                             XAuthorityRuntimeError::UnknownResource
                         }
                     })?;
                     release.colormap_changes.extend(changes);
                     release.released_colormaps = release.released_colormaps.saturating_add(1);
                 }
                 // The reduced frontend does not persist client atoms or GCs in
                 // the resource table. Remove future records instead of leaking.
                 XResourceKind::Atom | XResourceKind::Property | XResourceKind::GraphicsContext => {
                     self.resources.remove(record.id);
                 }
                 XResourceKind::Fence => {
                     release.released_fences.push(self.destroy_dri3_fence(namespace, record.id)?);
                 }
                 XResourceKind::Region => {
                     self.resources.remove(record.id);
                     self.xfixes_regions.remove(&record.id);
                 }
                 // A window may already have swept its pictures. Pixmap-backed
                 // pictures instead release their retained backing one at a time.
                 XResourceKind::Picture => {
                     self.render_release_picture(record.id);
                 }
                 XResourceKind::GlyphSet => {
                     self.resources.remove(record.id);
                     self.render_glyphsets.remove(&record.id);
                 }
                 XResourceKind::SyncCounter => {
                     self.resources.remove(record.id);
                     self.sync_counters.remove(&record.id);
                 }
             }
         }
         // Destroying this client's windows can end selections held by peer
         // windows further down the tree, which are outside the range being
         // released and are reported as destroyed rather than closed. Those
         // reach the shared queue through the ordinary destroy path, so they
         // are taken into the release here, still under the lock that produced
         // them: left behind, they would be drained by whichever request
         // arrived next and routed after the teardown that caused them.
         release
             .retired_selection_ownerships
             .extend(core::mem::take(&mut self.retired_selection_ownerships));
         Ok(release)
     }
 

}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct XWindowGeometryUpdate {
    pub x: Option<i16>,
    pub y: Option<i16>,
    pub width: Option<u16>,
    pub height: Option<u16>,
    pub generation: u64,
}

/// One window removed by a destroy, and what its removal owes its watchers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct XDestroyedWindow {
    pub window: crate::XResourceId,
    pub surface: sophia_protocol::SurfaceId,
    /// Whether it was mapped when destroyed. A mapped window is unmapped as
    /// part of being destroyed, and that unmap is reported before the destroy.
    pub was_mapped: bool,
    /// Whether this is the window the request named rather than one of its
    /// inferiors. Only the named window is unmapped as part of being
    /// destroyed; inferiors are destroyed and owe nobody an unmap.
    pub is_subtree_root: bool,
}

include!("windows/lifecycle.rs");

/// Test-only: the record index at which a namespace's range release fails,
/// after the records before it have been released. Keyed by namespace so one
/// test's failure is no other test's.
#[cfg(test)]
pub(crate) static FAIL_RANGE_RELEASE_AT: Mutex<BTreeMap<NamespaceId, usize>> =
    Mutex::new(BTreeMap::new());
