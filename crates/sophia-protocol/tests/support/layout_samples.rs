//! Compares really encoded records with the offsets a file contract declares.
use crate::file_schema::*;

/// Named values one block holds. Fields left out are expected to be zero.
pub type Values = Vec<(&'static str, i128)>;

pub type Decode = fn(&[u8]) -> bool;

pub struct Block {
    pub name: String,
    pub base: usize,
    pub values: Values,
}

pub fn block(name: impl Into<String>, base: usize, values: Values) -> Block {
    Block {
        name: name.into(),
        base,
        values,
    }
}

pub struct Sample {
    pub name: &'static str,
    pub bytes: Vec<u8>,
    pub blocks: Vec<Block>,
    /// Whether the native decoder accepts the bytes at all, whatever they say.
    /// Absent for records Sophia only writes.
    pub decode: Option<Decode>,
    /// Whether the decoded values are the sample's own. Never evidence of a
    /// refusal: an accepted record with another value does not match either.
    pub matches: Option<Decode>,
}

fn check_block(bytes: &[u8], block: &Block, fields: &[Field]) -> Result<(), String> {
    for (name, _) in &block.values {
        if !fields.iter().any(|field| field.name == *name) {
            return Err(format!("{}.{name} is not declared", block.name));
        }
    }
    for field in fields.iter().filter(|field| field.row.is_none()) {
        let listed = block.values.iter().find(|(name, _)| *name == field.name);
        let expected = listed.map_or(field.value.unwrap_or(0), |(_, value)| *value);
        let at = block.base + field.offset;
        let matches = if field.ty == "bytes" {
            bytes[at..at + field.width]
                .iter()
                .all(|byte| i128::from(*byte) == expected)
        } else {
            get(bytes, at, field) == expected && satisfies(field, expected)
        };
        if !matches {
            return Err(format!("{}.{} is not {expected}", block.name, field.name));
        }
    }
    Ok(())
}

/// Every declared field holds its known value at its declared offset.
pub fn check_offsets(schema: &Schema, samples: &[Sample]) {
    for sample in samples {
        for block in &sample.blocks {
            check_block(&sample.bytes, block, &schema.blocks[&block.name].1)
                .unwrap_or_else(|error| panic!("{}: {error}", sample.name));
        }
    }
}

/// Exchanging the offsets of any two same-width fields must fail the check
/// above, so no field can move unnoticed. Two fields fixed at the same value
/// are the one exchange no record can reveal.
pub fn check_exchanged_offsets_fail(schema: &Schema, samples: &[Sample]) {
    let mut exchanged = 0;
    for (name, (_, fields)) in &schema.blocks {
        let users: Vec<_> = samples
            .iter()
            .flat_map(|sample| sample.blocks.iter().map(move |block| (sample, block)))
            .filter(|(_, block)| block.name == *name)
            .collect();
        assert!(!users.is_empty(), "{name} has no sample");
        for a in 0..fields.len() {
            for b in a + 1..fields.len() {
                let fixed_alike = fields[a].value.is_some() && fields[a].value == fields[b].value;
                if fields[a].width != fields[b].width || fixed_alike {
                    continue;
                }
                let mut moved = fields.clone();
                moved[a].offset = fields[b].offset;
                moved[b].offset = fields[a].offset;
                assert!(
                    users
                        .iter()
                        .any(|(sample, block)| check_block(&sample.bytes, block, &moved).is_err()),
                    "{name}: {} and {} are interchangeable",
                    fields[a].name,
                    fields[b].name
                );
                exchanged += 1;
            }
        }
    }
    assert!(exchanged > 0);
}

/// The decoder refuses a record breaking any one declared rule.
pub fn check_constraints_refused(schema: &Schema, samples: &[Sample]) {
    let mut checked = 0;
    for sample in samples {
        let Some(decode) = sample.decode else {
            continue;
        };
        assert!(decode(&sample.bytes), "{} sample", sample.name);
        if let Some(matches) = sample.matches {
            assert!(matches(&sample.bytes), "{} values", sample.name);
        }
        for block in &sample.blocks {
            for field in &schema.blocks[&block.name].1 {
                for bad in violations(field) {
                    let mut bytes = sample.bytes.clone();
                    put(&mut bytes, block.base + field.offset, field, bad);
                    assert!(
                        !decode(&bytes),
                        "{} {}.{}={bad} decoded",
                        sample.name,
                        block.name,
                        field.name
                    );
                    checked += 1;
                }
            }
        }
    }
    assert!(checked > 0);
}
