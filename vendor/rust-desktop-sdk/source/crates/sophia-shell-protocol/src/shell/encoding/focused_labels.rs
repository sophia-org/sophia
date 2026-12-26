//! The whole `FocusedLabels` object value.
use super::descriptor::{boolean, value_codec};
use super::{
    ByteSink, ValueError, Wire, put_text_padded, reserved, rows, table_count, take_text_padded,
};
use crate::byte_cursor::Cursor;
use crate::shell::focused_labels::validate;
use crate::*;

impl Wire for ShellFocusedLabel {
    fn put(&self, bytes: &mut impl ByteSink) {
        let label = self.label.as_ref();
        self.output.put(bytes);
        self.output_generation.put(bytes);
        u16::from(label.is_some()).put(bytes);
        u16::from(label.is_some_and(|label| label.redacted)).put(bytes);
        let text = label.map_or("", |label| &label.text);
        put_text_padded(bytes, text, MAX_CHROME_LABEL_LEN);
    }
    fn take(cursor: &mut Cursor<'_>) -> Result<Self, ValueError> {
        let output = OutputId::take(cursor)?;
        let output_generation = u64::take(cursor)?;
        let present = boolean(cursor, "focused label present")?;
        let redacted = boolean(cursor, "focused label redacted")?;
        let text = take_text_padded(cursor, MAX_CHROME_LABEL_LEN)?;
        if !present && (redacted || !text.is_empty()) {
            return Err(ValueError::InvalidRecord("absent focused label"));
        }
        Ok(Self {
            output,
            output_generation,
            label: present.then_some(DisplayLabel { text, redacted }),
        })
    }
}

impl Wire for ShellFocusedLabels {
    fn put(&self, bytes: &mut impl ByteSink) {
        self.connection_epoch.put(bytes);
        self.generation.put(bytes);
        (self.labels.len() as u16).put(bytes);
        bytes.zeros(6);
        for row in &self.labels {
            row.put(bytes);
        }
    }
    fn take(cursor: &mut Cursor<'_>) -> Result<Self, ValueError> {
        let connection_epoch = u64::take(cursor)?;
        let generation = u64::take(cursor)?;
        let count = table_count(cursor, SOPHIA_SHELL_MAX_FOCUSED_LABELS)?;
        reserved::<u16>(cursor)?;
        reserved::<u32>(cursor)?;
        Ok(Self {
            connection_epoch,
            generation,
            labels: rows(cursor, count)?,
        })
    }
}

value_codec!(
    encode_shell_focused_labels,
    decode_shell_focused_labels,
    ShellFocusedLabels,
    validate
);
