//! 标准库 `string` 模块，提供不可变字符串的裁剪、大小写转换、查询、切分、替换、填充与数值解析操作。

use super::{clamp_slice_index, collect_char_list, expect_non_negative, expect_slice_index};
use crate::{
    Arity, Value,
    library::{BuiltinFunction, builtin},
    runtime::{Budget, Fault, RuntimeResult},
    vm::Context,
};

pub(super) static TRIM_FN: BuiltinFunction = builtin("string.trim", Arity::Exact(1), trim_fn);
pub(super) static TRIM_START_FN: BuiltinFunction = builtin("string.trim_start", Arity::Exact(1), trim_start_fn);
pub(super) static TRIM_END_FN: BuiltinFunction = builtin("string.trim_end", Arity::Exact(1), trim_end_fn);
pub(super) static UPPER_FN: BuiltinFunction = builtin("string.upper", Arity::Exact(1), upper_fn);
pub(super) static LOWER_FN: BuiltinFunction = builtin("string.lower", Arity::Exact(1), lower_fn);
pub(super) static HAS_PREFIX_FN: BuiltinFunction = builtin("string.has_prefix", Arity::Exact(2), has_prefix_fn);
pub(super) static HAS_SUFFIX_FN: BuiltinFunction = builtin("string.has_suffix", Arity::Exact(2), has_suffix_fn);
pub(super) static INDEX_FN: BuiltinFunction = builtin("string.index", Arity::Exact(2), index_fn);
pub(super) static LAST_INDEX_FN: BuiltinFunction = builtin("string.last_index", Arity::Exact(2), last_index_fn);
pub(super) static SLICE_FN: BuiltinFunction = builtin("string.slice", Arity::Range(2, 3), slice_fn);
pub(super) static SPLIT_FN: BuiltinFunction = builtin("string.split", Arity::Exact(2), split_fn);
pub(super) static LINE_LIST_FN: BuiltinFunction = builtin("string.line_list", Arity::Exact(1), line_list_fn);
pub(super) static CHAR_LIST_FN: BuiltinFunction = builtin("string.char_list", Arity::Exact(1), char_list_fn);
pub(super) static STRIP_PREFIX_FN: BuiltinFunction = builtin("string.strip_prefix", Arity::Exact(2), strip_prefix_fn);
pub(super) static STRIP_SUFFIX_FN: BuiltinFunction = builtin("string.strip_suffix", Arity::Exact(2), strip_suffix_fn);
pub(super) static REVERSE_FN: BuiltinFunction = builtin("string.reverse", Arity::Exact(1), reverse_fn);
pub(super) static REPLACE_FN: BuiltinFunction = builtin("string.replace", Arity::Range(3, 4), replace_fn);
pub(super) static REPEAT_FN: BuiltinFunction = builtin("string.repeat", Arity::Exact(2), repeat_fn);
pub(super) static PAD_START_FN: BuiltinFunction = builtin("string.pad_start", Arity::Range(2, 3), pad_start_fn);
pub(super) static PAD_END_FN: BuiltinFunction = builtin("string.pad_end", Arity::Range(2, 3), pad_end_fn);
pub(super) static TO_INT_FN: BuiltinFunction = builtin("string.to_int", Arity::Range(1, 2), to_int_fn);
pub(super) static TO_FLOAT_FN: BuiltinFunction = builtin("string.to_float", Arity::Exact(1), to_float_fn);

pub(super) static FUNCTION_LIST: &[&BuiltinFunction] = &[
    &TRIM_FN,
    &TRIM_START_FN,
    &TRIM_END_FN,
    &UPPER_FN,
    &LOWER_FN,
    &HAS_PREFIX_FN,
    &HAS_SUFFIX_FN,
    &INDEX_FN,
    &LAST_INDEX_FN,
    &SLICE_FN,
    &SPLIT_FN,
    &LINE_LIST_FN,
    &CHAR_LIST_FN,
    &STRIP_PREFIX_FN,
    &STRIP_SUFFIX_FN,
    &REVERSE_FN,
    &REPLACE_FN,
    &REPEAT_FN,
    &PAD_START_FN,
    &PAD_END_FN,
    &TO_INT_FN,
    &TO_FLOAT_FN,
];

fn expect_first_str<'a>(value: &'a Value, name: &str) -> RuntimeResult<&'a str> {
    expect_string_argument(value, name, "as first argument")
}

fn expect_string_argument<'a>(value: &'a Value, name: &str, role: &str) -> RuntimeResult<&'a str> {
    value.as_str().ok_or_else(|| Fault::runtime(format!("{name} expects a string {role}")))
}

fn trim_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    trim_with(context, &argument_list[0], str::trim)
}

fn trim_start_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    trim_with(context, &argument_list[0], str::trim_start)
}

fn trim_end_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    trim_with(context, &argument_list[0], str::trim_end)
}

fn trim_with(context: &mut Context<'_, '_>, value: &Value, operation: impl FnOnce(&str) -> &str) -> RuntimeResult<Value> {
    let text = expect_first_str(value, context.name)?;
    context.budget().check_byte(text.len())?;
    let result = operation(text);
    if result.len() == text.len() {
        Ok(value.clone())
    } else {
        Ok(result.into())
    }
}

fn upper_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], context.name)?;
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

fn lower_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], context.name)?;
    context.budget().check_byte(text.len())?;
    let output = text.to_lowercase();
    context.budget().check_byte(output.len())?;
    Ok(output.into())
}

// 前后缀的比较只按较短一方的字节数计费，生成结果的费用另计。
fn affix_argument<'a>(context: &mut Context<'_, '_>, argument_list: &'a [Value], role: &str) -> RuntimeResult<(&'a str, &'a str)> {
    let text = expect_first_str(&argument_list[0], context.name)?;
    let affix = expect_string_argument(&argument_list[1], context.name, role)?;
    context.budget().check_byte(affix.len().min(text.len()))?;
    Ok((text, affix))
}

fn has_prefix_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let (text, prefix) = affix_argument(context, argument_list, "prefix")?;
    Ok(text.starts_with(prefix).into())
}

fn has_suffix_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let (text, suffix) = affix_argument(context, argument_list, "suffix")?;
    Ok(text.ends_with(suffix).into())
}

fn index_with<'a>(
    context: &mut Context<'_, '_>,
    argument_list: &'a [Value],
    search: impl FnOnce(&'a str, &'a str) -> Option<usize>,
) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], context.name)?;
    let substring = expect_string_argument(&argument_list[1], context.name, "substring")?;
    context.budget().check_byte(text.len())?;
    context.budget().check_byte(substring.len())?;
    // Rust 返回字节偏移，脚本下标按 Unicode 标量计数。
    match search(text, substring) {
        Some(byte_index) => Ok((text[..byte_index].chars().count() as i64).into()),
        None => Ok(Value::NULL),
    }
}

fn index_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    index_with(context, argument_list, str::find)
}

fn last_index_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    index_with(context, argument_list, str::rfind)
}

fn slice_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], context.name)?;
    let (start_raw, end_raw) = expect_slice_index(argument_list, context.name)?;
    context.budget().check_byte(text.len())?;

    let magnitude = |index: i64| usize::try_from(index.unsigned_abs()).unwrap_or(usize::MAX);
    let (start, end) = match (start_raw < 0, end_raw.map(|end| end < 0)) {
        (false, None | Some(false)) => slice_boundary(text, magnitude(start_raw), end_raw.map(magnitude), false),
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
        let offset_iter = std::iter::once(byte_count).chain(text.char_indices().rev().map(|(byte, _)| byte));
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

fn boundary_pair(mut offset_iter: impl Iterator<Item = usize>, first: usize, last: Option<usize>, outer: usize) -> (usize, usize) {
    let Some(first_byte) = offset_iter.nth(first) else {
        return (outer, outer);
    };
    let last_byte = last.and_then(|last| offset_iter.nth(last - first - 1)).unwrap_or(outer);
    (first_byte, last_byte)
}

fn split_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], context.name)?;
    let separator = expect_string_argument(&argument_list[1], context.name, "separator")?;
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

fn line_list_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], context.name)?;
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

fn char_list_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], context.name)?;
    context.budget().check_byte(text.len())?;
    collect_char_list(context.budget(), text)
}

fn strip_with<'a>(
    context: &mut Context<'_, '_>,
    argument_list: &'a [Value],
    role: &str,
    strip: impl FnOnce(&'a str, &'a str) -> Option<&'a str>,
) -> RuntimeResult<Value> {
    let (text, affix) = affix_argument(context, argument_list, role)?;
    // 空前后缀和未命中都复用输入，只有实际截短时才为结果扣费。
    if !affix.is_empty()
        && let Some(rest) = strip(text, affix)
    {
        context.budget().check_byte(rest.len())?;
        return Ok(rest.into());
    }
    Ok(argument_list[0].clone())
}

fn strip_prefix_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    strip_with(context, argument_list, "prefix", str::strip_prefix)
}

fn strip_suffix_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    strip_with(context, argument_list, "suffix", str::strip_suffix)
}

fn reverse_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], context.name)?;
    context.budget().check_byte(text.len())?;
    if text.is_ascii() {
        let mut byte_buffer = text.as_bytes().to_vec();
        byte_buffer.reverse();
        return Ok(String::from_utf8(byte_buffer).expect("reversed ASCII is valid UTF-8").into());
    }
    let mut output = String::with_capacity(text.len());
    output.extend(text.chars().rev());
    Ok(output.into())
}

fn replace_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], context.name)?;
    let pattern = expect_string_argument(&argument_list[1], context.name, "search pattern")?;
    let replacement = expect_string_argument(&argument_list[2], context.name, "replacement")?;
    let limit = match argument_list.get(3) {
        Some(value) => {
            let count = expect_non_negative(value, context.name, "count")?;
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

    let mut match_iter = text.match_indices(pattern).map(|(start, _)| start).take(limit);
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
                Some(second) if pattern.len() == 1 && second - first <= DENSE_MATCH_BYTE => count_replacement(
                    &text[first..],
                    pattern.as_bytes()[0],
                    limit.min(match_limit.saturating_add(1)),
                ),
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

fn write_replacement(output: &mut String, text: &str, pattern_byte_count: usize, replacement: &str, start_iter: impl Iterator<Item = usize>) {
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
            let capacity = output.capacity().saturating_mul(2).min(byte_limit).max(result_byte_count);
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
        text.as_bytes().iter().fold(0, |count, &item| count + usize::from(item == byte))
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

fn repeat_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], context.name)?;
    let count_raw = expect_non_negative(&argument_list[1], context.name, "count")?;
    if count_raw == 0 || text.is_empty() {
        return Ok("".into());
    }
    let count = usize::try_from(count_raw).map_err(|_| Fault::limit("string byte limit exceeded"))?;
    let total_byte_count = text.len().checked_mul(count).ok_or_else(|| Fault::limit("string byte limit exceeded"))?;
    context.budget().check_byte(total_byte_count)?;
    if count == 1 {
        return Ok(argument_list[0].clone());
    }
    let mut output = string_buffer(total_byte_count)?;
    append_repeat(&mut output, text, count);
    Ok(output.into())
}

fn pad(context: &mut Context<'_, '_>, argument_list: &[Value], at_start: bool) -> RuntimeResult<Value> {
    let name = context.name;
    let text = expect_first_str(&argument_list[0], name)?;
    let width_raw = expect_non_negative(&argument_list[1], name, "width")?;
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

fn pad_start_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    pad(context, argument_list, true)
}

fn pad_end_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    pad(context, argument_list, false)
}

fn to_int_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], context.name)?;
    let radix = match argument_list.get(1) {
        Some(value) => {
            let raw_radix = value
                .as_i64()
                .ok_or_else(|| Fault::runtime("string.to_int expects an integer radix between 2 and 36"))?;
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

fn to_float_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let text = expect_first_str(&argument_list[0], context.name)?;
    context.budget().check_byte(text.len())?;
    match text.parse::<f64>() {
        Ok(number) if number.is_finite() => Ok(number.into()),
        _ => Ok(Value::NULL),
    }
}
