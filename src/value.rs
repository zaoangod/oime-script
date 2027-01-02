//! 脚本与宿主共用的值表示、构造、类型访问器与转换。

mod collection;
mod comparison;

use std::{collections::BTreeMap, fmt, sync::Arc};

use crate::{code::Chunk, library::BuiltinFunction};

pub(crate) use collection::{Collection, ValueBound};

/// 宿主函数或内置函数接受的实参数量。虚拟机在调用前检查此约束。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arity {
    /// 恰好 `count` 个参数。
    Exact(usize),
    /// 从 `min` 到 `max` 个参数，包含两端。构造时应满足 `min <= max`。
    Range(usize, usize),
    /// 至少 `min` 个参数。
    AtLeast(usize),
}

impl Arity {
    pub(crate) fn is_valid_count(self, count: usize) -> bool {
        match self {
            Self::Exact(arity) => count == arity,
            Self::Range(min, max) => count >= min && count <= max,
            Self::AtLeast(min) => count >= min,
        }
    }

    pub(crate) fn describe(self) -> String {
        match self {
            Self::Exact(1) => "1 argument".to_owned(),
            Self::Exact(count) => format!("{count} arguments"),
            Self::Range(min, max) => format!("{min} to {max} arguments"),
            Self::AtLeast(1) => "at least 1 argument".to_owned(),
            Self::AtLeast(min) => format!("at least {min} arguments"),
        }
    }
}

/// 脚本的整数范围。迭代时按起止值决定方向，每次递增或递减 1。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntRange {
    /// 起点。对于非空范围，它是迭代产生的第一个值。
    pub start: i64,
    /// 终点。是否产生此值由 [`inclusive`](Self::inclusive) 决定。
    pub end: i64,
    /// `true` 对应脚本的 `start..=end`，`false` 对应 `start..end`。
    pub inclusive: bool,
}

impl IntRange {
    pub(crate) fn len(self) -> u128 {
        u128::from(self.start.abs_diff(self.end)) + u128::from(self.inclusive)
    }
}

/// 宿主持有的脚本值。文本、集合、模块及闭包在克隆时共享存储。
///
/// `From` 支持布尔值、`i32`、`i64`、`f64`、文本、[`IntRange`] 和 `Vec<Value>`。
/// 可以用 [`Value::list`]、[`Value::map`] 构造嵌套数据，再通过对应的访问器借用内容。
///
/// [`PartialEq`] 沿用脚本的相等规则。整数与浮点数按数值比较，列表和映射按内容递归比较，
/// 函数与模块按对象身份比较。`Display` 与脚本 `to_string` 共用显示格式，集合只显示类型和长度。
///
/// ```
/// use oime_script::Value;
///
/// let score_list = Value::list([80.into(), 95.into()]);
/// let row = Value::map([("name", "林".into()), ("score_list", score_list)]);
/// let field_map = row.as_map().unwrap();
/// assert_eq!(field_map["name"].as_str(), Some("林"));
/// assert_eq!(field_map["score_list"].as_list().unwrap()[1].as_i64(), Some(95));
/// ```
#[derive(Clone)]
pub struct Value {
    pub(crate) data: Data,
}

/// 引擎内部通用的有序字符串键映射，用于脚本映射、模块成员、全局表和导出表。
pub(crate) type ValueMap = BTreeMap<Arc<str>, Value>;

#[derive(Clone)]
pub(crate) enum Data {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    String(Arc<str>),
    List(Arc<Collection<Vec<Value>>>),
    Map(Arc<Collection<ValueMap>>),
    Range(IntRange),
    Module(Arc<ModuleObject>),
    Closure(Arc<Closure>),
    Native(Arc<Native>),
    Builtin(&'static BuiltinFunction),
}

pub(crate) struct ModuleObject {
    pub name: Arc<str>,
    pub member_map: ValueMap,
    depth: usize,
}

pub(crate) struct Closure {
    pub chunk: Arc<Chunk>,
    // 与 chunk.capture_slot_list 顺序一致。None 记录定义时未初始化的绑定，读取时才报错。
    pub capture_list: Vec<Option<Value>>,
    // 编译入口为 None。执行中创建的闭包保存定义帧的全局表，表内值按需检查。
    pub global_map: Option<Arc<ValueMap>>,
    bound: ValueBound,
}

pub(crate) type Callback = dyn Fn(&[Value]) -> Result<Value, String> + Send + Sync;

pub(crate) struct Native {
    pub name: Arc<str>,
    pub arity: Arity,
    pub call: Box<Callback>,
}

impl Value {
    /// 脚本的 `null`，也是 [`Value::default`] 的结果。
    pub const NULL: Self = Self { data: Data::Null };

    pub(crate) fn scalar(data: Data) -> Self {
        Self { data }
    }

    pub(crate) fn from_char(character: char) -> Self {
        let mut buffer = [0; 4];
        let text: &str = character.encode_utf8(&mut buffer);
        Self::from(text)
    }

    /// 此值是否为脚本的 `null`。
    pub fn is_null(&self) -> bool {
        matches!(self.data, Data::Null)
    }
    /// 此值是否为可通过 [`Value::as_module`] 读取成员的模块。
    pub fn is_module(&self) -> bool {
        matches!(self.data, Data::Module(_))
    }
    /// 此值是否为可由 [`Engine::call`](crate::Engine::call) 调用的脚本、宿主或内置函数。
    pub fn is_callable(&self) -> bool {
        matches!(
            self.data,
            Data::Closure(_) | Data::Native(_) | Data::Builtin(_)
        )
    }
    /// 读取 `Int` 的精确值。其他类型（包括 `Float`）返回 `None`。
    pub fn as_i64(&self) -> Option<i64> {
        if let Data::Int(value) = self.data {
            Some(value)
        } else {
            None
        }
    }
    /// 将 `Int` 或 `Float` 读为 `f64`。大整数在此转换中可能损失精度。
    pub fn as_f64(&self) -> Option<f64> {
        match self.data {
            Data::Int(value) => Some(value as f64),
            Data::Float(value) => Some(value),
            _ => None,
        }
    }
    /// 读取 `Bool` 的值。其他类型返回 `None`。
    pub fn as_bool(&self) -> Option<bool> {
        if let Data::Bool(value) = self.data {
            Some(value)
        } else {
            None
        }
    }
    /// 借用 `String` 的 UTF-8 内容。
    pub fn as_str(&self) -> Option<&str> {
        if let Data::String(text) = &self.data {
            Some(text)
        } else {
            None
        }
    }
    /// 按元素顺序借用 `List` 的内容。
    pub fn as_list(&self) -> Option<&[Value]> {
        if let Data::List(list) = &self.data {
            Some(list.as_slice())
        } else {
            None
        }
    }
    /// 借用 `Map` 的键值表，遍历时按字符串键排序。
    pub fn as_map(&self) -> Option<&BTreeMap<Arc<str>, Value>> {
        if let Data::Map(map) = &self.data {
            Some(map)
        } else {
            None
        }
    }
    /// 读取 `Range` 的起点、终点及端点包含方式。
    pub fn as_range(&self) -> Option<IntRange> {
        if let Data::Range(range) = self.data {
            Some(range)
        } else {
            None
        }
    }
    /// 借用脚本 `Module` 值的只读成员表，可用名字查找常量或函数。
    /// 此访问器不执行虚拟机读取成员时的大小和浮点数检查。
    pub fn as_module(&self) -> Option<&BTreeMap<Arc<str>, Value>> {
        if let Data::Module(module) = &self.data {
            Some(&module.member_map)
        } else {
            None
        }
    }
    /// 返回脚本 `type(value)` 使用的类型名，例如 `Int`、`List` 或 `Function`。
    pub fn type_name(&self) -> &'static str {
        match self.data {
            Data::Null => "Null",
            Data::Bool(_) => "Bool",
            Data::Int(_) => "Int",
            Data::Float(_) => "Float",
            Data::String(_) => "String",
            Data::List(_) => "List",
            Data::Map(_) => "Map",
            Data::Range(_) => "Range",
            Data::Module(_) => "Module",
            Data::Closure(_) | Data::Native(_) | Data::Builtin(_) => "Function",
        }
    }

    /// 按迭代顺序收集值，构造脚本列表。
    pub fn list(item_list: impl IntoIterator<Item = Value>) -> Self {
        Self::from(item_list.into_iter().collect::<Vec<_>>())
    }
    /// 构造字符串键的映射。宿主提供重复键时保留该键最后一个值。
    pub fn map<K: Into<Arc<str>>>(pair_list: impl IntoIterator<Item = (K, Value)>) -> Self {
        let entry_iter = pair_list.into_iter().map(|(key, value)| (key.into(), value));
        if matches!(entry_iter.size_hint().1, Some(0..=2)) {
            // 小记录直接建表，省去批量收集的临时缓冲。
            let mut map = BTreeMap::new();
            for (key, value) in entry_iter {
                // 插入前至多已有一项。insert 会保留旧键，重复时先移除以沿用最后一个 Arc。
                if map.first_key_value().is_some_and(|(old, _)| old == &key) {
                    map.pop_first();
                }
                map.insert(key, value);
            }
            Self::from_map(map)
        } else {
            Self::from_map(entry_iter.collect())
        }
    }
    pub(crate) fn from_map(map: ValueMap) -> Self {
        Self::scalar(Data::Map(Arc::new(Collection::map(map))))
    }
    pub(crate) fn module(name: impl Into<Arc<str>>, member_map: ValueMap) -> Self {
        // 嵌套深度包含成员。成员的长度和数值有效性留到实际读取该成员时检查。
        let depth = member_map.values().map(|value| value.bound().depth + 1).max().unwrap_or(1);
        Self {
            data: Data::Module(Arc::new(ModuleObject {
                name: name.into(),
                member_map,
                depth,
            })),
        }
    }
    pub(crate) fn builtin(function: &'static BuiltinFunction) -> Self {
        Self::scalar(Data::Builtin(function))
    }
    pub(crate) fn native<F>(name: Arc<str>, arity: Arity, function: F) -> Self
    where
        F: Fn(&[Value]) -> Result<Value, String> + Send + Sync + 'static,
    {
        if let Arity::Range(min, max) = arity {
            assert!(
                min <= max,
                "invalid Arity::Range({min}, {max}): min must be <= max"
            );
        }
        Self::scalar(Data::Native(Arc::new(Native {
            name,
            arity,
            call: Box::new(function),
        })))
    }
    pub(crate) fn function(chunk: Arc<Chunk>, capture_list: Vec<Option<Value>>, global_map: Option<Arc<ValueMap>>) -> Self {
        let bound = ValueBound::from_child_iter(capture_list.iter().flatten(), 0);
        Self {
            data: Data::Closure(Arc::new(Closure {
                chunk,
                capture_list,
                global_map,
                bound,
            })),
        }
    }
    pub(crate) fn truthy(&self) -> bool {
        !matches!(self.data, Data::Null | Data::Bool(false))
    }
}

impl Default for Value {
    fn default() -> Self {
        Self::NULL
    }
}
impl From<bool> for Value {
    fn from(value: bool) -> Self {
        Self::scalar(Data::Bool(value))
    }
}
impl From<i64> for Value {
    fn from(value: i64) -> Self {
        Self::scalar(Data::Int(value))
    }
}
impl From<i32> for Value {
    fn from(value: i32) -> Self {
        Self::from(i64::from(value))
    }
}
impl From<f64> for Value {
    fn from(value: f64) -> Self {
        Self::scalar(Data::Float(value))
    }
}
impl From<&str> for Value {
    fn from(value: &str) -> Self {
        Self::scalar(Data::String(value.into()))
    }
}
impl From<String> for Value {
    fn from(value: String) -> Self {
        Self::scalar(Data::String(value.into()))
    }
}
impl From<IntRange> for Value {
    fn from(value: IntRange) -> Self {
        Self::scalar(Data::Range(value))
    }
}
/// 接管 `Vec` 的元素缓冲区及其预留容量，列表副本共享这块存储。
impl From<Vec<Value>> for Value {
    fn from(value_list: Vec<Value>) -> Self {
        Self::scalar(Data::List(Arc::new(Collection::list(value_list))))
    }
}

impl fmt::Display for Value {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.data {
            Data::Null => formatter.write_str("null"),
            Data::Bool(value) => write!(formatter, "{value}"),
            Data::Int(value) => write!(formatter, "{value}"),
            Data::Float(value) => {
                let value = if *value == 0.0 {
                    0.0
                } else {
                    *value
                };
                if value.is_finite() && value.fract() == 0.0 {
                    write!(formatter, "{value}.0")
                } else {
                    write!(formatter, "{value}")
                }
            }
            Data::String(text) => formatter.write_str(text),
            Data::List(list) => write!(formatter, "<list of {}>", list.len()),
            Data::Map(map) => write!(formatter, "<map of {}>", map.len()),
            Data::Range(range) => write!(
                formatter,
                "{}..{}{}",
                range.start,
                if range.inclusive {
                    "="
                } else {
                    ""
                },
                range.end
            ),
            Data::Module(module) => write!(formatter, "<module {}>", module.name),
            Data::Closure(closure) => write!(formatter, "<function {}>", closure.chunk.name),
            Data::Native(native) => write!(formatter, "<native {}>", native.name),
            Data::Builtin(builtin) => write!(formatter, "<builtin {}>", builtin.name),
        }
    }
}

impl fmt::Debug for Value {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Data::String(text) = &self.data {
            return fmt::Debug::fmt(text, formatter);
        }
        fmt::Display::fmt(self, formatter)
    }
}

#[cfg(test)]
mod test {
    use std::mem::size_of;

    use super::{Data, Value};

    #[test]
    fn store_only_value_payload_inline() {
        assert_eq!(size_of::<Value>(), size_of::<Data>());
    }
}
