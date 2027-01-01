# 标准库 `map`

通过 `import map;`（或 `import map as m;`）导入。提供不可变映射的构造、查询、增删合并、筛选与变换函数。

## 通用约定

- **不可变值语义**：所有修改与变换函数均返回新映射而不修改原映射，键始终按 UTF-8 字典序排列。
- 当 `m` 独占存储时，`m = map.set(m, key, value)` 可以复用映射。每次更新仍按结果键数扣费。需要一次构造多个键时，可用 `map.from(pair_list)`。
- `map.merge(a, b)` 校验两个映射后，先按 `b` 的键数扣除遍历所需的步数。若步数不足，直接返回 `Limit`。随后按合并结果的键数扣费。右侧的键数达到左侧两倍时，可以复制右侧映射，再合入左侧条目。
- `map.omit(m, key_list)` 排除少量键时复制原映射，再逐个删除请求的不同键。扣费包含请求的键及其字节数、原映射和结果映射的键数。
- `map.pick` 和 `map.omit` 都忽略缺失键。重复请求同一个键只影响一次结果，但每次请求都要检查键类型并按键的字节数扣费。
- **首参统一为映射**：除 `map.from(source)` 外，所有函数均将 `Map` 作为第一个参数，适合与 `|>` + `$` 管道组合。
- **高阶回调**：`map.filter` 与 `map.transform` 按键字典序依次调用回调，统一传入双参 `(k, v)`（与 `for (k, v in m)` 一致；不关心键时可写作 `(_, v) => ...`）；谓词按语言统一真值规则判断；回调出错时保留完整脚本调用栈。
- 即使映射为空，回调也必须是函数。只有实际传入键值对时才检查回调的参数个数。
- **预算与上限**：所有操作均计入当前 `Budget`，并遵守 `max_collection_len` 与 `max_string_byte`。脚本回调占用 `max_call_depth` 中的一帧。内置调用单独计数，最多同时活跃 64 层。

---

## 构造与转换

| 调用                | 参数 | 返回   | 说明                                                                                                                      |
|---------------------|------|--------|---------------------------------------------------------------------------------------------------------------------------|
| `map.from(source)`  | `1`  | `Map`  | 接受 `Map`（原样返回）或 `[[key, value], ...]` 键值对列表（每项须为长度 2 的 `List` 且键为 `String`，重复键后者覆盖前者） |
| `map.key_list(m)`   | `1`  | `List` | 按字典序返回所有键（`String`）列表                                                                                        |
| `map.value_list(m)` | `1`  | `List` | 按键字典序返回所有值列表                                                                                                  |
| `map.entry_list(m)` | `1`  | `List` | 按键字典序返回 `[[key, value], ...]` 列表（可送入 `list` 管道后再用 `map.from` 还原）                                     |

## 查询

用 `key in m` 判断映射中是否存在字符串键 `key`，无需导入模块。即使对应的值为 `null` 或 `false`，结果也为 `true`。

| 调用                         | 参数    | 返回    | 说明                                                                              |
|------------------------------|---------|---------|-----------------------------------------------------------------------------------|
| `map.get(m, key[, default])` | `2..=3` | `Value` | 安全读取键 `key`；仅在键缺失时返回 `default`（省略时返回 `null`），不报缺失键错误 |

键对应的值可以是 `false` 或 `null`，`map.get` 会原样返回该值。即使键存在，第三个实参的表达式也会在调用前求值。若只想在缺键时计算默认值，可先用 `key in m` 判断。

```text
import map;

config = {logging: false, label: null};
return [
  map.get(config, 'logging', true),
  map.get(config, 'label', 'default'),
  map.get(config, 'theme', 'light'),
];
# => [false, null, 'light']
```

映射字面量不能重复写同一个键。把键值对列表传给 `map.from` 时，后面的值会覆盖前面的值。

```text
import map;
entry_map = map.from([['b', 1], ['a', 2], ['b', 3]]);
return [map.entry_list(entry_map), map.pick(entry_map, ['b', 'b', 'missing'])];
# => [[['a', 2], ['b', 3]], {b: 3}]
```

## 增删与合并

| 调用                     | 参数 | 返回  | 说明                                                    |
|--------------------------|------|-------|---------------------------------------------------------|
| `map.set(m, key, value)` | `3`  | `Map` | 返回设置或更新 `key` 后的新映射                         |
| `map.remove(m, key)`     | `2`  | `Map` | 返回移除 `key` 后的新映射；键不存在时原样返回不报错     |
| `map.merge(a, b)`        | `2`  | `Map` | 合并两组顶层键。同名键使用 `b` 中的整个值，包括嵌套映射 |

## 筛选与变换

| 调用                  | 参数 | 返回  | 说明                                                                   |
|-----------------------|------|-------|------------------------------------------------------------------------|
| `map.pick(m, key_list)`   | `2`  | `Map` | 按 `key_list`（`String` 列表）白名单提取存在的键组成新映射，不存在的键忽略 |
| `map.omit(m, key_list)`   | `2`  | `Map` | 按 `key_list`（`String` 列表）黑名单排除对应键组成新映射，不存在的键忽略   |
| `map.filter(m, predicate)` | `2`  | `Map` | 按键字典序调用 `predicate(k, v)`，保留返回真值的键值对                      |
| `map.transform(m, f)` | `2`  | `Map` | 保持键不变，按键字典序调用 `f(k, v)` 生成新值并构成新映射              |

---

## 示例

```text
import list;
import map;

# 配置合并、剔除与链式更新
default_config = {theme: 'light', lang: 'zh', debug: false};
config = default_config
  |> map.merge($, {theme: 'dark', extra: 1})
  |> map.omit($, ['extra'])
  |> map.set($, 'font_size', 16);

# 筛选与值变换
score_map = {a: 50, b: 85, c: 92};
pass_map = score_map
  |> map.filter($, (name, score) => score >= 60)
  |> map.transform($, (name, score) => name + '=' + to_string(score));

# 通过 entry_list + list 管道往返转换
filter_result = {c: 3, a: 1, b: 2}
  |> map.entry_list($)
  |> list.filter($, (entry) => entry[1] >= 2)
  |> map.from($);

return [map.get(config, 'theme'), 'extra' in config, pass_map, filter_result];
# => ['dark', false, {b: 'b=85', c: 'c=92'}, {b: 2, c: 3}]
```

## 错误与限制说明

- **运行错误（`ErrorKind::Runtime`）**：传入了函数不支持的集合类型、键非 `String`、`from` 元素非长度为 2 的 `[String, Value]` 列表、`pick` / `omit` 键列表非 `List` 或含非字符串项、`filter` / `transform` 回调不可调用（空映射也会校验）。
- **限额错误（`ErrorKind::Limit`）**：结果条目数超过 `max_collection_len`、键字节数超过 `max_string_byte`、累计工作量超过 `max_step`、高阶回调递归超过调用深度限制，或 `entry_list` 导致值嵌套深度超过 64。

---

返回：[标准库总览](README.md) · [脚本语法参考](../syntax.md)
