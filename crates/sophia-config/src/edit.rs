//! Changes one value in a KDL 2 text and leaves every other byte alone, so a
//! settings utility and a person can share a file.
use crate::ConfigParseError;
use kdl::{KdlDocument, KdlEntry, KdlNode, KdlValue};

/// Which value of a node to change.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KdlField<'a> {
    /// The argument at this position, counted from 0. Properties do not count.
    Argument(usize),
    /// The property with this name.
    Property(&'a str),
}

/// Replaces an existing value and returns the whole new text.
///
/// `path` names each node from the top level down, with its position among
/// the nodes of the same name there, counted from 0. Nodes disabled with `/-`
/// do not count. `value` is one KDL 2 literal exactly as it should appear, such
/// as `"fit"`, `12` or `#true`. A type annotation in the text stays.
///
/// This checks only that the text is KDL 2. The caller still has to validate
/// the settings.
pub fn replace_kdl_value(
    text: &str,
    path: &[(&str, usize)],
    field: KdlField<'_>,
    value: &str,
) -> Result<String, ConfigParseError> {
    let literal = parse_literal(value)?;
    let mut document = parse(text)?;
    let entry = find_entry(find_node(&mut document, path)?, field)?;

    // An entry ends with its value, after any name and type annotation.
    let end = entry.span().offset() + entry.span().len();
    let old = &mut entry
        .format_mut()
        .ok_or_else(|| refused("the value has no source text"))?
        .value_repr;
    let start = end
        .checked_sub(old.len())
        .filter(|start| text.get(*start..end) == Some(old.as_str()))
        .ok_or_else(|| refused("the value was not found in the text"))?;
    *old = value.to_owned();
    entry.set_value(literal);

    let edited = [&text[..start], value, &text[end..]].concat();
    if parse(&edited)? != document {
        return Err(refused("the new value would change other settings"));
    }
    Ok(edited)
}

fn refused(reason: &str) -> ConfigParseError {
    ConfigParseError::Schema(reason.to_owned())
}

fn parse(text: &str) -> Result<KdlDocument, ConfigParseError> {
    KdlDocument::parse_v2(text).map_err(|error| ConfigParseError::Syntax(error.to_string()))
}

/// Accepts one bare literal, with nothing before or after it.
fn parse_literal(value: &str) -> Result<KdlValue, ConfigParseError> {
    let entry =
        KdlEntry::parse(value).map_err(|error| ConfigParseError::Syntax(error.to_string()))?;
    // The kept source text has no name, type annotation, space or comment.
    let alone = entry
        .format()
        .is_some_and(|format| format.value_repr == value);
    if !alone {
        return Err(refused("the new value must be one KDL literal"));
    }
    // The parser turns a number that is too large into infinity.
    if matches!(entry.value(), KdlValue::Float(number) if !number.is_finite())
        && !value.contains('#')
    {
        return Err(refused("the new number is too large"));
    }
    Ok(entry.value().clone())
}

fn find_node<'a>(
    document: &'a mut KdlDocument,
    path: &[(&str, usize)],
) -> Result<&'a mut KdlNode, ConfigParseError> {
    let ((name, position), rest) = path
        .split_first()
        .ok_or_else(|| refused("the path is empty"))?;
    let node = document
        .nodes_mut()
        .iter_mut()
        .filter(|node| node.name().value() == *name)
        .nth(*position)
        .ok_or_else(|| refused(&format!("there is no {name} node at position {position}")))?;
    if rest.is_empty() {
        return Ok(node);
    }
    let children = node
        .children_mut()
        .as_mut()
        .ok_or_else(|| refused(&format!("{name} has no nodes inside it")))?;
    find_node(children, rest)
}

fn find_entry<'a>(
    node: &'a mut KdlNode,
    field: KdlField<'_>,
) -> Result<&'a mut KdlEntry, ConfigParseError> {
    let mut entries = node.entries_mut().iter_mut();
    match field {
        KdlField::Argument(position) => entries
            .filter(|entry| entry.name().is_none())
            .nth(position)
            .ok_or_else(|| refused(&format!("there is no argument at position {position}"))),
        KdlField::Property(name) => {
            let mut named = entries.by_ref().filter(|entry| {
                entry
                    .name()
                    .is_some_and(|property| property.value() == name)
            });
            match (named.next(), named.next()) {
                (Some(entry), None) => Ok(entry),
                (None, _) => Err(refused(&format!("there is no {name} property"))),
                _ => Err(refused(&format!("the {name} property is repeated"))),
            }
        }
    }
}
