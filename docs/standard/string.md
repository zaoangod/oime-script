# 标准库 `string`

通过 `import string;`（或 `import string as s;`）导入。提供不可变字符串的裁剪、大小写转换、查询、切分、替换、填充与数值解析函数。

## 通用约定

- **不可变值语义**：所有变换函数均返回新字符串而不修改原值；首参统一为待处理的 `String`，适合与 `|>` + `$` 管道组合。
- 下标、切片和填充宽度以 Unicode 标量为单位，与 `length(s)` 和 `s[i]` 一致。字符串 `'e\u{301}'` 由字母 `e` 和一个组合重音符构成，因此 `length('e\u{301}')` 返回 `2`。
- `slice` 的两个端点从同一侧计数时，只需从该侧定位到最远的端点。切片仍按输入字节数扣除步数。
- `slice` 先换算负下标并裁剪到有效范围，再比较起点和终点。`string.slice("abcd", 1, -1)` 得到 `"bc"`。
- `upper` 逐字节转换纯 ASCII 输入。混合文本中的 ASCII 字符直接转为大写，其他字符按 Unicode 大写规则转换。输入和结果分别按字节数计费。
- `char_list` 和空分隔符的 `split` 复用 ASCII 单字符字符串的存储。混合文本仍按 Unicode 标量拆分，每个结果元素都计入列表限额与执行预算。
- 非空分隔符的 `split` 与 `line_list` 在结果只有完整原字符串这一项时复用其存储，该项仍计入列表限额与执行预算。
- `repeat`、`pad_start` 和 `pad_end` 在生成文本前检查输出字节数。如果无法预留所需的输出缓冲区，返回 `Limit` 错误。
- 即使宽度已经足够，`pad_start` 和 `pad_end` 也会检查 `fill` 是否为非空字符串。`replace` 的 `count` 为零时同样要求 `pattern` 非空。
- `replace` 对等长替换和密集的 ASCII 单字节匹配可按结果大小预留缓冲区。其他扩容场景在写入前按已匹配的增长量检查字节上限，匹配计数遵守替换次数限制。未命中或次数为零时复用原字符串。
- **未找到或解析失败返回 `null`**：`index`、`last_index` 未匹配，以及 `to_int`、`to_float` 解析失败或溢出时统一返回 `null`（不返回 `-1` 或抛错）；由于 `0` / `0.0` 为真、`null` 为假，可直接配合 `if (index)` 或 `|> $ || fallback` 使用。
- **预算与上限**：所有操作均计入当前 `Budget`，并严格遵守 `max_string_byte` 与 `max_collection_len`（对可能放大的操作如 `repeat`、`pad_start`、`pad_end`、`replace`、`upper`、`lower` 均做字节上限校验）。

---

## 裁剪与大小写

| 调用                   | 参数 | 返回     | 说明                                                                     |
|------------------------|------|----------|--------------------------------------------------------------------------|
| `string.trim(s)`       | `1`  | `String` | 去除首尾 Unicode 空白字符（含空格、`\t`、`\r`、`\n`、全角空格等）        |
| `string.trim_start(s)` | `1`  | `String` | 仅去除开头 Unicode 空白字符                                              |
| `string.trim_end(s)`   | `1`  | `String` | 仅去除末尾 Unicode 空白字符                                              |
| `string.upper(s)`      | `1`  | `String` | 转为 Unicode 大写（受 `max_string_byte` 限制）                           |
| `string.lower(s)`      | `1`  | `String` | 转为 Unicode 小写（支持希腊词尾西格玛等规则，受 `max_string_byte` 限制） |

## 查询与判断

用 `substring in s` 判断字符串是否包含子串，无需导入模块。空串总能匹配。

| 调用                           | 参数 | 返回          | 说明                                                                                              |
|--------------------------------|------|---------------|---------------------------------------------------------------------------------------------------|
| `string.has_prefix(s, prefix)` | `2`  | `Bool`        | 判断 `s` 是否以 `prefix` 开头                                                                     |
| `string.has_suffix(s, suffix)` | `2`  | `Bool`        | 判断 `s` 是否以 `suffix` 结尾                                                                     |
| `string.index(s, substring)`         | `2`  | `Int \| Null` | 返回 `substring` 首次出现的 0 起始 Unicode 标量下标；未找到返回 `null`（空 `substring` 返回 `0`）             |
| `string.last_index(s, substring)`    | `2`  | `Int \| Null` | 返回 `substring` 最后一次出现的 0 起始 Unicode 标量下标；未找到返回 `null`（空 `substring` 返回 `length(s)`） |

## 切片、拆分与提取

| 调用                             | 参数    | 返回     | 说明                                                                                                                                      |
|----------------------------------|---------|----------|-------------------------------------------------------------------------------------------------------------------------------------------|
| `string.slice(s, start[, end])`  | `2..=3` | `String` | 按 Unicode 标量取半开区间 `[start, end)`，换算并裁剪后若 `start >= end` 返回 `''`；省略 `end` 切至末尾                                    |
| `string.split(s, separator)`           | `2`     | `List`   | 非空分隔符保留空字段，例如 `string.split('a,,', ',')` 返回 `['a', '', '']`。空分隔符按 Unicode 标量拆分，`string.split('', '')` 返回 `[]` |
| `string.line_list(s)`            | `1`     | `List`   | 按行拆分，同时兼容 `\n` 与 `\r\n` 并去掉行尾换行符；空字符串返回 `[]`，末尾单个换行不产生额外空行                                         |
| `string.char_list(s)`            | `1`     | `List`   | 按 Unicode 标量拆分为单字符字符串列表（空字符串返回 `[]`）                                                                                |
| `string.strip_prefix(s, prefix)` | `2`     | `String` | 若以 `prefix` 开头则移除一次前缀，否则原样返回                                                                                            |
| `string.strip_suffix(s, suffix)` | `2`     | `String` | 若以 `suffix` 结尾则移除一次后缀，否则原样返回                                                                                            |
| `string.reverse(s)`              | `1`     | `String` | 按 Unicode 标量反转字符串                                                                                                                 |

纯 ASCII 输入的 `reverse` 可以直接反转字节。混合文本仍按 Unicode 标量反转。

## 替换、重复与填充

| 调用                                   | 参数    | 返回     | 说明                                                                                                                  |
|----------------------------------------|---------|----------|-----------------------------------------------------------------------------------------------------------------------|
| `string.replace(s, pattern, replacement[, count])` | `3..=4` | `String` | 非重叠替换子串 `pattern` 为 `replacement`；省略 `count` 替换全部，传入非负整数 `count` 时最多替换前 `count` 处（`pattern` 不能为空） |
| `string.repeat(s, n)`                  | `2`     | `String` | 将 `s` 重复 `n` 次（`n` 须为非负整数；先检查目标字节数再分配）                                                        |
| `string.pad_start(s, width[, fill])`   | `2..=3` | `String` | 左侧补齐至至少 `width` 个 Unicode 标量。默认用空格 `' '`，也可给出非空的 `fill`，按需循环并截取                       |
| `string.pad_end(s, width[, fill])`     | `2..=3` | `String` | 右侧补齐至 `width` 个 Unicode 标量；规则同 `pad_start`                                                                |

## 数值解析

| 调用                        | 参数    | 返回            | 说明                                                                                                                        |
|-----------------------------|---------|-----------------|-----------------------------------------------------------------------------------------------------------------------------|
| `string.to_int(s[, radix])` | `1..=2` | `Int \| Null`   | 将字符串按 `radix`（默认 `10`，范围 `2..=36`）解析为 `i64`；不隐式裁剪空白，也不自动去 `0x` 前缀；格式非法或溢出返回 `null` |
| `string.to_float(s)`        | `1`     | `Float \| Null` | 解析十进制或科学计数法浮点数；不隐式裁剪空白，拒绝 `NaN`、`inf`、`Infinity` 及溢出，失败统一返回 `null`                     |

---

字符串解析接受一些源码数字字面量不支持的写法。`to_int` 可以解析正负号和前导零，`to_float` 还可以解析科学计数法。要允许首尾空白，先调用 `string.trim`。

```text
import string;
return [
  string.to_int('+007'),
  string.to_int('-ff', 16),
  string.to_float('1.25e2'),
  string.to_int(' 42 '),
  string.to_int(' 42 ' |> string.trim($)),
];
# => [7, -255, 125.0, null, 42]
```

## 示例

```text
import list;
import string;

# 文本清洗与 list 管道组合
tag_text = "  Rust,  oime-script , , 🦀  "
  |> string.split($, ',')
  |> list.map($, (tag) => tag |> string.trim($) |> string.lower($))
  |> list.filter($, (tag) => length(tag) > 0)
  |> list.join($, ' | ');

# 十六进制解析与默认值回退（0 为真、null 为假）
port = "  0x1f90  "
  |> string.trim($)
  |> string.strip_prefix($, '0x')
  |> string.to_int($, 16)
  |> $ || 80;

# Unicode 标量切片、反转与编号补齐
code = '42' |> string.pad_start($, 5, '0');
middle = string.slice('a🦀界x', 1, 3);
reverse_text = string.reverse('a🦀界');

return [tag_text, port, code, middle, reverse_text];
# => ['rust | oime-script | 🦀', 8080, '00042', '🦀界', '界🦀a']
```

## 错误与限制说明

- `slice` 的下标必须是整数。`replace` 的匹配串和 `pad_start` / `pad_end` 的填充串必须非空。替换次数、重复次数和填充宽度必须是非负整数。`to_int` 的进制必须是 `2..=36` 的整数。传入类型或参数值不符时会产生 `Runtime` 错误。
- **限额错误（`ErrorKind::Limit`）**：结果字符串超过 `max_string_byte`（`repeat` / `pad_*` / `replace` / `upper` / `lower` 均受检）、`split` / `line_list` / `char_list` 结果元素数超过 `max_collection_len`，或累计工作量超过 `max_step`。

---

返回：[标准库总览](README.md) · [脚本语法参考](../syntax.md)
