# 标准库 `math`

通过 `import math;` 导入。

| 调用                           | 参数                 | 返回值                                                                         |
|--------------------------------|----------------------|--------------------------------------------------------------------------------|
| `math.min(a, b)`               | 两个数值或两个字符串 | 较小的实参，相等时返回 `a`                                                     |
| `math.max(a, b)`               | 两个数值或两个字符串 | 较大的实参，相等时返回 `a`                                                     |
| `math.clamp(value, low, high)` | 三个数值             | 小于 `low` 时返回 `low`，大于 `high` 时返回 `high`，位于闭区间内时返回 `value` |
| `math.abs(value)`              | 一个数值             | 返回绝对值，类型与实参相同                                                     |
| `math.floor(value)`            | 一个数值             | 向负无穷方向取整，类型与实参相同                                               |
| `math.ceil(value)`             | 一个数值             | 向正无穷方向取整，类型与实参相同                                               |
| `math.round(value)`            | 一个数值             | 取最近的整数值，恰好在中点时远离零取整，类型与实参相同                         |

`min`、`max` 和 `clamp` 允许混用 `Int` 和 `Float`，沿用比较运算符的精确比较规则，并保留所选实参的类型。字符串按字典序比较。

`clamp` 在数值恰好等于边界时保留 `value` 的类型。例如 `math.clamp(10.0, 0, 10)` 返回 `10.0`，而 `math.clamp(10.5, 0, 10)` 返回整数 `10`。

取整函数接收 `Int` 时原样返回，接收 `Float` 时返回取整后的 `Float`。例如 `math.floor(-2.25)` 返回 `-3.0`，`math.round(-2.5)` 返回 `-3.0`。

实参类型或数量不符、`clamp` 的下限大于上限，或计算最小整数 `-9223372036854775808` 的绝对值时，调用会产生 `Runtime` 错误。

```text
import math;

return [
  math.min('pear', 'apple'),
  math.max(9007199254740993, 9007199254740992.0),
  type(math.min(1.0, 1)),
  math.clamp(12, 0, 10),
  type(math.clamp(10.0, 0, 10)),
];
# => ['apple', 9007199254740993, 'Float', 10, 'Float']
```

```text
import math;

return [
  math.abs(-42),
  math.floor(-2.25),
  math.ceil(-2.25),
  math.round(2.5),
  math.round(-2.5),
];
# => [42, -3.0, -2.0, 3.0, -3.0]
```

[标准库总览](README.md) · [脚本语法参考](../syntax.md)
