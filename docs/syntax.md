# oime-script 脚本语法参考

<!-- markdown-only -->

**语法** · [标准库](standard/README.md) · [Rust 宿主](embedding.md) · [架构](architecture.md) · [离线 HTML 版](syntax.html)

<!-- /markdown-only -->

本文适用于 oime-script 0.0.1-alpha.0。脚本自上而下执行。用 `Engine::new().eval(...)` 运行示例，`# =>` 标出顶层返回值。

<!-- markdown-only -->

顶层的 `return expression;` 决定 `Engine::eval` 和 `Module::value()` 的结果，函数体内的 `return expression;` 把值交给调用者。空脚本、仅含注释的脚本及执行到末尾的函数或脚本都返回 `null`。

首次从 Rust 执行脚本可参阅[宿主指南](embedding.md)。

## 目录

1. [词法规则](#1-词法规则)
2. [数据类型与字面量](#2-数据类型与字面量)
3. [运算符与优先级](#3-运算符与优先级)
4. [变量、赋值与容器访问](#4-变量赋值与容器访问)
5. [代码块与控制流](#5-代码块与控制流)
6. [函数与调用](#6-函数与调用)
7. [作用域与闭包](#7-作用域与闭包)
8. [模块导入与导出](#8-模块导入与导出)
9. [错误类别与运行限制](#9-错误类别与运行限制)
10. [简明语法总览（EBNF）](#10-简明语法总览ebnf)

> 全局函数和 `list`、`map`、`math`、`string` 四个模块的用法见[标准库文档](standard/README.md)。

---

<!-- /markdown-only -->

## 1. 词法规则

### 1.1 文件、编码、空白与分号

- 项目约定脚本文件使用 `.ime` 扩展名，例如 `report.ime`。引擎接收 UTF-8 源码字符串，宿主可用 `compile_with_name` 指定诊断中显示的文件名。
- 空格、制表符（`\t`）及换行（`\n` 或 `\r\n`）可分隔词元。表达式可在词元之间换行，块由花括号划定。
- 除本身以 `{ ... }` 结尾的块语句（`fn name(...) { ... }`、`export fn name(...) { ... }`、`if (...) { ... } [else ...]`、`while (...) { ... }`、`for (...) { ... }`）外，**每条语句必须以分号 `;` 结尾**（包括代码块与脚本的最后一条语句）。
- 表达式单独成句时，忽略外层分组括号后必须是函数调用。调用语句会丢弃返回值，如 `(length('茶'));`。`1;`、`f() + 1;` 和 `x |> f($);` 都会报语法错误。
- 多余的空分号 `;` 会被自动忽略；列表元素、调用实参、函数形参和映射条目均允许末尾尾随逗号。

### 1.2 注释与标识符

- **注释**：`#` 从当前位置起注释到行尾，没有多行块注释。字符串字面量内的 `#` 视为普通字符。
- **标识符**：区分大小写。首字符为 `_` 或任意 Unicode 字母（`char::is_alphabetic`），后续字符可为 `_`、Unicode 字母或数字（`char::is_alphanumeric`）。合法示例：`count`、`_cache`、`row2`、`总分`、`用户名`、`and`、`or`、`not`。

```text
# 整行注释
x = 1
  + 2;  # 可自由跨行，以分号结尾
return x;  # => 3
```

### 1.3 保留字

**15 个保留字**不可用作标识符或无引号映射键。

<!-- keyword -->

`null`、`true`、`false`、`fn`、`if`、`else`、`while`、`for`、`in`、`break`、`continue`、`return`、`export`、`import`、`as`

- `import name as alias;` 中的 `as` 引出模块别名。
- `in` 在 `for (x in item_list)` 中引出可迭代值，在表达式 `x in item_list` 中判断成员关系。
- 不支持 `|x| { ... }` 竖线函数语法（词法阶段会直接提示改用 `fn name(...)` 或 `(...) => ...`）。

---

## 2. 数据类型与字面量

脚本共有 10 种运行时类型（按 `type(value)` 返回值）：

| `type(v)`  | 字面量 / 来源                 | `to_string(v)` 输出                                       | 真值                              | 相等性（`==`）规则                |
|------------|-------------------------------|-----------------------------------------------------------|-----------------------------------|-----------------------------------|
| `Null`     | `null`                        | `'null'`                                                  | **假**                            | 仅与 `null` 相等                  |
| `Bool`     | `true`、`false`               | `'true'` / `'false'`                                      | `false` 为**假**，`true` 为**真** | 布尔值相等                        |
| `Int`      | `42`、`-7`                    | 十进制文本                                                | 真（含 `0`）                      | 数值相等（可与 `Float` 精确比较） |
| `Float`    | `0.5`、`-3.14`                | 浮点文本                                                  | 真（含 `0.0`）                    | 数值相等（可与 `Int` 精确比较）   |
| `String`   | `'你好'`、`"ok"`              | 原文不变                                                  | 真（含 `''`）                     | UTF-8 内容相等                    |
| `List`     | `[]`、`[1, 'a']`              | `'<list of N>'`                                           | 真（含 `[]`）                     | 长度相同且对应元素递归相等        |
| `Map`      | `{}`、`{a: 1, 'k-1': 2}`      | `'<map of N>'`                                            | 真（含 `{}`）                     | 键集合相同且对应值递归相等        |
| `Range`    | `1..4`、`4..=1`               | `'1..4'` / `'4..=1'`                                      | 真                                | 起点、终点、是否闭区间均相同      |
| `Module`   | `import math;` 后的 `math`    | `'<module NAME>'`                                         | 真                                | 指向同一模块对象时相等            |
| `Function` | `fn`、箭头函数、内置/宿主函数 | `'<function ...>'` / `'<builtin ...>'` / `'<native ...>'` | 真                                | 指向同一函数对象时相等            |

### 2.1 整数与浮点数

- **整数（`Int`）**：有符号 64 位整数，字面量使用 ASCII 十进制数字，范围 `-9223372036854775808`（`i64::MIN`）至 `9223372036854775807`（`i64::MAX`）。
    - 仅支持纯十进制数字（如 `0`、`42`、`-7`），不支持前导零（如 `00`、`07`）、下划线分组符（如 `1_000`）、进制前缀（如 `0x`、`0b`、`0o`）以及紧邻字母后缀。
- **浮点数（`Float`）**：有限 64 位 IEEE 754 浮点数（禁止 `NaN` 与 `±Infinity`）。
    - 小数点两侧都要有十进制数字，例如 `0.5`、`3.14`。负数可用前缀 `-` 写成 `-3.14`。数值前只接受负号，`+1` 和 `+1.4` 都会产生语法错误。
    - 不支持整数部分前导零（如 `00.5`、`01.4`）、下划线分组符（如 `1.2_3`）、科学计数法（如 `2e3`、`1.2E-2`）及类型/字母后缀（如 `1.4f`）。超出有限范围的字面量产生语法错误。
    - `to_string` 保留整数值浮点数的 `.0`，例如 `to_string(4 / 2)` 为 `'2.0'`。正负浮点零都显示为 `'0.0'`。

### 2.2 字符串与转义

- 支持单引号 `'...'` 和双引号 `"..."`，两者转义规则完全相同，字面量不能跨物理行。
- 字符串不支持 `{var}` 插值，拼接动态文本请使用 `+` 和 `to_string(...)`。

| 转义序列   | 含义                                                                   | 转义序列 | 含义             |
|------------|------------------------------------------------------------------------|----------|------------------|
| `\\`       | 反斜杠 `\`                                                             | `\n`     | 换行符（U+000A） |
| `\'`       | 单引号 `'`                                                             | `\r`     | 回车符（U+000D） |
| `\"`       | 双引号 `"`                                                             | `\t`     | 制表符（U+0009） |
| `\u{H...}` | 1～6 位十六进制数表示的有效 Unicode 标量值（如 `\u{1F980}` 得 `'🦀'`） | `\0`     | 空字符（U+0000） |

```text
图标 = '\u{1F980}';
消息 = '共 ' + to_string(3) + ' 项';
return [图标, 消息, length('e\u{301}')];  # => ['🦀', '共 3 项', 2]
```

### 2.3 列表、映射与范围

- **列表（`List`）**：`[expression, ...]`，元素类型可混合。
- **映射（`Map`）**：`{key: value, ...}`，键必须是字符串：
    - 普通标识符可直接作键（`{name: '林'}`）；
    - 保留字或含连字符/空格等字符的键须加引号（`{'user-id': 7, 'if': 1}`）；
    - 同一字面量中不允许重复键，`{a: 1, "a": 2}` 也会报语法错误；
    - 迭代映射时按键的字典序排列。
- **范围（`Range`）**：`start..end`（左闭右开，不含 `end`）或 `start..=end`（闭区间，含 `end`）。两端必须为 `Int`，支持升序与降序，惰性按需迭代。未加括号连续使用范围运算符时，编译器在第二个范围运算符处报语法错误，包括混用 `..` 和 `..=`，如 `1..3..=5`。

---

## 3. 运算符与优先级

### 3.1 优先级总表（从高到低）

所有比较运算符（含 `in`）优先级相同。连续使用多个比较运算符或多个范围运算符时，必须用括号分组。其他同级二元运算符从左向右结合，条件表达式从右向左结合。

| 优先级     | 运算符 / 语法                          | 类别         | 说明                                                              |
|------------|----------------------------------------|--------------|-------------------------------------------------------------------|
| 11 最高    | `f(...)`、`x[i]`、`x.key`              | 后缀         | 函数调用、取下标、取字段                                          |
| 10         | `-x`、`!x`                             | 前缀         | `-` 取负，对最小的 `Int` 取负会溢出。`!` 对真值取反，返回 `Bool`  |
| 9          | `*`、`/`、`%`                          | 二元         | 乘、除、取余                                                      |
| 8          | `+`、`-`                               | 二元         | 数值加减；`+` 还可拼接两个 `String` 或两个 `List`                 |
| 7          | `..`、`..=`                            | 二元         | 构造整数范围                                                      |
| 6          | `==`、`!=`、`<`、`<=`、`>`、`>=`、`in` | 二元         | 相等与不等比较、数值大小比较、`String` 字典序比较和 [`in` 成员判断](#34-成员判断-in) |
| 5          | `&&`                                   | 二元（短路） | 左值为假直接返回左值，否则求值并返回右值                          |
| 4          | `\|\|`                                 | 二元（短路） | 左值为真直接返回左值，否则求值并返回右值                          |
| 3          | [`??`](#36-空值合并运算符-)            | 二元（短路） | 左值为 `null` 时求值并返回右值，否则返回左值                      |
| 2          | [`condition ? a : b`](#35-条件表达式--) | 三元（条件） | 条件为真时只求值 `a`，否则只求值 `b`                              |
| 1 最低     | `\|>`                                  | 管道         | 将左值绑定到占位符 `$` 后求值右侧表达式                           |

`!` 和一元 `-` 的优先级相同，连续的前缀运算符从右向左结合。调用、下标和字段访问优先，例如 `!f()` 等价于 `!(f())`。`!a == b` 等价于 `(!a) == b`。要对比较结果取反，写作 `!(a == b)`。

```text
return [!0 == 1, !(0 == 1)];  # => [false, true]
```

### 3.2 管道运算符 `|>` 与显式占位符 `$`

管道从左向右结合，`|>` 的两个字符必须连写。`left |> right` 先对 `left` 求值一次，把结果绑定到本级的占位符 `$`，再求值右侧表达式 `right`。

- **管道不能独立成句**，即使最后一级是函数调用。将 `x |> f($);` 写成 `f(x);`，将 `x |> g($) |> f($);` 写成 `f(x |> g($));`。需要保留管道结果时用赋值或 `return`。
- `|>` 的**优先级最低**。每段都可以使用算术、比较、逻辑运算、空值合并和条件表达式，如 `raw || '默认' |> $ + '!'`、`n |> $ < 0 ? -$ : $ |> to_string($)`。需要把整条管道放进更大表达式（如 `!(...)` 或 `(...) == (...)`）时加圆括号。
- **单次求值、可多次引用**：`left` 只求值一次，同一级右侧可以出现多个 `$`（如 `item_list |> {first: $[0], count: length($)}`）。`$` 始终代表单个值，不自动拆包，也不会绕过函数实参数量检查。
- **嵌套管道**中，内层管道右侧的 `$` 指向内层输入，退出内层后 `$` 仍指向外层输入。例如 `10 |> $ + (2 |> $ * 3) + $` 得到 `26`，`10 |> ($ |> $ * 2)` 得到 `20`。需要在内层同时使用两级输入时，建议先把外层输入赋给变量。

> **管道编译期静态校验** <!-- warn -->
>
> - 每一级右侧必须至少引用一次属于本级的 `$`，函数调用不会自动补入首参。`item_list |> length`、`item_list |> list.take(2)` 和 `1 |> (2 |> $ + 1)` 均报语法错误。
> - `$` 只能出现在 `|>` 右侧，且**不能跨越函数体边界**（箭头函数体内部不能引用外层管道的 `$`，但可在内部再写自己的 `|>`）。
> - `$` 不是标识符，不能用作变量名、形参名、循环变量、导入别名或赋值左值（字符串字面量内的 `$` 仍是普通字符）。

```text
fn subtract(left, right) { return left - right; }

label = null || '默认' |> $ + '!';
difference = 10 |> subtract(3, $) |> $ * 2;
summary = [10, 20, 30] |> {head: $[0], size: length($)};
return [label, difference, summary.head, summary.size];  # => ['默认!', -14, 10, 3]
```

当 `|>` 跟在 `? :`、`??`、`&&` 或 `||` 表达式后面时，管道接收整个表达式的结果。若只想在某个分支或短路运算的右侧执行管道，给该段管道加括号。

```text
return [
  true ? 1 : 2 |> $ + 10,
  true ? 1 : (2 |> $ + 10),
  false && 1 |> to_string($),
  false && (1 |> to_string($)),
];
# => [11, 1, 'false', false]
```

`list.push` 返回新列表。下例把新列表赋给 `score_list`，回调就能通过 `score_list[0]` 读取第一个分数。若在回调中写成 `$[0]`，会因跨函数引用外层的 `$` 而报语法错误。

```text
import list;

score_list = [10, 15];
score_list = score_list |> list.push($, 22);  # score_list 变为 [10, 15, 22]
return score_list |> list.map($, (score) => score - score_list[0]);  # => [0, 5, 12]
```

### 3.3 数值与逻辑规则要点

- `/` **总是返回 `Float`**（例如 `4 / 2` 为 `2.0`，`7 / 2` 为 `3.5`）。
- 两个 `Int` 做 `+`、`-`、`*`、`%` 保持 `Int`。有 `Float` 参与的算术运算返回 `Float`，大整数转为浮点数时可能舍入。`%` 的非零结果与被除数同号，例如 `-7 % 3` 得到 `-1`。
- 整数溢出、浮点结果变为非有限值、除零与对零取余均触发运行错误（`ErrorKind::Runtime`）。
- 整数取余也可能溢出。`-9223372036854775808 % -1` 会触发 `Runtime` 错误。
- `Int` 与 `Float` 比较不会因转 `f64` 丢精度（如 `9007199254740993 > 9007199254740992.0` 为 `true`）。
- 除数值类型相互比较外，不同类型的值用 `==` 比较得到 `false`，如 `'2' == 2`。
- `a == b == c`、`a < b == c` 和 `a == b < c` 都会在第二个比较运算符处报语法错误。判断三个值是否相等可写 `a == b && b == c`。比较两个条件的结果可写 `(a < b) == (c < d)`。
- 判断数值区间时，将 `0 <= n < 10` 写成 `0 <= n && n < 10`。若 `n` 是整数，也可写 `n in 0..10`。
- 只有 `false` 和 `null` 为假；`0`、`0.0`、`''`、`[]`、`{}` 均为真。

```text
return [7 / 2, !(1 < 2), 0 || 9, null || '备用', false && (1 / 0)];
# => [3.5, false, 0, '备用', false]
```

### 3.4 成员判断 `in`

`x in item_list` 先求值 `x`，再求值 `item_list`，两者各求值一次，结果为 `Bool`。使用 `in` 无需导入模块。取反写作 `!(x in item_list)`。

| 右侧类型 | 左侧类型 | 判断规则                                                                   |
|----------|----------|----------------------------------------------------------------------------|
| `List`   | 任意     | 按 `==` 逐项比较，找到相等元素就停止。列表和映射按内容递归比较             |
| `Map`    | `String` | 判断键是否存在，即使对应值为 `null` 或 `false` 也返回 `true`               |
| `String` | `String` | 判断是否包含指定子串，空串总能匹配                                         |
| `Range`  | `Int`    | 按迭代规则判断整数是否在范围内。升序和降序都只比较端点，耗时与范围长度无关 |

其他类型组合（如 `1 in {}`、`1.0 in 1..3`）会触发 `ErrorKind::Runtime`。

`in` 的优先级低于范围运算符，与 `==` 等比较运算符相同。`x in item_list == target` 会在 `==` 处触发 `ErrorKind::Syntax`。要将成员判断结果与预期值比较，写成 `(x in item_list) == target`。

```text
user = {role: 'editor', email: null};
return [
  user.role in ['admin', 'editor'],
  'email' in user,
  !('edit' in user.role),
  1 in 5..1,
  1 in 5..=1,
];
# => [true, true, false, false, true]
```

### 3.5 条件表达式 `? :`

`condition ? a : b` 先对 `condition` 求值一次。只有 `false` 和 `null` 为假。条件为真时求值 `a`，为假时求值 `b`。两个分支都必须通过编译期检查，运行时只执行选中的分支，原样返回它的值。

```text
label = (score) => score >= 60 ? '通过' : '待补考';
user = {name: '林'};
email = 'email' in user ? user.email : '未填写';
return [label(80), email, true ? false : 1 / 0];
# => ['通过', '未填写', false]
```

- `? :` 右结合，`a ? b : c ? d : e` 等价于 `a ? b : (c ? d : e)`。
- `? :` 的优先级低于 `??`，高于 `|>`。`a || b ? x : y |> f($)` 等价于 `((a || b) ? x : y) |> f($)`。若只在某个分支执行管道，给管道加括号，如 `ok ? (x |> f($)) : y`。
- 条件表达式不能作为赋值目标，也不能单独成句。即使两个分支都是调用，`ok ? f() : g();` 也会报语法错误。需要按条件执行语句时使用 `if`。

### 3.6 空值合并运算符 `??`

`a ?? b` 只对 `a` 求值一次。若结果为 `null`，再求值并返回 `b`，否则直接返回左值。两个问号必须连写。两侧都要通过编译检查。

`false ?? true` 返回 `false`，而 `false || true` 返回 `true`。用 `??` 设置默认值时，`0`、`0.0`、空字符串、空列表和空映射也会原样保留。

`??` 左结合，优先级低于 `||`，高于 `? :`。例如 `a ?? b || c` 等价于 `a ?? (b || c)`，`a ?? b ? x : y` 等价于 `(a ?? b) ? x : y`。

`??` 不捕获运行错误。未定义或未初始化的变量、缺失的映射键和越界下标仍会报错。若键可能缺失，可用 `map.get` 读取，再用 `??` 为缺失或值为 `null` 的键提供默认值。

```text
import map;

config = {active: false, label: null};
return [
  config.active ?? true,
  config.label ?? map.get(config, 'name') ?? '匿名',
  0 ?? (1 / 0),
];
# => [false, '匿名', 0]
```

---

## 4. 变量、赋值与容器访问

### 4.1 赋值与复合赋值

- 赋值是**语句**，不能嵌套在表达式内部。
- 首次给变量赋值直接写 `name = value;`。右侧表达式先求值，结果写入当前函数或脚本顶层的绑定。
- 算术复合赋值支持 `+=`、`-=`、`*=`、`/=`、`%=`。例如 `n += f();` 先读取 `n`，再调用 `f()`，最后将相加的结果写回 `n`。
- 普通赋值和算术复合赋值的目标可以是变量，也可以是从变量开始的字段或下标链。例如 `a.item_list[i].count += 1;` 先读取 `a`，再从左到右求各级键（每个下标表达式只求值一次），最后求右侧的值并更新路径。函数调用结果或加括号的变量不能作路径的起点。
- 路径上的查找和越界检查发生在右侧求值之后。例如 `fn f() { return 1; } a = []; a[0] += f();` 会先调用 `f()`，再报告下标越界。若读取根变量或计算下标时就出错，右侧不会执行。

#### 空值合并赋值 `??=`

`name ??= expression;` 先读取变量。只有值为 `null` 时，才对右侧求值一次并写回。其他值（包括 `false`、`0` 和空字符串）保持不变，右侧仍须通过编译检查。

`??=` 的三个字符必须连写，左侧只能是单个可写变量名。`user.name ??= '匿名';` 和 `item_list[0] ??= 1;` 都是语法错误。读取未定义或未初始化的变量会报运行错误。

```text
name = null;
name ??= '匿名';
active = false;
active ??= true;
name ??= 1 / 0;  # 已有值，跳过除法
return [name, active];  # => ['匿名', false]
```

#### 只读全局绑定

宿主通过 `set_global` 注入的值、注册的全局函数和内置全局函数都对脚本只读。脚本可直接读取、传参或通过 `export name;` 导出。要修改数据，请先赋给另一个局部变量。

例如宿主提供 `base = 10` 时，`base = base;` 和 `base += 1;` 都会报错。写成 `total = base; for (n in [1, 2]) { total += n; }` 后，`total` 为 `13`，`base` 仍为 `10`。集合也一样。若宿主提供 `summary = {score_list: [10]}`，请用 `local = summary; local.score_list[0] += 1;`，直接写 `summary.score_list[0] += 1;` 会报错。

脚本顶层和每个函数分别在开始执行前检查本作用域的新绑定，包括赋值目标、具名函数、循环变量、导入名和带赋值的导出。与全局名称冲突时，`ErrorKind::Runtime` 指向首次绑定该名称的位置，即使它在未执行的分支中。函数体内的冲突到调用该函数时才检查。函数形参可以与全局名称同名，对形参赋值只影响本次调用。

### 4.2 下标与字段访问

- **字符串（`String`）与列表（`List`）**：使用 `Int` 下标，从 `0` 开始，支持负下标（`-1` 为最后一项）。字符串下标和 `length` 均按 **Unicode 标量（`char`）** 计数，例如 `'a🦀界'[-2]` 为 `'🦀'`。
- **映射（`Map`）** 支持 `m.key` 和 `m['key']`。普通赋值可在路径末端新增键，如 `m.user = {};`。读取、复合赋值和访问中间路径均要求相应的键已存在，否则报运行错误。保留字键使用方括号访问，如 `m['if']`。
- **模块（`Module`）**：可用 `module.member` 或 `module['member']` 只读访问；修改模块成员或访问不存在的成员报运行错误。
- 字符串仅支持读取。读字符串、读写列表时下标都必须落在已有元素范围内。追加列表元素可写 `item_list += [value];`。

映射字面量中的裸键按字面名称保存。用变量中的字符串作键时写 `m[key]`。遇到可选字段，可用 `map.get` 为缺失键指定默认值，已存在的 `null` 会原样返回。参见 [map 查询](standard/map.md#查询与增删合并)。

```text
import map;
key = '昵称';
user = {key: '字面键', email: null};
user[key] = '林';
return [user.key, user[key], map.get(user, 'email', '未填'), map.get(user, '电话', '未填')];
# => ['字面键', '林', null, '未填']
```

### 4.3 不可变值语义（写时复制）

列表和映射可以共享底层存储。路径赋值时，引擎按需复制路径上仍被共享的容器，独占的容器可以原地更新。写回目标变量后，其他变量仍保留原值。下例中的 `copy` 和 `original` 因此可以读到不同的分数。

```text
original = {score_list: [60, 75]};
copy = original;
copy.score_list[-1] += 5;
copy['display-name'] = 'A';
return [original.score_list[-1], copy.score_list[-1], copy['display-name']];
# => [75, 80, 'A']
```

---

## 5. 代码块与控制流

### 代码块统一规则

- 具名函数体、块式箭头函数体、`if` / `else if` / `else` 分支、`while` 与 `for` 循环体**必须**使用 `{ ... }` 包围，即使只有一条语句。
- `if`、`else if`、`while` 的条件以及 `for` 的迭代头**必须**使用 `(...)` 包围（如 `if (condition) { ... }`、`while (condition) { ... }`、`for (x in value_list) { ... }`、`for (k, v in value_list) { ... }`），括号内允许自由换行。
- `{` 可以紧跟在 `)` 或 `else` 后，也可以另起一行。
- 空块 `{}` 不执行任何语句；函数或脚本执行到末尾未 `return` 时返回 `null`。

### 5.1 条件语句 `if / else if / else`

> **控制流语句限定**
>
> `if` 仅作**控制流语句**使用。在赋值、运算或集合字面量中按条件选择一个值时，使用[条件表达式 `condition ? a : b`](#35-条件表达式--)。分支体内必须书写有效语句（如赋值、调用、循环或 `return`），直接写 `if (condition) { 1; }` 会因裸值语句报语法错误。`else` / `else if` 可接在上一个 `}` 后面，也可另起一行。

```text
fn sign(n) {
  if (n < 0) {
    return '负';
  } else if (n == 0) {
    return '零';
  } else {
    return '正';
  }
}

label = '待补考';
if (80 >= 60) {
  label = '通过';
}
return [sign(0), label];  # => ['零', '通过']
```

### 5.2 循环 `while` 与 `for`

- `while (condition) { ... }`：每次进入循环体前判断条件。
- `for (var in iterable) { ... }` 与 `for (k, v in iterable) { ... }`：按顺序遍历可迭代值。单变量形式绑定每轮元素；双变量形式按“键/下标 + 值”绑定两个循环变量（而非拆解列表元素）：

| 可迭代类型 | 单变量 `for (x in iter)`                                          | 双变量 `for (k, v in iter)`                         |
|------------|-------------------------------------------------------------------|-----------------------------------------------------|
| `List`     | 按顺序取出每个元素                                                | 从 `0` 开始的下标（`Int`）与对应元素                |
| `String`   | 按顺序取出每个 Unicode 标量（单字符 `String`）                    | 从 `0` 开始的 Unicode 标量下标（`Int`）与对应单字符 |
| `Map`      | 按键的字典序取出每个键（`String`），配合 `m[key]` 读取值          | 按键的字典序取出每个键（`String`）与对应值          |
| `Range`    | 按步长 `+1` 或 `-1` 逐个生成整数；`2..2` 为空，`2..=2` 只产生 `2` | 从 `0` 开始的步数序号（`Int`）与生成的整数          |

- 双变量 `for` 的两个变量名必须不同（如 `for (k, k in m)` 报语法错误），且不支持三个及以上变量或 `in` 前的尾随逗号（如 `for (k, in m)`、`for (k, v, in m)` 均报语法错误）。只需其中一个值时可用普通标识符 `_` 占位（如 `for (_, v in m)`）。
- `break;` 跳出最近一层循环，`continue;` 进入最近一层循环的下一轮；在循环外或跨越函数边界使用报语法错误。
- 循环语句本身不返回值（可配合变量赋值或 `return` 产出结果）。
- `for` 在进入循环时先对可迭代表达式求值一次，再绑定循环变量。循环体内重新赋值给源变量时，正在进行的迭代继续遍历进入循环时取得的值；`for (x, y in x)` 也能安全读取进入前的 `x`。若可迭代值为空且循环变量此前未赋值，循环结束后读取会报未初始化错误。
- 循环变量沿用所在函数或顶层的绑定。空循环不会覆盖已初始化的局部值。每轮创建的闭包会保存当轮捕获的值。

```text
# while 与单变量 for
odd_list = [];
for (n in 5..=0) {
  if (n == 1) { break; }
  if (n % 2 == 0) { continue; }
  odd_list += [n];
}

i = 0;
while (i < length(odd_list)) {
  odd_list[i] *= 10;
  i += 1;
}
return odd_list;  # => [50, 30]
```

```text
# 双变量 for：遍历 Map / List / String / Range
pair_list = [];
for (key, value in {b: 2, a: 1}) {
  pair_list += [key + '=' + to_string(value)];
}

number_list = [5, 3];
for (index, number in number_list) {
  number_list[index] = number * 10;
}

crab_index_list = [];
for (index, character in 'a🦀界') {
  if (character == '🦀') { crab_index_list += [index]; }
}

step_list = [];
for (index, number in 5..=4) {
  step_list += [[index, number]];
}

return [pair_list, number_list, crab_index_list, step_list];
# => [['a=1', 'b=2'], [50, 30], [1], [[0, 5], [1, 4]]]
```

```text
reader_list = [];
for (index, value in ['甲', '乙']) {
  reader_list += [() => [index, value]];
}
for (value in []) {}
return [reader_list[0](), reader_list[1](), value];
# => [[0, '甲'], [1, '乙'], '乙']
```

---

## 6. 函数与调用

- **具名函数**：`fn name(a, b) { ... }`（零参数也要写 `()`，如 `fn noop() {}`）。仅作为语句使用，在当前作用域绑定 `name`；`fn` 不用于匿名函数表达式。
- **匿名函数（箭头函数）**：统一使用带括号参数列表的箭头语法 `(...) => ...`（不支持省略单参括号的 `a => ...`），是表达式，可赋给变量、放进集合、调用或作为实参传入：
    - **表达式体** `(...) => expression`：隐式返回 `expression` 的值，例如 `(a) => a * a`、`(a, b) => a + b`、`() => (x) => x + 1`。
    - **代码块体** `(...) => { ... }`：可包含多条语句，须显式写 `return expression;` 返回值；空块 `() => {}` 或执行到末尾未 `return` 时返回 `null`。
    - **返回映射字面量**：`=>` 后紧跟 `{` 一律按代码块解析；表达式体直接返回映射时须用圆括号包裹，例如 `(x) => ({value: x})`、`() => ({})`。
    - 直接赋给普通变量（`f = (x) => x + 1;` 或 `f ??= (x) => x + 1;`）或 `export f = (x) => x + 1;` 时，诊断与 `to_string(f)` 会借用该变量名，其余匿名函数的诊断名为 `<closure>`。例如 `to_string(() => 1)` 返回 `'<function <closure>>'`。
- 脚本函数的形参名必须唯一，调用时须逐个提供对应的实参。宿主注册回调时也可以用 `Arity::Range` 或 `Arity::AtLeast` 接受不同数量的实参。
- **`return` 与返回值**：`return expression;` 可在**脚本顶层或代码块函数体内**使用，立即结束当前脚本或函数并返回 `expression` 的值。
- 单独写 `return;` 或执行到脚本/代码块函数体末尾未遇到 `return` 时，**统一返回 `null`**（不会隐式返回最后一条语句的值；仅表达式体箭头函数 `(...) => expression` 隐式返回其表达式值）。
- 顶层提前 `return` 时，此前已执行的 `export` 语句结果仍保留在模块导出表中。

```text
fn make_record(x) { y = x * 2; return {value: y}; }
fn noop() {}
fn fallthrough() { x = 42; }
square = (a) => a * a;
wrap = (x) => ({value: x});
return [make_record(3).value, noop(), fallthrough(), square(4), wrap(7).value];
# => [6, null, null, 16, 7]
```

- **函数调用**统一使用圆括号，如 `add(2, 3)`、`noop()`、`make()(6)`、`((x) => x + 1)(3)`（表达式体箭头函数立即调用时须加外层括号）。
- 求值顺序为先求被调函数表达式，再从左向右依次求值各个实参，最后执行调用。
- 被调表达式成功求值后，虚拟机会等所有实参求值完毕，再检查该值能否调用以及实参数量是否匹配。例如 `length(1, 1 / 0)` 会先报告除零错误。
- 字段调用 `object.f(x)` 会取出字段中的函数，再以 `x` 为唯一实参调用。例如 `operation_map = {twice: (x) => x * 2};` 之后，`operation_map.twice(3)` 得到 `6`。标准库同样按签名显式传参，如 `list.map(item_list, f)`。
- 括号内支持换行和末尾尾随逗号。

---

## 7. 作用域与闭包

- **函数级作用域**：整个脚本顶层为一个作用域，每个函数各自拥有独立的作用域。`if` / `for` / `while` 块**不创建新作用域**，块内赋值的变量属于所在的函数或模块。
- **动态初始化检查**：如果变量仅在某个未执行的分支中赋值，后续读取会报运行错误（`variable '...' is uninitialized`）。
- 闭包也会捕获未初始化状态。例如 `if (false) { x = 1; } f = () => x; x = 99; return f();` 在 `f` 读取 `x` 时出错。要让闭包捕获一个可用的空值，可在定义闭包前显式写 `x = null;`。
- 编译器按源码顺序解析名称，先查当前函数和外层已建立的词法绑定。其余名称从本次模块运行取得的宿主全局表查找，闭包保留定义时的这份全局表。即使某个具名函数写在同一文件中，也应先声明再调用。
- 具名函数可以通过自己的名字递归，外部重绑定后，之前取得的引用仍可递归。若形参恰与函数同名，函数体内该名字指向形参。
- **按值捕获闭包**：创建函数时，按**定义那一刻的值**捕获外层局部变量，后续修改外层变量不会影响已创建的闭包；每次调用闭包都会重新建立局部状态，调用间互不污染。

```text
base = 3;
next = () => {
  base += 1;
  return base;
};

base = 20;
return [next(), next(), base];  # => [4, 4, 20]
```

匿名函数赋给已有变量时，右侧可以引用该变量先前的值。下面的第二个 `scale` 捕获了第一个函数。首次赋值的匿名函数没有自己的递归绑定，需要通过自身名称递归时用 `fn` 声明。

```text
scale = (n) => n * 2;
scale = (n) => scale(n) + 1;
return scale(5);  # => 11
```

### 闭包内的变量赋值<!-- id:closure-assignment -->

假设外层函数有一个形参 `x`，内层闭包没有同名形参。在闭包内给 `x` 赋值，可能会新建局部变量，也可能会修改捕获的副本。两种情况都不会改变外层形参的值。

- **普通赋值**先解析右侧。若闭包内还没有绑定 `x`，写 `x = 2;` 会新建局部变量。若闭包此前已经读取并捕获了外层的 `x`，赋值就会更新本次调用中的副本。
- **复合赋值**（包括 `??=`）要先读取原值。若闭包第一次使用 `x` 时就写 `x += 1;`，它会捕获外层形参。写成 `x = x + 1;` 效果相同，因为右侧也读取了 `x`。

下面的形参 `length` 与内置全局函数同名。闭包先读取这个形参，每次调用都从捕获的 `4` 开始计算。

```text
fn make_next(length) {
  return () => {
    length += 1;
    return length;
  };
}

next = make_next(4);
return [next(), next()];  # => [5, 5]
```

如果把 `length += 1;` 换成 `length = 5;`，闭包就会新建名为 `length` 的局部变量，与只读全局函数重名。`make_next(4)` 仍能创建闭包，但调用 `next()` 时，引擎会在执行函数体前报错（`cannot assign to read-only global variable 'length'`）。要避免冲突，可以给局部变量换个名字，例如 `count = 5; return count;`。

---

## 8. 模块导入与导出

### 8.1 导入 `import`

默认引擎提供 `list`、`map`、`math`、`string` 四个模块，详见[标准库文档](standard/README.md)。

- `import` 必须集中在脚本顶层其他语句之前。前面或两次导入之间允许空白、注释和空分号。
- `import name;` 按名称在执行引擎的注册表中查找模块，绑定为 `name`。`import name as alias;` 将其绑定为 `alias`。加载其他脚本文件时，由宿主读取源码、运行脚本，再用 `register_module_export` 注册其导出表。
- 导入后的模块是普通局部只读绑定（类型为 `Module`）：同一模块顶层不得重复导入同名绑定，也不得重新赋值、`export name = ...`、声明同名具名函数或用作顶层 `for` 循环变量（含双变量形式的任一位置；函数体内部形参或局部变量可正常遮蔽）；可被当前脚本内的函数闭包捕获，支持 `module.member` 与 `module['member']` 访问。
- 导入不存在的模块触发运行错误（`unknown module '...'`）。
- 同一个模块可以用不同别名导入多次。脚本中的模块值支持按名称读取成员，对模块调用 `length`、用 `for` 遍历模块或在 `in` 右侧使用模块都会报运行错误。

```text
import math;
import math as numeric;

return [math == numeric, type(math), to_string(math)];  # => [true, 'Module', '<module math>']
```

### 8.2 导出 `export`

- 只能在脚本顶层语句使用（函数体或 `if` / `while` / `for` 代码块内使用报语法错误）。
- `export fn name(parameter_list) { ... }` 声明并导出函数。`export name = expression;` 绑定并导出变量。`export name;` 导出已有绑定（局部变量、宿主全局或已导入的模块）。
- 导出表保存执行到 `export` 时的值。如需让宿主读到后续赋值的结果，再执行一次 `export name;`。脚本提前 `return` 时，只有已执行的导出出现在表中。

```text
version = 1;
export version;
version = 2;
export fn add_version(n) { return n + version; }

# 宿主通过 module.get("version") 读到 1，add_version 捕获的是 2。
return add_version(10);  # => 12
```

---

## 9. 错误类别与运行限制

编译或执行失败时，宿主从 `Error.kind` 取得分类。`compile_with_name` 指定的源码名会随错误返回。行号和列号从 1 开始，列按 Unicode 标量计数。主位置指出出错之处，`trace` 按由内向外的顺序列出脚本调用者的位置。

### 9.1 错误类别（`ErrorKind`）

| 类别      | 触发条件举例                                                                                                                    |
|-----------|---------------------------------------------------------------------------------------------------------------------------------|
| `Syntax`  | 缺少分号、重复形参/循环变量/映射键、块内导入导出、循环外 `break;`、给导入绑定重新赋值、独立的裸值表达式、管道漏写或越界使用 `$` |
| `Runtime` | 全局名称冲突、未知名称或模块、读取缺失键、修改模块成员、参数个数或类型不符、除零、整数溢出、浮点结果非有限、下标越界            |
| `Limit`   | 超过 `Limit` 中的配额或实现中的固定结构上限                                                                                     |
| `Host`    | Rust 回调返回 `Err(String)`，消息中带有注册的函数名                                                                             |

### 9.2 执行预算与固定结构上限

宿主可通过 `Engine::with_limit` 配置 `Limit` 字段。标注为固定值的上限由引擎统一执行。

| 限制项                      | 默认值 / 固定值 | 作用范围                                                                                                       |
|-----------------------------|-----------------|----------------------------------------------------------------------------------------------------------------|
| `Limit::max_source_byte`    | `256 KiB`       | 编译时单份 UTF-8 源码的字节数                                                                                  |
| `Limit::max_step`           | `100,000`       | 一次模块运行或一次从 Rust 发起的函数调用。执行字节码、分配局部槽位及复制集合等操作消耗工作单位                 |
| `Limit::max_call_depth`     | `64`            | 同时活跃的脚本帧数，包括正在执行的模块顶层                                                                     |
| 内置调用深度上限            | `64`（固定）    | 同时活跃的内置函数调用数，独立于脚本帧数                                                                       |
| `Limit::max_collection_len` | `16,384`        | 每个列表的元素数或每个映射的键数                                                                               |
| `Limit::max_string_byte`    | `1 MiB`         | 每个字符串及每个映射键的 UTF-8 字节数                                                                          |
| 结构递归嵌套上限            | `48`（固定）    | 配对定界符、解析和编译递归深度分别计数，外层结构也占用深度。赋值路径最多含 48 个字段或下标                     |
| 左结合链 / 分支链上限       | `512`（固定）   | 二元运算、管道、调用和下标链的操作数，以及 `if / else if` 的条件分支数。表达式链超限时，错误指向第 513 个操作 |
| 复合值嵌套深度上限          | `64`（固定）    | 列表、映射、模块成员与闭包捕获的运行时嵌套深度                                                                 |

`max_call_depth` 设为 1 时，模块顶层在 `import list;` 后可以执行 `list.map(['ab'], length)`。若回调是脚本闭包，进入闭包还需要一帧。

`max_step` 也计入调用准备和局部槽位。以 `return 1 |> $;` 为例，顶层调用和一个管道槽位各占一步，加载常量、管道存取和返回共四步。预算为 6 时成功，为 5 时在 `return` 处报错。

模块的成员数量独立于映射条目上限。读取模块成员时，引擎检查该值的字符串字节数、集合大小和浮点数有效性。赋值过程中读取模块成员也会执行这些检查，包括沿路径读取中间值和复合赋值读取旧值。模块成员始终只读。

脚本内的嵌套调用共用本次执行的预算，Rust 回调自身的耗时、内存和外部副作用由宿主管理。

---

## 10. 简明语法总览（EBNF）

`{ ... }` 表示重复零次或多次，`[ ... ]` 表示可选，引号内为脚本原文。`IDENT` 是第 1 节的非保留字标识符。`INT`、`FLOAT` 和 `STRING` 按第 2 节读入，数字前的负号是单独的词元。

```ebnf
program                   = { ";" | import_statement } { ";" | export_statement | statement } ;
block                     = "{" { ";" | statement } "}" ;
import_statement          = "import" IDENT [ "as" IDENT ] ";" ;
export_statement          = "export" ( function_declaration | IDENT [ "=" expression ] ";" ) ;
function_declaration      = "fn" IDENT "(" [ parameter_list ] ")" block ;

statement                 = function_declaration
                           | if_statement
                           | "while" "(" expression ")" block
                           | "for" "(" IDENT [ "," IDENT ] "in" expression ")" block
                           | "break" ";"
                           | "continue" ";"
                           | "return" [ expression ] ";"
                           | place assignment_operator expression ";"
                           | IDENT "??=" expression ";"
                           | expression ";" ;                 (* 忽略外层分组括号后，最外层必须是函数调用 *)

assignment_operator       = "=" | "+=" | "-=" | "*=" | "/=" | "%=" ;
place                     = IDENT { "[" expression "]" | "." IDENT } ;
parameter_list            = IDENT { "," IDENT } [ "," ] ;

expression                = pipe_expression ;
pipe_expression           = conditional_expression { "|>" conditional_expression } ;
conditional_expression    = coalesce_expression [ "?" conditional_expression ":" conditional_expression ] ;
coalesce_expression       = or_expression { "??" or_expression } ;
or_expression             = and_expression { "||" and_expression } ;
and_expression            = comparison_expression { "&&" comparison_expression } ;
comparison_expression     = range_expression [ ( "==" | "!=" | "<" | "<=" | ">" | ">=" | "in" ) range_expression ] ;
range_expression          = additive_expression [ ( ".." | "..=" ) additive_expression ] ;
additive_expression       = multiplicative_expression { ( "+" | "-" ) multiplicative_expression } ;
multiplicative_expression = prefix_expression { ( "*" | "/" | "%" ) prefix_expression } ;
prefix_expression         = ( "-" | "!" ) prefix_expression | postfix ;

postfix                   = primary { "(" [ argument_list ] ")"
                                     | "[" expression "]"
                                     | "." IDENT } ;
argument_list             = expression { "," expression } [ "," ] ;

primary                   = "null" | "true" | "false" | INT | FLOAT | STRING | IDENT | "$"
                           | "(" expression ")"
                           | "[" [ argument_list ] "]"
                           | "{" [ map_entry_list ] "}"
                           | arrow_function ;

arrow_function            = "(" [ parameter_list ] ")" "=>" ( block | expression ) ;
map_entry_list            = map_entry { "," map_entry } [ "," ] ;
map_entry                 = ( IDENT | STRING ) ":" expression ;
if_statement              = "if" "(" expression ")" block [ "else" ( if_statement | block ) ] ;
```

> **文法补充约束**
>
> `arrow_function` 中 `=>` 后若紧跟 `{` 一律按 `block` 解析，表达式体直接返回映射时须写成 `({ ... })`。`pipe_expression` 每级右侧必须至少出现一次属于本级的 `$`，且 `$` 仅在当前函数内的管道右侧有效。双变量 `for` 的两个循环变量名不得相同，赋值目标必须从变量开始，`break` 和 `continue` 必须位于当前函数或脚本的循环内。

<!-- markdown-only -->

标准库与全局函数见[标准库文档](standard/README.md)。Rust 端的编译、调用及错误处理见[宿主指南](embedding.md)。完整脚本见[模块及限额示例](../examples/report.ime)。

<!-- /markdown-only -->
