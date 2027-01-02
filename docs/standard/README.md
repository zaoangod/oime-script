# oime-script 全局函数与标准库参考

<!-- markdown-only -->

[语法](../syntax.md) · **标准库** · [Rust 宿主](../embedding.md) · [架构](../architecture.md) · [离线 HTML 版](index.html)

<!-- /markdown-only -->

新建引擎提供四个全局函数和四个标准库模块。全局函数可直接调用。模块需在脚本开头导入，例如 `import list as sequence;` 后即可调用 `sequence.map`。表中方括号表示可省略的实参。

导入别名只改变脚本中的模块名。例如 `import list as sequence;` 后，`to_string(sequence.slice)` 仍返回 `'<builtin list.slice>'`，参数数量错误也会显示 `list.slice`。

<!-- markdown-only -->

本文适用于 `oime-script 0.0.1-alpha.0`。

<!-- /markdown-only -->

## 全局函数（免导入）

以下函数可按名称调用，也可作为回调传入。内置和宿主注册的全局函数都是只读绑定。脚本函数可以使用同名形参，给形参赋值只影响本次调用。宿主可注册模块和全局绑定，也可用 `Engine::remove_module` 移除模块。

| 调用                           | 参数    | 返回     | 说明                                                                                   |
|--------------------------------|---------|----------|----------------------------------------------------------------------------------------|
| `length(value)`                | `1`     | `Int`    | 返回 `String` 的 Unicode 标量数、`List` 元素数、`Map` 键数或 `Range` 整数个数          |
| `to_string(value)`             | `1`     | `String` | 返回文本表示。字符串保留原文，列表和映射显示元素数，例如 `<list of 2>` 和 `<map of 1>` |
| `type(value)`                  | `1`     | `String` | 返回区分大小写的类型名（见 [数据类型](../syntax.md#2-数据类型与字面量)）               |
| `assert(condition[, message])` | `1..=2` | `Null`   | 条件为真时返回 `null`，为假时中止执行并产生 `Runtime` 错误                             |

> **边界说明**
>
> `length` 直接从范围端点计算长度。若长度超过 `i64::MAX`，或参数类型不支持计数，调用会产生 `Runtime` 错误。模块支持按名访问成员，对模块调用 `length` 或用 `for` 遍历都会产生 `Runtime` 错误。
>
> `length` 计算字符串的 Unicode 标量数，按输入的 UTF-8 字节数扣费。列表和映射直接读取长度。`to_string` 返回字符串原文，其他类型按 Rust 端 `Value` 的显示格式生成文本。
>
> `assert` 沿用 `if` 的真值规则，只有 `false` 和 `null` 为假。检查数量可以写 `assert(quantity > 0, '数量必须大于零');`。断言失败时，宿主收到的错误消息为原样传入的字符串，省略消息时为 `assertion failed`。只要提供第二个实参，它就会在调用前求值，而且即使条件为真也必须是 `String`。

```text
import list as sequence;

part_list = sequence.map([1, 2], to_string);
assert(length(part_list) == 2, '应得到两个元素');
return [sequence.join(part_list, ', '), to_string(part_list), length('🦀'), type(sequence), type(sequence.join)];
# => ['1, 2', '<list of 2>', 1, 'Module', 'Function']
```

<!-- markdown-only -->

---

## 标准库模块（需 `import`）

在脚本开头写 `import name;` 或 `import name as alias;`，再通过 `name.member` 或 `alias.member` 调用。表中方括号表示可省略的实参，例如 `string.slice(s, start[, end])` 可以写作 `string.slice(s, 1)` 或 `string.slice(s, 1, 3)`。

| 模块     | 导入方式         | 说明                                                                  | 文档                   |
|----------|------------------|-----------------------------------------------------------------------|------------------------|
| `list`   | `import list;`   | 不可变列表的构造、高阶变换、聚合、切片、稳定排序与查询（22 个函数）   | [list.md](list.md)     |
| `map`    | `import map;`    | 不可变映射的构造、查询、增删合并、筛选与变换（12 个函数）             | [map.md](map.md)       |
| `math`   | `import math;`   | 取最小值、最大值、限制数值范围、求绝对值与取整（7 个函数）            | [math.md](math.md)     |
| `string` | `import string;` | 不可变字符串的裁剪、大小写、查询、切分、替换、填充与解析（22 个函数） | [string.md](string.md) |

<!-- /markdown-only -->
