//! Cross-namespace Xdnd copy (t361). The authority stands in for each side:
//! the source namespace sees one target proxy (Pt) that its root window names
//! through XdndProxy, and the target namespace sees one source proxy (Ps) per
//! drag. Neither side learns the other's XIDs, geometry or offer before the
//! directional DragAndDrop policy and the execution fence admit the pair, and
//! the payload moves only through the portal coordinator after a Drop the
//! target accepted as a copy.
use std::{
    collections::BTreeMap,
    sync::Arc,
    time::{Duration, Instant},
};

use sophia_protocol::{NamespaceId, SurfaceId};

use crate::{XAtom, XByteOrder, XClientEvent, XResourceId};

/// How long a drag, or a drop nobody converts, lasts without activity.
pub(crate) const XDND_IDLE: Duration = Duration::from_secs(30);
/// The version the authority speaks, and the floor it accepts from a source.
pub(crate) const XDND_VERSION: u32 = 5;
const XDND_MIN_VERSION: u32 = 3;
/// Authority XIDs below the client ranges, apart from clipboard proxies.
const PROXY_FIRST: u32 = 0x8000;
const PROXY_END: u32 = 0x1_0000;
// Pt and Ps never share an XID with a fixed server window, a clipboard
// proxy or any client's resource range.
const _: () = assert!(
    crate::X_SETUP_WM_CHECK_WINDOW < PROXY_FIRST
        && PROXY_END <= crate::clipboard::CLIPBOARD_PROXY_XIDS.start
        && crate::clipboard::CLIPBOARD_PROXY_XIDS.end <= crate::X_SETUP_DEFAULT_RESOURCE_ID_BASE
);
const MAX_SESSIONS: usize = 16;
/// The most XdndTypeList entries read from a source; a longer list is
/// refused, never read in part.
pub(crate) const MAX_LISTED_TYPES: usize = 256;

pub(crate) fn is_proxy_xid(window: XResourceId) -> bool {
    (u64::from(PROXY_FIRST)..u64::from(PROXY_END)).contains(&window.local.raw())
}

/// What the frontend owner configured: Session's hit test and the clipboard
/// portal whose policy, fence and coordinator also carry DragAndDrop.
#[derive(Clone)]
pub(crate) struct XdndPortal {
    pub targets: Arc<dyn crate::XServerFrontendDragTargets>,
    pub portal: crate::XClipboardPortal,
    pub idle: Duration,
}

impl XdndPortal {
    /// Directional capability, policy and fence, asked with no X lock held.
    pub fn admits(&self, source: NamespaceId, target: NamespaceId, generation: u64) -> bool {
        use sophia_protocol::{
            PortalDecision, PortalRequest, PortalTransfer, PortalTransferId, PortalTransferKind,
        };
        let kind = PortalTransferKind::DragAndDrop;
        let policy = &self.portal.policy;
        source != target
            && self.portal.fence.live()
            && policy
                .namespace(source)
                .is_some_and(|n| n.capabilities.allows_publish(kind.capability()))
            && policy
                .namespace(target)
                .is_some_and(|n| n.capabilities.allows_request(kind.capability()))
            && policy.allow(&PortalRequest {
                transfer: PortalTransfer {
                    transfer: PortalTransferId::from_raw(0),
                    source_namespace: source,
                    target_namespace: target,
                    kind,
                    mime_type: None,
                    byte_size: 0,
                    decision: PortalDecision::Pending,
                    generation,
                },
                deadline_msec: self.portal.fence.now_msec().saturating_add(2_000),
            })
    }

    /// Whether Session still presents `surface` at the drag's point.
    pub fn still_at(&self, execution: XdndExecution) -> bool {
        self.targets
            .presented_surface_at(execution.point.0, execution.point.1)
            == Some(execution.surface)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct XdndAtoms {
    pub selection: XAtom,
    pub aware: XAtom,
    pub proxy: XAtom,
    pub type_list: XAtom,
    pub enter: XAtom,
    pub position: XAtom,
    pub status: XAtom,
    pub leave: XAtom,
    pub drop: XAtom,
    pub finished: XAtom,
    pub copy: XAtom,
}

impl XdndAtoms {
    pub fn intern(atoms: &mut crate::XAtomTable) -> Option<Self> {
        let mut get = |name: &str| atoms.intern(name, false).ok().flatten();
        Some(Self {
            selection: get("XdndSelection")?,
            aware: get("XdndAware")?,
            proxy: get("XdndProxy")?,
            type_list: get("XdndTypeList")?,
            enter: get("XdndEnter")?,
            position: get("XdndPosition")?,
            status: get("XdndStatus")?,
            leave: get("XdndLeave")?,
            drop: get("XdndDrop")?,
            finished: get("XdndFinished")?,
            copy: get("XdndActionCopy")?,
        })
    }
}

/// What a pending drag transfer stays bound to through delivery: the one
/// dropped drag, its exact target and recipient client, and the presented
/// surface at the drop point, rechecked before the source is asked and again
/// before the recipient's property is written.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct XdndExecution {
    pub session: u64,
    pub candidate: XdndCandidate,
    pub client: u64,
    pub surface: SurfaceId,
    pub point: (i16, i16),
}

/// One Xdnd ClientMessage as its sender wrote it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct XdndInbound {
    pub namespace: NamespaceId,
    pub client: u64,
    pub byte_order: XByteOrder,
    pub proxy: XResourceId,
    pub window: u32,
    pub message_type: XAtom,
    pub data: [u32; 5],
}

impl XdndInbound {
    pub fn parse(byte_order: XByteOrder, bytes: &[u8; 32]) -> (u32, XAtom, [u32; 5]) {
        let word = |at: usize| byte_order.u32(&bytes[at..at + 4]);
        (
            word(4),
            word(8),
            [word(12), word(16), word(20), word(24), word(28)],
        )
    }
}

/// A target the hit test named, resolved and checked under the runtime.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct XdndCandidate {
    pub namespace: NamespaceId,
    pub window: XResourceId,
    /// The window that takes the messages: the target or its XdndProxy.
    pub recipient: XResourceId,
    pub surface: SurfaceId,
    pub version: u32,
    /// Read from the recipient's XdndAware, which only a byte order makes 1..=255.
    pub byte_order: XByteOrder,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct XdndTarget {
    pub candidate: XdndCandidate,
    pub client: u64,
    pub proxy: XResourceId,
    pub point: (i16, i16),
    /// A Position was forwarded and its Status has not come back. Each
    /// Status answers one Position; an earlier acceptance is never reused.
    pub awaiting: bool,
    pub accepted: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct XdndSession {
    pub epoch: u64,
    pub namespace: NamespaceId,
    pub client: u64,
    pub window: XResourceId,
    pub generation: u64,
    pub revision: u64,
    /// The X input security epoch the gesture was observed in.
    pub input_epoch: u64,
    /// The window the source addressed: the root, or Pt itself.
    pub addressed: u32,
    pub version: u32,
    pub types: Arc<[String]>,
    pub type_atoms: Vec<XAtom>,
    pub time: u32,
    pub target: Option<XdndTarget>,
    /// The fence revision a Drop was admitted under: the one permit.
    pub dropped: Option<u64>,
    /// The one conversion the permit was spent on.
    pub converted: Option<sophia_protocol::PortalTransferId>,
    /// Its bytes reached the recipient's property: only then may Finished
    /// report success to the source.
    pub delivered: bool,
    pub deadline: Instant,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct XdndProxyRecord {
    pub namespace: NamespaceId,
    /// None for a namespace's Pt, the drag for a Ps.
    pub session: Option<u64>,
}

/// A position or drop waiting for the unlocked hit test and gate.
#[derive(Clone, Copy, Debug)]
pub(crate) struct XdndGate {
    pub session: u64,
    pub epoch: u64,
    pub namespace: NamespaceId,
    pub generation: u64,
    pub point: (i16, i16),
    pub drop: bool,
}

pub(crate) enum XdndStep {
    Done(Vec<XdndRelay>),
    Gate(XdndGate),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct XdndRelay {
    pub client: u64,
    pub event: XClientEvent,
}

#[derive(Debug, Default)]
pub(crate) struct XdndState {
    pub enabled: bool,
    pub atoms: Option<XdndAtoms>,
    pub roots: BTreeMap<NamespaceId, XResourceId>,
    pub proxies: BTreeMap<XResourceId, XdndProxyRecord>,
    pub sessions: BTreeMap<u64, XdndSession>,
    /// Namespaces whose root names their Pt, until XdndSelection is unowned.
    pub advertised: std::collections::BTreeSet<NamespaceId>,
    /// Messages owed by drags ended where nothing can route them, and the
    /// properties of retired proxies; both drained by the next locked step.
    pub outbox: Vec<XdndRelay>,
    pub stale: Vec<(NamespaceId, XResourceId)>,
    next_proxy: u32,
    next_session: u64,
}

impl XdndState {
    pub fn allocate_proxy(
        &mut self,
        namespace: NamespaceId,
        session: Option<u64>,
    ) -> Option<XResourceId> {
        let span = PROXY_END - PROXY_FIRST;
        (0..span).find_map(|_| {
            let raw = PROXY_FIRST + self.next_proxy % span;
            self.next_proxy = self.next_proxy.wrapping_add(1);
            let id = XResourceId::new(u64::from(raw), 1);
            (!self.proxies.contains_key(&id)).then(|| {
                self.proxies
                    .insert(id, XdndProxyRecord { namespace, session });
                id
            })
        })
    }

    pub fn open(&mut self, session: XdndSession) -> Option<u64> {
        (self.sessions.len() < MAX_SESSIONS).then(|| {
            self.next_session += 1;
            self.sessions.insert(self.next_session, session);
            self.next_session
        })
    }

    pub fn accepts_version(version: u32) -> bool {
        version >= XDND_MIN_VERSION
    }
}

pub(crate) fn message(client: u64, window: u32, message_type: XAtom, data: [u32; 5]) -> XdndRelay {
    XdndRelay {
        client,
        event: XClientEvent::XdndMessage {
            sequence: 0,
            window,
            message_type,
            data,
        },
    }
}

pub(crate) fn raw(window: XResourceId) -> u32 {
    u32::try_from(window.local.raw()).unwrap_or(0)
}

pub(crate) fn encode_u32(byte_order: XByteOrder, value: u32) -> [u8; 4] {
    match byte_order {
        XByteOrder::LittleEndian => value.to_le_bytes(),
        XByteOrder::BigEndian => value.to_be_bytes(),
    }
}

/// Only concrete portal types cross, and never a file or URI list: a path
/// names nothing in the other namespace and must not be opened there.
pub(crate) fn offered_type(name: &str) -> bool {
    let essence = name.split(';').next().unwrap_or(name).to_ascii_lowercase();
    sophia_portal::handlers::is_portal_mime_type(name)
        && essence != "text/uri-list"
        && !essence.starts_with("x-special/")
        && !essence.contains("urilist")
}
