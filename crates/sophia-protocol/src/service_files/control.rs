//! The two records a client writes to `submit` and `ack`.
use super::{SERVICE_FILE_MAX_RECORD_BYTES, get, put, require};
use crate::BinaryCodecError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ServiceFileSubmit {
    pub connection_epoch: u64,
    pub submission_id: u64,
    pub candidate_bytes: u32,
}

impl ServiceFileSubmit {
    fn validate(self) -> Result<(), BinaryCodecError> {
        require(
            self.connection_epoch != 0
                && self.submission_id != 0
                && (40..=SERVICE_FILE_MAX_RECORD_BYTES as u32).contains(&self.candidate_bytes),
        )
    }

    pub fn encode(self) -> Result<[u8; 24], BinaryCodecError> {
        self.validate()?;
        let mut bytes = [0; 24];
        put(&mut bytes, 0, 8, self.connection_epoch);
        put(&mut bytes, 8, 8, self.submission_id);
        put(&mut bytes, 16, 4, u64::from(self.candidate_bytes));
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, BinaryCodecError> {
        require(bytes.len() == 24 && get(bytes, 20, 4) == 0)?;
        let submit = Self {
            connection_epoch: get(bytes, 0, 8),
            submission_id: get(bytes, 8, 8),
            candidate_bytes: get(bytes, 16, 4) as u32,
        };
        submit.validate()?;
        Ok(submit)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ServiceFileAck {
    pub connection_epoch: u64,
    pub sequence: u64,
}

impl ServiceFileAck {
    pub fn encode(self) -> Result<[u8; 16], BinaryCodecError> {
        require(self.connection_epoch != 0 && self.sequence != 0)?;
        let mut bytes = [0; 16];
        put(&mut bytes, 0, 8, self.connection_epoch);
        put(&mut bytes, 8, 8, self.sequence);
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, BinaryCodecError> {
        require(bytes.len() == 16)?;
        let ack = Self {
            connection_epoch: get(bytes, 0, 8),
            sequence: get(bytes, 8, 8),
        };
        require(ack.connection_epoch != 0 && ack.sequence != 0)?;
        Ok(ack)
    }
}
