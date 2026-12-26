//! Immediate execution, eight digits plus sign. Division truncates toward
//! zero. A range error or division by zero requires an explicit clear.
use std::io;

#[derive(Default)]
pub struct Calculator {
    value: i64,
    pending: Option<(i64, u8)>,
    entering: bool,
    failed: bool,
}

impl Calculator {
    pub fn press(&mut self, key: u8) -> io::Result<()> {
        match key {
            b'C' => *self = Self::default(),
            b'0'..=b'9' | b'+' | b'-' | b'*' | b'/' | b'=' if self.failed => {}
            b'0'..=b'9' => {
                let prefix = if self.entering { self.value } else { 0 };
                self.value = prefix * 10 + i64::from(key - b'0');
                self.entering = true;
            }
            b'+' | b'-' | b'*' | b'/' | b'=' => {
                if self.entering
                    && let Some((lhs, op)) = self.pending
                {
                    let rhs = self.value;
                    self.value = match op {
                        b'+' => lhs + rhs,
                        b'-' => lhs - rhs,
                        b'*' => lhs * rhs,
                        b'/' if rhs != 0 => lhs / rhs,
                        b'/' => {
                            self.failed = true;
                            0
                        }
                        _ => return Err(io::ErrorKind::InvalidData.into()),
                    };
                }
                self.pending = (key != b'=').then_some((self.value, key));
                self.entering = false;
            }
            _ => return Err(io::ErrorKind::InvalidInput.into()),
        }
        self.failed |= self.value.abs() > 99_999_999;
        Ok(())
    }

    pub fn display(&self) -> String {
        if self.failed {
            "E".into()
        } else {
            self.value.to_string()
        }
    }
}
