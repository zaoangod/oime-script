//! 标准库 `string` 模块，提供不可变字符串的裁剪、大小写转换、查询、切分、替换、填充与数值解析操作。

use super::{build_module, clamp_slice_index, collect_char_list, expect_int};
use crate::{
    Arity, Value,
    library::BuiltinFunction,
    runtime::{Budget, Fault, RuntimeResult},
    vm::Context,
};

pub(crate) const NAME: &str = "string";

static TRIM: BuiltinFunction = BuiltinFunction {
    name: "string.trim",
    arity: Arity::Exact(1),
    call: trim,
};

static TRIM_START: BuiltinFunction = BuiltinFunction {
    name: "string.trim_start",
    arity: Arity::Exact(1),
    call: trim_start,
};

static TRIM_END: BuiltinFunction = BuiltinFunction {
    name: "string.trim_end",
    arity: Arity::Exact(1),
    call: trim_end,
};

static UPPER: BuiltinFunction = BuiltinFunction {
    name: "string.upper",
    arity: Arity::Exact(1),
    call: upper,
};

static LOWER: BuiltinFunction = BuiltinFunction {
    name: "string.lower",
    arity: Arity::Exact(1),
    call: lower,
};

static HAS_PREFIX: BuiltinFunction = BuiltinFunction {
    name: "string.has_prefix",
    arity: Arity::Exact(2),
    call: has_prefix,
};

static HAS_SUFFIX: BuiltinFunction = BuiltinFunction {
    name: "string.has_suffix",
    arity: Arity::Exact(2),
    call: has_suffix,
};

static INDEX: BuiltinFunction = BuiltinFunction {
    name: "string.index",
    arity: Arity::Exact(2),
    call: index,
};

static LAST_INDEX: BuiltinFunction = BuiltinFunction {
    name: "string.last_index",
    arity: Arity::Exact(2),
    call: last_index,
};

static SLICE: BuiltinFunction = BuiltinFunction {
    name: "string.slice",
    arity: Arity::Range(2, 3),
    call: slice,
};

static SPLIT: BuiltinFunction = BuiltinFunction {
    name: "string.split",
    arity: Arity::Exact(2),
    call: split,
};

static LINE_LIST: BuiltinFunction = BuiltinFunction {
    name: "string.line_list",
    arity: Arity::Exact(1),
    call: line_list,
};

static CHAR_LIST: BuiltinFunction = BuiltinFunction {
    name: "string.char_list",
    arity: Arity::Exact(1),
    call: char_list,
};

static STRIP_PREFIX: BuiltinFunction = BuiltinFunction {
    name: "string.strip_prefix",
    arity: Arity::Exact(2),
    call: strip_prefix,
};

static STRIP_SUFFIX: BuiltinFunction = BuiltinFunction {
    name: "string.strip_suffix",
    arity: Arity::Exact(2),
    call: strip_suffix,
};

static REVERSE: BuiltinFunction = BuiltinFunction {
    name: "string.reverse",
    arity: Arity::Exact(1),
    call: reverse,
};

static REPLACE: BuiltinFunction = BuiltinFunction {
    name: "string.replace",
    arity: Arity::Range(3, 4),
    call: replace,
};

static REPEAT: BuiltinFunction = BuiltinFunction {
    name: "string.repeat",
    arity: Arity::Exact(2),
    call: repeat,
};

static PAD_START: BuiltinFunction = BuiltinFunction {
    name: "string.pad_start",
    arity: Arity::Range(2, 3),
    call: pad_start,
};

static PAD_END: BuiltinFunction = BuiltinFunction {
    name: "string.pad_end",
    arity: Arity::Range(2, 3),
    call: pad_end,
};

static TO_INT: BuiltinFunction = BuiltinFunction {
    name: "string.to_int",
    arity: Arity::Range(1, 2),
    call: to_int,
};

static TO_FLOAT: BuiltinFunction = BuiltinFunction {
    name: "string.to_float",
    arity: Arity::Exact(1),
    call: to_float,
};

const MEMBER_LIST: &[(&str, &BuiltinFunction)] = &[
    ("trim", &TRIM),
    ("trim_start", &TRIM_START),
    ("trim_end", &TRIM_END),
    ("upper", &UPPER),
    ("lower", &LOWER),
    ("has_prefix", &HAS_PREFIX),
    ("has_suffix", &HAS_SUFFIX),
    ("index", &INDEX),
    ("last_index", &LAST_INDEX),
    ("slice", &SLICE),
    ("split", &SPLIT),
    ("line_list", &LINE_LIST),
    ("char_list", &CHAR_LIST),
    ("strip_prefix", &STRIP_PREFIX),
    ("strip_suffix", &STRIP_SUFFIX),
    ("reverse", &REVERSE),
    ("replace", &REPLACE),
    ("repeat", &REPEAT),
    ("pad_start", &PAD_START),
    ("pad_end", &PAD_END),
    ("to_int", &TO_INT),
    ("to_float", &TO_FLOAT),
];

pub(crate) fn module() -> Value {
    build_module(NAME, MEMBER_LIST)
}

fn expect_first_str<'a>(value: &'a Value, name: &str) -> RuntimeResult<&'a str> {
    value
        .as_str()
        .ok_or_else(|| Fault::runtime(format!("{name} expects a string as first argument")))
}

fn expect_string_argument<'a>(value: &'a Value, name: &str, role: &str) -> RuntimeResult<&'a str> {
    value
        .as_str()
        .ok_or_else(|| Fault::runtime(format!("{name} expects a string {role}")))
}

fn trim(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    trim_with(context, &argument_list[0], TRIM.name, str::trim)
}

fn trim_start(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    trim_with(context, &argument_list[0], TRIM_START.name, str::trim_start)
}

fn trim_end(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    trim_with(context, &argument_list[0], TRIM_END.name, str::trim_end)
}

fn trim_with(
    context: &mut Context<'_, '_>,
    value: &Value,
    name: &str,
    operation: impl FnOnce(&str) -> &str,
) -> RuntimeResult<Value> {
    let text = expect_first_str(value, name)?;
    context.budget().check_byte(text.len())?;
    let result = operation(text);
    if result.len() == text.len() {
        Ok(value.clone())
    } else {
        Ok(result.into())
    }
}

fn upper(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], "string.upper")?;
    context.budget().check_byte(text.len())?;
    if text.is_ascii() {
        context.budget().check_byte(text.len())?;
        return Ok(text.to_ascii_uppercase().into());
    }
    let byte_limit = context.budget().limit.max_string_byte;
    let mut output = String::with_capacity(text.len().min(byte_limit));
    for character in text.chars() {
        if character.is_ascii() {
            if output.len() == byte_limit {
                return Err(Fault::limit("string byte limit exceeded"));
            }
            output.push(character.to_ascii_uppercase());
            continue;
        }
        for uppercase_character in character.to_uppercase() {
            if output.len().saturating_add(uppercase_character.len_utf8()) > byte_limit {
                return Err(Fault::limit("string byte limit exceeded"));
            }
            output.push(uppercase_character);
        }
    }
    context.budget().check_byte(output.len())?;
    Ok(output.into())
}

fn lower(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], "string.lower")?;
    context.budget().check_byte(text.len())?;
    let output = text.to_lowercase();
    context.budget().check_byte(output.len())?;
    Ok(output.into())
}

fn has_prefix(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], "string.has_prefix")?;
    let prefix = expect_string_argument(&argument_list[1], "string.has_prefix", "prefix")?;
    context.budget().check_byte(prefix.len().min(text.len()))?;
    Ok(text.starts_with(prefix).into())
}

fn has_suffix(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], "string.has_suffix")?;
    let suffix = expect_string_argument(&argument_list[1], "string.has_suffix", "suffix")?;
    context.budget().check_byte(suffix.len().min(text.len()))?;
    Ok(text.ends_with(suffix).into())
}

fn index(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], "string.index")?;
    let substring = expect_string_argument(&argument_list[1], "string.index", "substring")?;
    context.budget().check_byte(text.len())?;
    context.budget().check_byte(substring.len())?;
    match text.find(substring) {
        Some(byte_index) => Ok((text[..byte_index].chars().count() as i64).into()),
        None => Ok(Value::NULL),
    }
}

fn last_index(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], "string.last_index")?;
    let substring = expect_string_argument(&argument_list[1], "string.last_index", "substring")?;
    context.budget().check_byte(text.len())?;
    context.budget().check_byte(substring.len())?;
    match text.rfind(substring) {
        Some(byte_index) => Ok((text[..byte_index].chars().count() as i64).into()),
        None => Ok(Value::NULL),
    }
}

fn slice(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], "string.slice")?;
    let start_raw = expect_int(
        &argument_list[1],
        "string.slice expects integer start index",
    )?;
    let end_raw = argument_list
        .get(2)
        .map(|value| expect_int(value, "string.slice expects integer end index"))
        .transpose()?;
    context.budget().check_byte(text.len())?;

    let magnitude = |index: i64| usize::try_from(index.unsigned_abs()).unwrap_or(usize::MAX);
    let (start, end) = match (start_raw < 0, end_raw.map(|end| end < 0)) {
        (false, None | Some(false)) => {
            slice_boundary(text, magnitude(start_raw), end_raw.map(magnitude), false)
        }
        (true, None | Some(true)) => slice_boundary(
            text,
            end_raw.map_or(0, magnitude),
            Some(magnitude(start_raw)),
            true,
        ),
        _ => {
            // 端点来自两侧时先求总标量数，再从距离较短的一侧定位。
            let scalar_count = text.chars().count();
            let start = clamp_slice_index(start_raw, scalar_count);
            let end = clamp_slice_index(end_raw.expect("mixed signs require an end"), scalar_count);
            if start >= end || scalar_count == text.len() {
                (start, end)
            } else if end <= scalar_count - start {
                slice_boundary(text, start, Some(end), false)
            } else {
                slice_boundary(text, scalar_count - end, Some(scalar_count - start), true)
            }
        }
    };
    if start >= end {
        return Ok("".into());
    }
    if start == 0 && end == text.len() {
        return Ok(argument_list[0].clone());
    }
    Ok(text[start..end].into())
}

// first 和 last 都是从同一侧数起的标量距离。
fn slice_boundary(text: &str, first: usize, last: Option<usize>, from_end: bool) -> (usize, usize) {
    if last.is_some_and(|last| first >= last) {
        return (0, 0);
    }
    let byte_count = text.len();
    let probe = last.unwrap_or(first).min(byte_count);
    let byte_slice = text.as_bytes();
    if from_end {
        if byte_slice[byte_count - probe..].is_ascii() {
            return (byte_count - probe, byte_count - first.min(byte_count));
        }
        let offset_iter =
            std::iter::once(byte_count).chain(text.char_indices().rev().map(|(byte, _)| byte));
        let (end, start) = boundary_pair(offset_iter, first, last, 0);
        (start, end)
    } else {
        if byte_slice[..probe].is_ascii() {
            return (first.min(byte_count), last.map_or(byte_count, |_| probe));
        }
        boundary_pair(
            text.char_indices().map(|(byte, _)| byte),
            first,
            last,
            byte_count,
        )
    }
}

fn boundary_pair(
    mut offset_iter: impl Iterator<Item = usize>,
    first: usize,
    last: Option<usize>,
    outer: usize,
) -> (usize, usize) {
    let Some(first_byte) = offset_iter.nth(first) else {
        return (outer, outer);
    };
    let last_byte = last
        .and_then(|last| offset_iter.nth(last - first - 1))
        .unwrap_or(outer);
    (first_byte, last_byte)
}

fn split(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], "string.split")?;
    let separator = expect_string_argument(&argument_list[1], "string.split", "separator")?;
    context.budget().check_byte(text.len())?;
    context.budget().check_byte(separator.len())?;
    if separator.is_empty() {
        return collect_char_list(context.budget(), text);
    }

    collect_string_part(
        context.budget(),
        &argument_list[0],
        text.len(),
        text.split(separator),
    )
}

fn line_list(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], "string.line_list")?;
    context.budget().check_byte(text.len())?;
    collect_string_part(
        context.budget(),
        &argument_list[0],
        text.len(),
        text.lines(),
    )
}

fn collect_string_part<'a>(
    budget: &mut Budget<'_>,
    original: &Value,
    text_len: usize,
    part_iter: impl Iterator<Item = &'a str>,
) -> RuntimeResult<Value> {
    let max_len = budget.limit.max_collection_len;
    let mut output = Vec::new();
    for part in part_iter {
        if output.len() >= max_len {
            return Err(Fault::limit("collection length limit exceeded"));
        }
        budget.charge(1)?;
        // split 的分隔符非空，lines 会去除行尾。完整原文只能是唯一一项。
        if part.len() == text_len {
            return Ok(Value::from(vec![original.clone()]));
        }
        output.push(part.into());
    }
    Ok(output.into())
}

fn char_list(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], "string.char_list")?;
    context.budget().check_byte(text.len())?;
    collect_char_list(context.budget(), text)
}

fn strip_prefix(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], "string.strip_prefix")?;
    let prefix = expect_string_argument(&argument_list[1], "string.strip_prefix", "prefix")?;
    context.budget().check_byte(prefix.len().min(text.len()))?;
    if prefix.is_empty() {
        return Ok(argument_list[0].clone());
    }
    match text.strip_prefix(prefix) {
        Some(rest) => {
            context.budget().check_byte(rest.len())?;
            Ok(rest.into())
        }
        None => Ok(argument_list[0].clone()),
    }
}

fn strip_suffix(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], "string.strip_suffix")?;
    let suffix = expect_string_argument(&argument_list[1], "string.strip_suffix", "suffix")?;
    context.budget().check_byte(suffix.len().min(text.len()))?;
    if suffix.is_empty() {
        return Ok(argument_list[0].clone());
    }
    match text.strip_suffix(suffix) {
        Some(rest) => {
            context.budget().check_byte(rest.len())?;
            Ok(rest.into())
        }
        None => Ok(argument_list[0].clone()),
    }
}

fn reverse(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], "string.reverse")?;
    context.budget().check_byte(text.len())?;
    if text.is_ascii() {
        let mut byte_buffer = text.as_bytes().to_vec();
        byte_buffer.reverse();
        return Ok(String::from_utf8(byte_buffer)
            .expect("reversed ASCII is valid UTF-8")
            .into());
    }
    let mut output = String::with_capacity(text.len());
    output.extend(text.chars().rev());
    Ok(output.into())
}

fn replace(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], "string.replace")?;
    let pattern = expect_string_argument(&argument_list[1], "string.replace", "search pattern")?;
    let replacement = expect_string_argument(&argument_list[2], "string.replace", "replacement")?;
    let limit = match argument_list.get(3) {
        Some(value) => {
            let count = expect_int(value, "string.replace expects a non-negative integer count")?;
            if count < 0 {
                return Err(Fault::runtime(
                    "string.replace expects a non-negative integer count",
                ));
            }
            usize::try_from(count).unwrap_or(usize::MAX)
        }
        None => usize::MAX,
    };
    if pattern.is_empty() {
        return Err(Fault::runtime("string.replace pattern must not be empty"));
    }

    context.budget().check_byte(text.len())?;
    context.budget().check_byte(pattern.len())?;
    context.budget().check_byte(replacement.len())?;
    if limit == 0 {
        return Ok(argument_list[0].clone());
    }

    let mut match_iter = text
        .match_indices(pattern)
        .map(|(start, _)| start)
        .take(limit);
    let Some(first) = match_iter.next() else {
        return Ok(argument_list[0].clone());
    };

    let budget = context.budget();
    if pattern.len() == 1 && replacement.len() == 1 && limit >= text.len() - first {
        budget.check_byte(text.len())?;
        return Ok(text.replace(pattern, replacement).into());
    }
    const DENSE_MATCH_BYTE: usize = 32;
    let mut dense_byte = None;
    let mut second = None;
    let total_byte_count = match replacement.len().checked_sub(pattern.len()) {
        Some(0) => Some(text.len()),
        Some(growth) => {
            let byte_limit = budget.limit.max_string_byte;
            let match_limit = (byte_limit - text.len()) / growth;
            if match_limit == 0 {
                return Err(Fault::limit("string byte limit exceeded"));
            }
            second = match_iter.next();
            let count = match second {
                None => 1,
                Some(second) if pattern.len() == 1 && second - first <= DENSE_MATCH_BYTE => {
                    count_replacement(
                        &text[first..],
                        pattern.as_bytes()[0],
                        limit.min(match_limit.saturating_add(1)),
                    )
                }
                Some(_) => {
                    // 在多字节或稀疏匹配时单次扫描，按已知增长量扩充缓冲区。
                    return grow_replacement(
                        budget,
                        text,
                        pattern.len(),
                        replacement,
                        growth,
                        std::iter::once(first).chain(second).chain(match_iter),
                    )
                    .map(Into::into);
                }
            };
            if count > match_limit {
                return Err(Fault::limit("string byte limit exceeded"));
            }
            if let [byte] = pattern.as_bytes()
                && count > 1
                && count >= (text.len() - first).div_ceil(DENSE_MATCH_BYTE)
            {
                dense_byte = Some((*byte, count));
            }
            Some(text.len() + growth * count)
        }
        // 缩短结果时先写入实际内容，避免按原文大小预留。
        None => None,
    };
    let mut output = if let Some(byte_count) = total_byte_count {
        budget.check_byte(byte_count)?;
        string_buffer(byte_count)?
    } else {
        String::new()
    };

    if let Some((byte, count)) = dense_byte {
        // ASCII 匹配总在 UTF-8 边界，密集匹配时可直接遍历字节。
        let start_iter = dense_byte_offset(&text.as_bytes()[first..], byte)
            .take(count)
            .map(|offset| first + offset);
        write_replacement(&mut output, text, 1, replacement, start_iter);
    } else {
        write_replacement(
            &mut output,
            text,
            pattern.len(),
            replacement,
            std::iter::once(first).chain(second).chain(match_iter),
        );
    }
    if let Some(byte_count) = total_byte_count {
        debug_assert_eq!(output.len(), byte_count);
    } else {
        budget.check_byte(output.len())?;
    }
    Ok(output.into())
}

fn dense_byte_offset(byte_slice: &[u8], needle: u8) -> impl Iterator<Item = usize> + '_ {
    const LOW_BIT: u64 = u64::from_le_bytes([0x7f; 8]);
    const HIGH_BIT: u64 = u64::from_le_bytes([0x80; 8]);
    let needle_word = u64::from_le_bytes([needle; 8]);
    let (block_slice, tail) = byte_slice.as_chunks::<8>();
    let tail_start = byte_slice.len() - tail.len();
    block_slice
        .iter()
        .enumerate()
        .flat_map(move |(index, block)| {
            let difference = u64::from_le_bytes(*block) ^ needle_word;
            // 每个字节独立求零值标记。低 7 位相加时不会向相邻字节进位。
            let mut match_mask = !(((difference & LOW_BIT) + LOW_BIT) | difference) & HIGH_BIT;
            std::iter::from_fn(move || {
                if match_mask == 0 {
                    return None;
                }
                let offset = match_mask.trailing_zeros() as usize / 8;
                match_mask &= match_mask - 1;
                Some(index * 8 + offset)
            })
        })
        .chain(
            tail.iter()
                .enumerate()
                .filter_map(move |(offset, &byte)| (byte == needle).then_some(tail_start + offset)),
        )
}

fn write_replacement(
    output: &mut String,
    text: &str,
    pattern_byte_count: usize,
    replacement: &str,
    start_iter: impl Iterator<Item = usize>,
) {
    let mut last_end = 0;
    for start in start_iter {
        output.push_str(&text[last_end..start]);
        output.push_str(replacement);
        last_end = start + pattern_byte_count;
    }
    output.push_str(&text[last_end..]);
}

fn grow_replacement(
    budget: &mut Budget<'_>,
    text: &str,
    pattern_byte_count: usize,
    replacement: &str,
    growth: usize,
    start_iter: impl Iterator<Item = usize>,
) -> RuntimeResult<String> {
    let byte_limit = budget.limit.max_string_byte;
    let mut result_byte_count = text.len();
    let mut output = String::new();
    let mut last_end = 0;
    for start in start_iter {
        if growth > byte_limit - result_byte_count {
            return Err(Fault::limit("string byte limit exceeded"));
        }
        result_byte_count += growth;
        if result_byte_count > output.capacity() {
            let capacity = output
                .capacity()
                .saturating_mul(2)
                .min(byte_limit)
                .max(result_byte_count);
            output
                .try_reserve_exact(capacity - output.len())
                .map_err(|_| Fault::limit("string byte limit exceeded"))?;
        }
        output.push_str(&text[last_end..start]);
        output.push_str(replacement);
        last_end = start + pattern_byte_count;
    }
    budget.check_byte(result_byte_count)?;
    output.push_str(&text[last_end..]);
    Ok(output)
}

fn count_replacement(text: &str, byte: u8, limit: usize) -> usize {
    if limit >= text.len() {
        text.as_bytes()
            .iter()
            .fold(0, |count, &item| count + usize::from(item == byte))
    } else {
        text.matches(char::from(byte)).take(limit).count()
    }
}

fn string_buffer(total_byte_count: usize) -> RuntimeResult<String> {
    let mut output = String::new();
    output
        .try_reserve_exact(total_byte_count)
        .map_err(|_| Fault::limit("string byte limit exceeded"))?;
    Ok(output)
}

// 在已预留的缓冲区内成倍复制完整的重复单元，保持 UTF-8 边界。
fn append_repeat(output: &mut String, text: &str, count: usize) {
    if count == 0 {
        return;
    }
    let start = output.len();
    output.push_str(text);
    let mut copy_count = 1;
    while copy_count < count {
        let extra_copy_count = copy_count.min(count - copy_count);
        output.extend_from_within(start..start + extra_copy_count * text.len());
        copy_count += extra_copy_count;
    }
}

fn repeat(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], "string.repeat")?;
    let count_raw = expect_int(
        &argument_list[1],
        "string.repeat expects a non-negative integer count",
    )?;
    if count_raw < 0 {
        return Err(Fault::runtime(
            "string.repeat expects a non-negative integer count",
        ));
    }
    if count_raw == 0 || text.is_empty() {
        return Ok("".into());
    }
    let count =
        usize::try_from(count_raw).map_err(|_| Fault::limit("string byte limit exceeded"))?;
    let total_byte_count = text
        .len()
        .checked_mul(count)
        .ok_or_else(|| Fault::limit("string byte limit exceeded"))?;
    context.budget().check_byte(total_byte_count)?;
    if count == 1 {
        return Ok(argument_list[0].clone());
    }
    let mut output = string_buffer(total_byte_count)?;
    append_repeat(&mut output, text, count);
    Ok(output.into())
}

fn pad(
    context: &mut Context<'_, '_>,
    argument_list: &[Value],
    name: &str,
    at_start: bool,
) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], name)?;
    let width_raw = argument_list[1]
        .as_i64()
        .filter(|&width| width >= 0)
        .ok_or_else(|| Fault::runtime(format!("{name} expects a non-negative integer width")))?;
    let fill = match argument_list.get(2) {
        Some(value) => expect_string_argument(value, name, "fill")?,
        None => " ",
    };
    if fill.is_empty() {
        return Err(Fault::runtime(format!("{name} fill must not be empty")));
    }

    context.budget().check_byte(text.len())?;
    context.budget().check_byte(fill.len())?;
    let current_width = text.chars().count();
    let target_width = usize::try_from(width_raw).unwrap_or(usize::MAX);
    if target_width <= current_width {
        return Ok(argument_list[0].clone());
    }

    let padding_width = target_width - current_width;
    let fill_width = fill.chars().count();
    let repeat_count = padding_width / fill_width;
    let remainder_width = padding_width % fill_width;
    let remainder_byte_count: usize = fill.chars().take(remainder_width).map(char::len_utf8).sum();
    let padding_byte_count = repeat_count
        .checked_mul(fill.len())
        .and_then(|byte_count| byte_count.checked_add(remainder_byte_count))
        .ok_or_else(|| Fault::limit("string byte limit exceeded"))?;
    let total_byte_count = text
        .len()
        .checked_add(padding_byte_count)
        .ok_or_else(|| Fault::limit("string byte limit exceeded"))?;
    context.budget().check_byte(total_byte_count)?;

    let mut output = string_buffer(total_byte_count)?;
    if !at_start {
        output.push_str(text);
    }
    append_repeat(&mut output, fill, repeat_count);
    if remainder_width > 0 {
        output.push_str(&fill[..remainder_byte_count]);
    }
    if at_start {
        output.push_str(text);
    }
    debug_assert_eq!(output.len(), total_byte_count);
    Ok(output.into())
}

fn pad_start(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    pad(context, argument_list, "string.pad_start", true)
}

fn pad_end(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    pad(context, argument_list, "string.pad_end", false)
}

fn to_int(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], "string.to_int")?;
    let radix = match argument_list.get(1) {
        Some(value) => {
            let raw_radix = expect_int(
                value,
                "string.to_int expects an integer radix between 2 and 36",
            )?;
            if !(2..=36).contains(&raw_radix) {
                return Err(Fault::runtime(
                    "string.to_int radix must be between 2 and 36",
                ));
            }
            raw_radix as u32
        }
        None => 10,
    };
    context.budget().check_byte(text.len())?;
    match i64::from_str_radix(text, radix) {
        Ok(number) => Ok(number.into()),
        Err(_) => Ok(Value::NULL),
    }
}

fn to_float(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], "string.to_float")?;
    context.budget().check_byte(text.len())?;
    match text.parse::<f64>() {
        Ok(number) if number.is_finite() => Ok(number.into()),
        _ => Ok(Value::NULL),
    }
}
