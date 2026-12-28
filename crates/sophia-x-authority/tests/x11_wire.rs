use sophia_protocol::authority::*;
use sophia_protocol::{
    AxisSpan, BufferSource, ClientAdmissionContext, ClientAdmissionId, ClientAuthProvenance,
    ClientAuthenticationMethod, DeviceId, InputEventKind, LayoutNodeKind, NamespaceCapabilities,
    NamespaceContext, NamespaceId, NamespacePortalCapability, NamespaceProfile, OutputEdge,
    OutputId, OutputReservation, OutputTopologyEntry, OutputTopologySnapshot, Point,
    PolicyPresentationState, PortalDecision, PortalGrant, PortalGrantState, PortalRequest,
    PortalTransfer, PortalTransferKind, Rect, Region, RoutedInputRequest, SeatId, Size,
    SurfaceConstraints, SurfaceId, SurfacePlacementPreference, SurfacePresentationRole,
    SurfaceRasterClass, SurfaceRasterRequirements, SurfaceRasterTransform, TransactionId,
};
use sophia_x_authority::*;
include!("x11_wire/transport_events.rs");
include!("x11_wire/setup_and_glx.rs");
include!("x11_wire/focus_timestamps.rs");
include!("x11_wire/focus_viewability.rs");
include!("x11_wire/atom_lifetime.rs");
include!("x11_wire/window_backgrounds.rs");
include!("x11_wire/core_decode.rs");
include!("x11_wire/graphics_decode.rs");
include!("x11_wire/core_dispatch.rs");
include!("x11_wire/dri3_dispatch.rs");
include!("x11_wire/extensions_dispatch.rs");
#[path = "x11_wire/randr_properties.rs"]
mod randr_properties;
include!("x11_wire/xkb_xi_dispatch.rs");
include!("x11_wire/render_dispatch.rs");
include!("x11_wire/clip_lists.rs");
include!("x11_wire/xfixes_dispatch.rs");
include!("x11_wire/shape_dispatch.rs");
include!("x11_wire/input_shape.rs");
include!("x11_wire/render_sampling_dispatch.rs");
include!("x11_wire/xtest_decode.rs");
include!("x11_wire/xtest_admission_socket.rs");
include!("x11_wire/event_delivery_socket.rs");
include!("x11_wire/pointer_crossing_socket.rs");
include!("x11_wire/pointer_grab_delivery_socket.rs");
include!("x11_wire/passive_key_grab_socket.rs");
include!("x11_wire/root_namespace_socket.rs");
include!("x11_wire/key_grab_focus.rs");
include!("x11_wire/focus_destruction.rs");
include!("x11_wire/xtest_root_key.rs");
include!("x11_wire/held_keyboard.rs");
include!("x11_wire/kept_key.rs");
include!("x11_wire/lock_key_release.rs");
include!("x11_wire/active_window_socket.rs");
include!("x11_wire/render_picture_lifetime.rs");
include!("x11_wire/render_clip_reset.rs");
include!("x11_wire/withdrawn_state.rs");
include!("x11_wire/rendering_dispatch.rs");
include!("x11_wire/properties_dispatch.rs");
include!("x11_wire/colormap_dispatch.rs");
include!("x11_wire/wm_hints_dispatch.rs");
include!("x11_wire/selection_cut_buffer.rs");
include!("x11_wire/output_and_draw.rs");
include!("x11_wire/destroy_window_outputs.rs");
include!("x11_wire/put_image_outputs.rs");
include!("x11_wire/root_and_stacking.rs");
include!("x11_wire/include_inferiors.rs");
include!("x11_wire/border_geometry.rs");
include!("x11_wire/background_none.rs");
include!("x11_wire/replay_stacking.rs");
include!("x11_wire/cursor_errors.rs");
include!("x11_wire/cursor_lifetime.rs");
include!("x11_wire/text_fill_style.rs");
include!("x11_wire/outside_fills.rs");
include!("x11_wire/win_gravity.rs");
include!("x11_wire/gravity_notify.rs");
include!("x11_wire/image_readback.rs");
include!("x11_wire/density_fidelity.rs");
include!("x11_wire/variant_ticket_order.rs");
include!("x11_wire/whole_after_unnamed.rs");
include!("x11_wire/put_image_replay.rs");
include!("x11_wire/put_image_pixels.rs");
include!("x11_wire/graceful_disconnect.rs");
include!("x11_wire/text_and_scroll.rs");
include!("x11_wire/resources_frontend.rs");
include!("x11_wire/frontend_transport.rs");
include!("x11_wire/drawing_frontend.rs");
include!("x11_wire/admission_frontend.rs");
include!("x11_wire/listener_groups.rs");
include!("x11_wire/extension_enumeration_socket.rs");
include!("x11_wire/private_present_admission.rs");
include!("x11_wire/no_operation_socket.rs");
include!("x11_wire/lookup_color.rs");
include!("x11_wire/extension_minor_classification.rs");
include!("x11_wire/setup_failure_containment.rs");
include!("x11_wire/xfixes_stalled_watcher.rs");
include!("x11_wire/xfixes_namespace_isolation.rs");
include!("x11_wire/clipboard_frontend.rs");
#[path = "x11_wire/clipboard_delivery.rs"]
mod clipboard_delivery;
#[path = "x11_wire/clipboard_files.rs"]
mod clipboard_files;
#[cfg(feature = "test-clipboard-incr")]
#[path = "x11_wire/clipboard_recipient_incr.rs"]
mod clipboard_recipient_incr;
#[path = "x11_wire/clipboard_source_incr.rs"]
mod clipboard_source_incr;
#[path = "x11_wire/clipboard_source_replies.rs"]
mod clipboard_source_replies;
#[path = "x11_wire/clipboard_stream.rs"]
mod clipboard_stream;
#[path = "x11_wire/portal_adapters.rs"]
mod portal_adapters;
#[cfg(unix)]
#[path = "x11_wire/xdnd_copy.rs"]
mod xdnd_copy;
include!("x11_wire/socket_observation.rs");
include!("x11_wire/map_hierarchy.rs");
include!("x11_wire/output_reservation_socket.rs");
include!("x11_wire/routed_service.rs");
include!("x11_wire/flooding_client.rs");
include!("x11_wire/big_requests.rs");
include!("x11_wire/send_event_marking.rs");
include!("x11_wire/value_mask_bits.rs");
include!("x11_wire/colormap_static.rs");
include!("x11_wire/color_allocations.rs");
include!("x11_wire/server_controls.rs");
include!("x11_wire/hierarchy_requests.rs");
include!("x11_wire/client_lifetime.rs");
include!("x11_wire/client_ends_service.rs");
include!("x11_wire/stray_descriptors.rs");
include!("x11_wire/service_enders.rs");
include!("x11_wire/large_presents.rs");
include!("x11_wire/client_ranges.rs");
include!("x11_wire/input_maps.rs");
include!("x11_wire/reparent_notify.rs");
include!("x11_wire/colormap_notify.rs");
include!("x11_wire/shape_notify.rs");
include!("x11_wire/window_background_tile.rs");
include!("x11_wire/window_attribute_refusals.rs");
include!("x11_wire/bit_gravity.rs");
include!("x11_wire/engine_resize.rs");
include!("x11_wire/send_event_routing.rs");
include!("x11_wire/toplevel_placement.rs");
include!("x11_wire/focus_routing.rs");
include!("x11_wire/pointer_queries.rs");
include!("x11_wire/popup_pointer_target.rs");
include!("x11_wire/key_focus_subtree.rs");
include!("x11_wire/key_focus_sentinels.rs");
include!("x11_wire/key_startup_wait.rs");
include!("x11_wire/xi_list_input_devices.rs");
include!("x11_wire/xi_virtual_source.rs");
include!("x11_wire/glx_pbuffer.rs");
include!("x11_wire/dri3_plane_bounds_socket.rs");
include!("x11_wire/drawing_completions.rs");
include!("x11_wire/configure_redirect.rs");
include!("x11_wire/support_requests.rs");
include!("x11_wire/support_extensions.rs");
include!("x11_wire/support_render_shape.rs");
include!("x11_wire/cursor_animation.rs");
include!("x11_wire/display_reads.rs");
include!("x11_wire/xkb_kbd_by_name.rs");
include!("x11_wire/sync_errors.rs");
include!("x11_wire/xi_passive_grabs.rs");
include!("x11_wire/xi_keyboard_grab.rs");

#[test]
fn present_feedback_phases_accept_copy_and_flip_order_once() {
    let mut copy = XPresentFeedbackPhases::default();
    assert!(copy.observe_idle());
    assert!(!copy.finished());
    assert!(!copy.observe_idle());
    assert!(copy.observe_complete());
    assert!(copy.finished());
    assert!(!copy.observe_complete());

    let mut flip = XPresentFeedbackPhases::default();
    assert!(flip.observe_complete());
    assert!(!flip.finished());
    assert!(flip.observe_idle());
    assert!(flip.finished());
}

#[path = "support/sysv_segment.rs"]
mod sysv_segment;
include!("x11_wire/shm_admission_socket.rs");
