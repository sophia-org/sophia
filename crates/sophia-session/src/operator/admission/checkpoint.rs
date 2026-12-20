//! Clean handoff between Sessions. The trusted launcher supplies both the
//! exclusive, preopened policy file and an independent expected digest.
//! Consume the previous checkpoint durably *before* using any permission.
//! A crash during ownership disables restoration until trusted recovery.
use super::*;
use sha2::{Digest, Sha256};
use sophia_protocol::admin_files::{
    ADMIN_CATALOG_MAX_BYTES, decode_admin_catalog, encode_admin_catalog,
};
use std::{
    fs::File,
    io::{Read, Seek},
    os::unix::fs::{FileExt, MetadataExt},
};

const MAGIC: &[u8; 8] = b"SOPHOP01";
const LIMIT: usize = 64 + MAX_ENROLLED * (ADMIN_CATALOG_MAX_BYTES + 96) + MAX_RETIRED * 41;

impl AuthenticatedSeat {
    /// Startup only. The trusted launcher keeps the directory and the
    /// last successful receipt outside this user's control. Never infer
    /// the expected digest from the file being checked. None means a new,
    /// empty file. Do not reuse a receipt for a changed owner or policy.
    pub fn open_checkpoint(
        desktop: Desktop,
        launches: &LaunchCoordinator,
        file: File,
        expected: Option<[u8; 32]>,
    ) -> io::Result<Self> {
        let meta = file.metadata()?;
        if !meta.is_file() || meta.uid() != 0 || meta.mode() & 0o7777 != 0o600 || meta.nlink() != 1
        {
            return Err(denied());
        }
        Self::checkout(desktop, launches, file, expected)
    }

    fn checkout(
        desktop: Desktop,
        launches: &LaunchCoordinator,
        mut file: File,
        expected: Option<[u8; 32]>,
    ) -> io::Result<Self> {
        file.try_lock().map_err(|_| denied())?;
        if rustix::fs::fcntl_getfl(&file)?.contains(rustix::fs::OFlags::APPEND) {
            return Err(denied());
        }
        file.rewind()?;
        let mut bytes = Vec::new();
        Read::by_ref(&mut file)
            .take((LIMIT + 1) as u64)
            .read_to_end(&mut bytes)?;
        let mut seat = Self::new(desktop, launches)?;
        match expected {
            Some(digest)
                if bytes.len() <= LIMIT && <[u8; 32]>::from(Sha256::digest(&bytes)) == digest =>
            {
                seat.restore(&bytes)?
            }
            None if bytes.is_empty() => (),
            _ => return Err(denied()),
        }
        file.write_all_at(&[0], 0)?;
        file.sync_all()?;
        seat.checkpoint = Some(file);
        Ok(seat)
    }

    /// Clean shutdown only. No I/O on the live owner loop. The launcher
    /// must retain the returned receipt before acknowledging persistence.
    pub fn close_checkpoint(mut self) -> io::Result<[u8; 32]> {
        self.interrupt();
        let file = self.checkpoint.take().ok_or_else(denied)?;
        let bytes = self.snapshot()?;
        // Keep byte zero invalid until the entire new body is durable.
        file.write_all_at(&bytes[1..], 1)?;
        file.set_len(bytes.len() as u64)?;
        file.sync_all()?;
        file.write_all_at(&bytes[..1], 0)?;
        file.sync_all()?;
        Ok(Sha256::digest(&bytes).into())
    }

    fn snapshot(&self) -> io::Result<Vec<u8>> {
        let mut out = MAGIC.to_vec();
        out.push(u8::from(self.grants.desktop == Desktop::Personal));
        out.extend(self.last.to_le_bytes());
        out.extend((self.retired.len() as u16).to_le_bytes());
        for &(key, id) in &self.retired {
            principal_to(&mut out, id);
            out.extend(key);
        }
        out.push(self.records.len() as u8);
        for r in &self.records {
            let p = &r.policy;
            principal_to(&mut out, p.principal);
            out.extend(p.key);
            out.extend(r.generation.to_le_bytes());
            out.extend(p.expires_unix.to_le_bytes());
            out.push(match p.profile {
                OperatorProfile::Isolated => 1,
                OperatorProfile::Assistant => 2,
                OperatorProfile::Operator => 3,
            });
            out.push(u8::from(
                p.consent == AssistantConsent::AlwaysAllowWhileUnlocked,
            ));
            out.extend(p.inspection.map_or(0, NonZeroU64::get).to_le_bytes());
            let catalog = encode_admin_catalog(&p.commands).map_err(|_| denied())?;
            out.extend((catalog.len() as u32).to_le_bytes());
            out.extend(catalog);
        }
        if out.len() > LIMIT {
            return Err(denied());
        }
        Ok(out)
    }

    fn restore(&mut self, mut bytes: &[u8]) -> io::Result<()> {
        if read::<8>(&mut bytes)? != *MAGIC
            || read::<1>(&mut bytes)? != [u8::from(self.grants.desktop == Desktop::Personal)]
        {
            return Err(denied());
        }
        self.last = u64::from_le_bytes(read(&mut bytes)?);
        let retired = usize::from(u16::from_le_bytes(read(&mut bytes)?));
        if retired > MAX_RETIRED {
            return Err(denied());
        }
        for _ in 0..retired {
            let id = principal_from(&mut bytes)?;
            let key = read(&mut bytes)?;
            if key == [0; 32] || self.retired.iter().any(|(k, _)| *k == key) {
                return Err(denied());
            }
            self.retired.push((key, id));
        }
        let count = usize::from(read::<1>(&mut bytes)?[0]);
        if count > MAX_ENROLLED || count + retired > MAX_RETIRED {
            return Err(denied());
        }
        for _ in 0..count {
            let principal = principal_from(&mut bytes)?;
            let key = read(&mut bytes)?;
            let generation = u64::from_le_bytes(read(&mut bytes)?);
            let expires_unix = u64::from_le_bytes(read(&mut bytes)?);
            let profile = match read(&mut bytes)? {
                [1] => OperatorProfile::Isolated,
                [2] => OperatorProfile::Assistant,
                [3] => OperatorProfile::Operator,
                _ => return Err(denied()),
            };
            let consent = match read(&mut bytes)? {
                [0] => AssistantConsent::AskEveryTime,
                [1] => AssistantConsent::AlwaysAllowWhileUnlocked,
                _ => return Err(denied()),
            };
            let inspection = NonZeroU64::new(u64::from_le_bytes(read(&mut bytes)?));
            let len = u32::from_le_bytes(read(&mut bytes)?) as usize;
            let (encoded, rest) = bytes.split_at_checked(len).ok_or_else(denied)?;
            bytes = rest;
            let commands = decode_admin_catalog(encoded).map_err(|_| denied())?;
            if generation == 0
                || generation > self.last
                || key == [0; 32]
                || self.retired.iter().any(|(k, _)| *k == key)
                || self.records.iter().any(|r| {
                    r.generation == generation
                        || r.policy.key == key
                        || r.policy.principal == principal
                })
                || !eligible(
                    self.grants.desktop,
                    principal,
                    profile,
                    consent,
                    &commands,
                    inspection.is_some(),
                )
            {
                return Err(denied());
            }
            let policy = Policy {
                principal,
                key,
                expires_unix,
                profile,
                consent,
                commands,
                inspection,
            };
            let now = Instant::now();
            let expires = now
                .checked_add(remaining(expires_unix).unwrap_or_default())
                .ok_or_else(denied)?;
            self.records.push(Record {
                policy,
                generation,
                expires,
            });
        }
        if !bytes.is_empty() {
            return Err(denied());
        }
        Ok(())
    }
}

fn read<const N: usize>(bytes: &mut &[u8]) -> io::Result<[u8; N]> {
    let mut v = [0; N];
    bytes.read_exact(&mut v)?;
    Ok(v)
}

fn principal_to(out: &mut Vec<u8>, principal: Principal) {
    let (kind, id) = match principal {
        Principal::HumanDevice(id) => (1u8, id),
        Principal::ConfinedAgent(id) => (2u8, id),
    };
    out.push(kind);
    out.extend(id.get().to_le_bytes());
}

fn principal_from(bytes: &mut &[u8]) -> io::Result<Principal> {
    let [kind] = read(bytes)?;
    let id = NonZeroU64::new(u64::from_le_bytes(read(bytes)?)).ok_or_else(denied)?;
    match kind {
        1 => Ok(Principal::HumanDevice(id)),
        2 => Ok(Principal::ConfinedAgent(id)),
        _ => Err(denied()),
    }
}
