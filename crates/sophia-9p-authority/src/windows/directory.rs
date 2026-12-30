//! Walk and directory enumeration use the same per-login image selection.
use super::*;

impl Client {
    pub(super) fn ring_grant(&self) -> Option<PixelGrant> {
        self.channel
            .as_ref()
            .map(|c| c.grant)
            .filter(PixelGrant::uses_ring)
    }
}

impl WindowExport {
    pub(super) fn child(&mut self, directory: &Node, name: WalkName<'_>) -> Result<Node, Errno> {
        let client = self.client(directory)?;
        let grant = client.ring_grant();
        let file = match (directory.file, name) {
            (File::Root, WalkName::Child(APP)) => File::App,
            (File::Root, WalkName::Child(KEYMAP)) => File::Keymap,
            (File::Root, WalkName::Child(WINDOWS)) => File::Windows,
            (File::Windows, WalkName::Child(child)) => WindowName::parse(child)
                .filter(|name| client.windows.contains_key(name))
                .map(File::Window)
                .ok_or(Errno::ENOENT)?,
            (File::Window(name), WalkName::Child(EVENTS)) => File::Events(name),
            (File::Window(name), WalkName::Child(LABEL)) => File::Label(name),
            (File::Root, WalkName::Child(child))
                if client
                    .channel
                    .as_ref()
                    .is_some_and(|c| child == c.grant.channel_file()) =>
            {
                File::Channel
            }
            #[cfg(feature = "native-pixel-pull")]
            (File::Window(name), WalkName::Child(super::pull::NAME)) if client.has_pull(name) => {
                File::Pull(name)
            }
            (File::Window(name), WalkName::Child(child))
                if grant.is_some_and(|g| child == g.ring_file()) =>
            {
                File::Ring(name)
            }
            (File::Window(name), WalkName::Child(FRAMES)) if grant.is_some() => File::Frames(name),
            (File::Root | File::Windows, WalkName::Parent) => File::Root,
            (File::Window(_), WalkName::Parent) => File::Windows,
            _ => return Err(Errno::ENOENT),
        };
        Ok(Node { file, ..*directory })
    }

    pub(super) fn children(
        &mut self,
        directory: &Node,
        cookie: u64,
        max_entries: usize,
    ) -> Result<Vec<DirEntry>, Errno> {
        let client = self.client(directory)?;
        // A window's cookie is its number, so it stays valid as others end.
        let children: Vec<(Vec<u8>, u64, File)> = match directory.file {
            File::Root => {
                let mut files = vec![
                    (APP.to_vec(), 1, File::App),
                    (WINDOWS.to_vec(), 2, File::Windows),
                    (KEYMAP.to_vec(), 3, File::Keymap),
                ];
                if let Some(channel) = &client.channel {
                    let name = channel.grant.channel_file();
                    files.push((name.to_vec(), 4, File::Channel));
                }
                files
            }
            File::Windows => client
                .windows
                .keys()
                .map(|name| (name.as_bytes().to_vec(), number(*name), File::Window(*name)))
                .collect(),
            File::Window(name) => {
                let mut files = vec![
                    (EVENTS.to_vec(), 1, File::Events(name)),
                    (LABEL.to_vec(), 2, File::Label(name)),
                ];
                #[cfg(feature = "native-pixel-pull")]
                if client.has_pull(name) {
                    files.push((super::pull::NAME.to_vec(), 5, File::Pull(name)));
                }
                if let Some(grant) = client.ring_grant() {
                    let ring = grant.ring_file();
                    files.push((ring.to_vec(), 3, File::Ring(name)));
                    files.push((FRAMES.to_vec(), 4, File::Frames(name)));
                }
                files
            }
            _ => return Err(Errno::ENOTDIR),
        };
        Ok(children
            .into_iter()
            .filter(|(_, next, _)| *next > cookie)
            .take(max_entries)
            .map(|(name, next, file)| DirEntry {
                name,
                next,
                entry: self.describe(&Node { file, ..*directory }, None),
            })
            .collect())
    }
}
