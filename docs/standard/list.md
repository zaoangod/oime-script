# 标准库 `list`

通过 `import list;`（或 `import list as sequence;`）导入。提供不可变列表的构造、高阶变换、聚合、切片、稳定排序与查询函数。

- 列表操作保留原列表的值。要保留修改结果，将返回值赋给变量，例如 `item_list = list.push(item_list, value);`。
- 当 `item_list` 独占存储时，`item_list = list.push(item_list, value)` 可以复用列表。每次追加仍按结果长度扣费。批量生成连续整数可用 `list.from(0..n)`，只需一次展开。
- `list.join` 和 `list.sort` 校验顶层参数后先扣除遍历所需的步数。若步数不足，直接返回 `Limit`，不会继续检查各元素的类型或拼接长度。
- `list.map` 和 `list.sort_by` 按输入顺序对每项调用一次回调。回调报错时立即停止。`list.sort_by` 拿到全部排序键后再检查它们能否相互比较。
- `slice`、`take` 和 `drop` 选中整个列表时，共享原列表的存储。执行预算仍按选中的元素数扣除。
- `list.from(range)` 在展开整数范围前检查长度和步数。若无法为这些元素预留列表缓冲区，返回 `Limit` 错误。
- **首参统一为列表**：除 `list.from(iterable)` 外，所有函数均将 `List` 作为第一个参数。
- 回调可以是脚本、内置或宿主函数。逐项操作传入一个元素，`reduce` 传入累积值和当前元素，`apply` 把整个列表展开成一次调用的实参。谓词结果仅在 `false` 或 `null` 时为假。回调出错时，宿主先读 `Error::location` 定位错误，再查看外层脚本调用者。没有外层调用者时，`Error::trace` 为空。
- `list.index` 返回下标或 `null`，其中下标 `0` 为真。`find`、`any` 和 `all` 逐项扣费，结果一旦确定就停止。`find` 返回匹配的元素，即使该元素是 `false` 或 `null`。只需判断是否匹配时用 `any`。
- 即使列表为空，逐项回调也必须是函数，参数个数只在实际调用时检查。`list.map([], () => 1)` 返回 `[]`。`list.apply([], f)` 仍会调用一次 `f()`。
- **预算与上限**：遍历、排序、深比较、拼接与高阶回调共用本次执行的 `Budget`，并遵守 `max_collection_len` 与 `max_string_byte`。脚本回调占用 `max_call_depth` 中的一帧。内置调用单独计数，最多同时活跃 64 层。

---

## 构造与文本输出<!-- id:build -->

| 调用                    | 参数 | 返回     | 说明                                                                                                         |
|-------------------------|------|----------|--------------------------------------------------------------------------------------------------------------|
| `list.from(iterable)`   | `1`  | `List`   | 将 `List`（原样返回）、`Range`（整数序列）、`String`（单字符列表）或 `Map`（字典序键名列表）转为 `List`      |
| `list.join(item_list, separator)` | `2`  | `String` | 用字符串 `separator` 拼接元素；要求所有元素均为 `String`（非字符串可先 `list.map($, to_string)`）；空列表返回 `''` |

## 高阶变换、聚合与判断<!-- id:hof -->

| 调用                           | 参数 | 返回           | 说明                                                                                                             |
|--------------------------------|------|----------------|------------------------------------------------------------------------------------------------------------------|
| `list.map(item_list, f)`           | `2`  | `List`         | 对每项调用 `f(x)` 生成等长新列表                                                                                 |
| `list.filter(item_list, predicate)`     | `2`  | `List`         | 保留使 `predicate(x)` 为真的元素                                                                                      |
| `list.reduce(item_list, initial_value, f)`  | `3`  | `Value`        | 从左到右计算 `accumulator = f(accumulator, x)`；空列表返回 `initial_value`                                                                |
| `list.group_by(item_list, key_function)` | `2`  | `Map`          | 按输入顺序对每项调用一次 `key_function(x)`，用返回的字符串分组。组内保留输入顺序，映射键按字典序排列。空列表返回空映射 |
| `list.sum(item_list)`              | `1`  | `Int \| Float` | 从整数 `0` 开始按输入顺序用 `+` 累加数值。遇到 `Float` 时切换为浮点累加，空列表返回整数 `0`                      |
| `list.flat_map(item_list, f)`      | `2`  | `List`         | 对每项调用 `f(x)`（须返回 `List`）并按顺序展平合并                                                               |
| `list.find(item_list, predicate)`       | `2`  | `Value`        | 短路返回首个使 `predicate(x)` 为真的元素，否则返回 `null`                                                             |
| `list.any(item_list, predicate)`        | `2`  | `Bool`         | 任一元素使 `predicate(x)` 为真即短路返回 `true`（空列表返回 `false`）                                                 |
| `list.all(item_list, predicate)`        | `2`  | `Bool`         | 全部元素使 `predicate(x)` 为真返回 `true`，遇假短路（空列表返回 `true`）                                              |

## 切片与重排<!-- id:order -->

| 调用                              | 参数    | 返回   | 说明                                                                                         |
|-----------------------------------|---------|--------|----------------------------------------------------------------------------------------------|
| `list.push(item_list, value)`         | `2`     | `List` | 返回尾部追加 `value` 后的新列表                                                              |
| `list.slice(item_list, start[, end])` | `2..=3` | `List` | 半开区间 `[start, end)`，换算并裁剪后若 `start >= end` 返回 `[]`；省略 `end` 切至末尾        |
| `list.take(item_list, n)`             | `2`     | `List` | 取前 `n` 项（`n < 0` 报 `Runtime`，超长返回原列表）                                          |
| `list.drop(item_list, n)`             | `2`     | `List` | 跳过前 `n` 项（`n < 0` 报 `Runtime`，超长返回 `[]`）                                         |
| `list.reverse(item_list)`             | `1`     | `List` | 返回反转后的新列表                                                                           |
| `list.flatten(item_list)`             | `1`     | `List` | 展平一层嵌套列表（要求每个元素均为 `List`）                                                  |
| `list.sort(item_list)`                | `1`     | `List` | 稳定升序排序；要求全为数值（`Int`/`Float` 精确混合比较）或全为 `String`                      |
| `list.sort_by(item_list, key_function)`     | `2`     | `List` | 每项仅计算一次 `key_function(x)`，按键值稳定升序排序（键值规则同 `sort`）                          |

## 查询与辅助<!-- id:query -->

用 `target in item_list` 判断列表中是否有与 `target` 相等的元素，无需导入模块。比较规则与 `==` 相同。

| 调用                        | 参数 | 返回          | 说明                                                                                                |
|-----------------------------|------|---------------|-----------------------------------------------------------------------------------------------------|
| `list.index(item_list, target)` | `2`  | `Int \| Null` | 返回首个等于 `target` 的 0 起始下标，未找到返回 `null`                                              |
| `list.enumerate(item_list)`     | `1`  | `List`        | 将 `[a, b]` 转为 `[[0, a], [1, b]]`                                                                 |
| `list.apply(item_list, f)`      | `2`  | `Value`       | 调用一次 `f` 并返回其结果。`list.apply([a, b], f)` 等价于用这两个值调用 `f(a, b)`，空列表对应 `f()` |

---

## 示例与错误处理<!-- id:example -->

```text
import list;

# 配合管道完成范围展开、筛选、倒序、截断、格式化与拼接
top = 1..=10
  |> list.from($)
  |> list.filter($, (n) => n % 2 == 0)
  |> list.sort($)
  |> list.reverse($)
  |> list.take($, 3)
  |> list.map($, (n) => '#' + to_string(n))
  |> list.join($, ', ');

# sort_by 稳定排序（同分保留原顺序）
user_list = [
  {name: 'B', score: 80},
  {name: 'A', score: 95},
  {name: 'C', score: 80},
];
name_list_by_score = user_list
  |> list.sort_by($, (user) => user.score)
  |> list.map($, (user) => user.name);

# apply 把两个元素传给 subtract(a, b)
fn subtract(a, b) { return a - b; }
difference = [10, 3] |> list.apply($, subtract);

return [top, name_list_by_score, 1.0 in [1, 2], list.index(['a', 'b'], 'a'), difference];
# => ['#10, #8, #6', ['B', 'C', 'A'], true, 0, 7]
```

`slice` 先将负下标换算为从头计数的位置，再把两个端点限制到 `0` 至列表长度之间。以下示例同时展示了空列表回调和下标换算。

```text
import list;
item_list = [10, 20, 30, 40];
return [list.slice(item_list, 1, -1), list.map([], () => 1), list.apply([], () => 1)];
# => [[20, 30], [], 1]
```

下面按类别汇总金额，金额单位为分。

```text
import list;
import map;

line_list = [
  {category: 'food', amount_in_cent: 120},
  {category: 'book', amount_in_cent: 800},
  {category: 'food', amount_in_cent: 230},
];
group_map = list.group_by(line_list, (line) => line.category);
return map.transform(group_map, (category, row_list) => list.sum(list.map(row_list, (row) => row.amount_in_cent)));
# => {book: 800, food: 350}
```

> **常见错误与限额** <!-- warn -->
>
> - `group_by` 的键函数返回非字符串时产生 `Runtime` 错误。返回的键按字典序单调递增或相等时，只与上一个分组比较。遇到逆序键后改用有序映射查找，查找按键长度和已有分组数扣费。创建分组也计入执行预算，结果遵守值嵌套深度上限。
> - `sum` 遇到非数值元素、整数溢出或浮点中间结果非有限时产生 `Runtime` 错误。
> - **运行错误（`ErrorKind::Runtime`）**：传入了函数不支持的集合类型、高阶回调不可调用（即使列表为空也会校验）、`join` 含非字符串元素或分隔符非字符串、`flatten` / `flat_map` 含非列表子项、`take` / `drop` 传入负数、`sort` / `sort_by` 出现不可排序类型或数值与字符串混排、`apply` 实参数量不匹配。
> - **限额错误（`ErrorKind::Limit`）**：结果长度超过 `max_collection_len`、`join` 结果超过 `max_string_byte`、累计工作量超过 `max_step`、高阶回调递归超过调用深度限制，或 `enumerate`、`group_by` 等操作导致值嵌套超过上限 64。

<!-- markdown-only -->

---

返回：[标准库总览](README.md) · [脚本语法参考](../syntax.md)

<!-- /markdown-only -->
