//! Read the caller's session from the server, not libsystemd's cgroup parser.
use std::collections::HashMap;
use std::time::Duration;
use zbus::blocking::{Connection, Proxy, connection::Builder};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Structure};

// Until the owner loop starts it, only the tests use the lid source.
#[allow(dead_code)]
mod lid;
#[allow(unused_imports)]
pub(super) use lid::{LidState, LidWatch};

const NAME: &str = "org.freedesktop.login1";
const SESSION: &str = "org.freedesktop.login1.Session";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const ROOT: &str = "/org/freedesktop/login1";
// Never consult DBUS_SYSTEM_BUS_ADDRESS: an untrusted bus may answer
// with made-up login facts. The host bus authenticates the caller.
const BUS: &str = "/run/dbus/system_bus_socket";
const CALL_TIMEOUT: Duration = Duration::from_secs(2);

pub(super) struct Login(Connection);

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Observation {
    pub(super) owner: String,
    pub(super) path: String,
    pub(super) id: String,
    pub(super) uid: u32,
    pub(super) user: String,
    pub(super) seat: String,
    pub(super) seat_path: String,
    pub(super) active: bool,
    pub(super) remote: bool,
    pub(super) locked: bool,
    pub(super) kind: String,
    pub(super) class: String,
    pub(super) tty: String,
    pub(super) vt: u32,
    pub(super) seat_has_vts: bool,
}

impl Login {
    pub(super) fn connect() -> Result<Self, String> {
        Builder::address(format!("unix:path={BUS}").as_str())
            .and_then(|builder| builder.method_timeout(CALL_TIMEOUT).build())
            .map(Self)
            .map_err(|error| format!("login system bus: {error}"))
    }

    fn owner(&self) -> zbus::Result<String> {
        let bus = Proxy::new(
            &self.0,
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
        )?;
        let name: String = bus.call("GetNameOwner", &(NAME,))?;
        let uid: u32 = bus.call("GetConnectionUnixUser", &(&name,))?;
        if uid != 0 {
            return Err(zbus::Error::Failure(
                "login service is not root-owned".into(),
            ));
        }
        Ok(name)
    }

    pub(super) fn observe(&self) -> Result<Observation, String> {
        self.read()
            .map_err(|error| format!("login observation: {error}"))
    }

    fn read(&self) -> zbus::Result<Observation> {
        let owner = self.owner()?;
        let manager = Proxy::new(&self.0, owner.as_str(), ROOT, MANAGER)?;
        // Zero means the authenticated bus caller. A PID from a nested PID
        // namespace is never substituted for the host's caller identity.
        let path: OwnedObjectPath = manager.call("GetSessionByPID", &(0u32,))?;
        let properties = Proxy::new(
            &self.0,
            owner.as_str(),
            path.as_str(),
            "org.freedesktop.DBus.Properties",
        )?;
        // GetAll each time; no proxy property cache can turn two observations
        // into two reads of the same cached value.
        let mut values: HashMap<String, OwnedValue> = properties.call("GetAll", &(SESSION,))?;
        let (seat, seat_path): (String, OwnedObjectPath) =
            Structure::try_from(take(&mut values, "Seat")?)?.try_into()?;
        let (uid, _): (u32, OwnedObjectPath) =
            Structure::try_from(take(&mut values, "User")?)?.try_into()?;
        let seat_properties = Proxy::new(
            &self.0,
            owner.as_str(),
            seat_path.as_str(),
            "org.freedesktop.DBus.Properties",
        )?;
        let seat_has_vts: OwnedValue =
            seat_properties.call("Get", &("org.freedesktop.login1.Seat", "CanTTY"))?;
        let result = Observation {
            owner: owner.clone(),
            path: path.to_string(),
            id: String::try_from(take(&mut values, "Id")?)?,
            uid,
            user: String::try_from(take(&mut values, "Name")?)?,
            seat,
            seat_path: seat_path.to_string(),
            active: bool::try_from(take(&mut values, "Active")?)?,
            remote: bool::try_from(take(&mut values, "Remote")?)?,
            locked: bool::try_from(take(&mut values, "LockedHint")?)?,
            kind: String::try_from(take(&mut values, "Type")?)?,
            class: String::try_from(take(&mut values, "Class")?)?,
            tty: String::try_from(take(&mut values, "TTY")?)?,
            vt: u32::try_from(take(&mut values, "VTNr")?)?,
            seat_has_vts: bool::try_from(seat_has_vts)?,
        };
        if self.owner()? != owner {
            return Err(zbus::Error::Failure(
                "login service changed during observation".into(),
            ));
        }
        Ok(result)
    }
}

fn take(values: &mut HashMap<String, OwnedValue>, key: &str) -> zbus::Result<OwnedValue> {
    values
        .remove(key)
        .ok_or_else(|| zbus::Error::Failure(format!("missing login property {key}")))
}

impl Observation {
    pub(super) fn check_personal(&self, uid: u32, user: &str) -> Result<(), String> {
        if uid == 0
            || self.uid != uid
            || self.user != user
            || self.id.is_empty()
            || !self.active
            || self.remote
            || self.locked
            || self.class != "user"
            || !matches!(self.kind.as_str(), "tty" | "x11" | "wayland")
            || self.seat.is_empty()
            || !self.seat_has_vts
            || self.vt == 0
            || self.tty != format!("tty{}", self.vt)
        {
            return Err("personal control requires the owner's active local VT login".into());
        }
        Ok(())
    }

    fn environment(&self) -> [(&str, &str); 6] {
        [
            ("LIBSEAT_BACKEND", "logind"),
            ("LOGNAME", &self.user),
            ("USER", &self.user),
            ("XDG_SESSION_ID", &self.id),
            ("XDG_SEAT", &self.seat),
            ("XDG_SESSION_TYPE", &self.kind),
        ]
    }
}

// The protected manager must already be in the login it opened through PAM.
// Never pick a session from the user's display or a supplied PID.
pub(crate) fn bind_child(
    command: &mut std::process::Command,
    uid: u32,
    user: &str,
) -> Result<(), String> {
    let row = Login::connect()?.observe()?;
    row.check_personal(uid, user)?;
    command
        .env_remove("DBUS_SYSTEM_BUS_ADDRESS")
        .envs(row.environment())
        .env("XDG_VTNR", row.vt.to_string());
    Ok(())
}

pub(super) fn personal(
    config: &super::PersistentXtermSessionConfig,
) -> Result<Observation, String> {
    let user = &config
        .factotum
        .as_ref()
        .ok_or("missing login account")?
        .user;
    let row = Login::connect()?.observe()?;
    row.check_personal(rustix::process::getuid().as_raw(), user)?;
    if std::env::var_os("DBUS_SYSTEM_BUS_ADDRESS").is_some()
        || row
            .environment()
            .iter()
            .any(|&(key, value)| std::env::var(key).as_deref() != Ok(value))
        || std::env::var("XDG_VTNR").as_ref() != Ok(&row.vt.to_string())
        || config
            .input_seat
            .as_ref()
            .is_some_and(|seat| seat != &row.seat)
    {
        return Err("personal login differs from the protected handoff".into());
    }
    Ok(row)
}
