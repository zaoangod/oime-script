//! 列表、映射、字符串和整数范围的单变量及双变量迭代。

use std::sync::Arc;

use super::{Budget, Fault, RuntimeResult};
use crate::{
    IntRange, Value,
    value::{Collection, Data},
};

pub(crate) enum ValueIterator {
    List(Arc<Collection<Vec<Value>>>, usize),
    Text {
        text: Arc<str>,
        byte_offset: usize,
        char_index: usize,
    },
    MapKey(std::vec::IntoIter<Arc<str>>),
    MapEntry(std::vec::IntoIter<(Arc<str>, Value)>),
    Range {
        range: IntRange,
        next: Option<i64>,
        step_index: i64,
    },
}

fn advance_range(range: IntRange, current: i64) -> Option<i64> {
    if current == range.end {
        return None;
    }
    let next_value = if range.start <= range.end {
        current + 1
    } else {
        current - 1
    };
    (next_value != range.end || range.inclusive).then_some(next_value)
}

impl ValueIterator {
    pub fn new(value: Value, use_pair: bool, budget: &mut Budget<'_>) -> RuntimeResult<Self> {
        match value.data {
            Data::List(list) => Ok(Self::List(list, 0)),
            Data::String(text) => Ok(Self::Text {
                text,
                byte_offset: 0,
                char_index: 0,
            }),
            Data::Map(map) => {
                budget.check_item(map.len())?;
                if use_pair {
                    Ok(Self::MapEntry(
                        map.iter()
                            .map(|(key, value)| (key.clone(), value.clone()))
                            .collect::<Vec<_>>()
                            .into_iter(),
                    ))
                } else {
                    Ok(Self::MapKey(
                        map.keys().cloned().collect::<Vec<_>>().into_iter(),
                    ))
                }
            }
            Data::Range(range) => Ok(Self::Range {
                range,
                next: (range.start != range.end || range.inclusive).then_some(range.start),
                step_index: 0,
            }),
            _ => Err(Fault::runtime(format!(
                "cannot iterate {}",
                value.type_name()
            ))),
        }
    }
    pub fn next(&mut self) -> Option<Value> {
        match self {
            Self::List(list, index) => {
                let value = list.get(*index)?.clone();
                *index += 1;
                Some(value)
            }
            Self::Text {
                text, byte_offset, ..
            } => {
                let character = text[*byte_offset..].chars().next()?;
                *byte_offset += character.len_utf8();
                Some(Value::from_char(character))
            }
            Self::MapKey(key_iter) => key_iter.next().map(|key| Value::scalar(Data::String(key))),
            Self::MapEntry(_) => unreachable!("paired map iterator used in single-variable loop"),
            Self::Range { range, next, .. } => {
                let current = (*next)?;
                *next = advance_range(*range, current);
                Some(current.into())
            }
        }
    }
    pub fn next_pair(&mut self) -> Option<(Value, Value)> {
        match self {
            Self::List(list, index) => {
                let current = *index;
                let value = list.get(current)?.clone();
                *index += 1;
                Some(((current as i64).into(), value))
            }
            Self::Text {
                text,
                byte_offset,
                char_index,
            } => {
                let character = text[*byte_offset..].chars().next()?;
                let current = *char_index;
                *byte_offset += character.len_utf8();
                *char_index += 1;
                Some(((current as i64).into(), Value::from_char(character)))
            }
            Self::MapEntry(entry_iter) => entry_iter
                .next()
                .map(|(key, value)| (Value::scalar(Data::String(key)), value)),
            Self::MapKey(_) => unreachable!("single-variable map iterator used in paired loop"),
            Self::Range {
                range,
                next,
                step_index,
            } => {
                let current = (*next)?;
                let index = *step_index;
                *next = advance_range(*range, current);
                *step_index = step_index.saturating_add(1);
                Some((index.into(), current.into()))
            }
        }
    }
}
