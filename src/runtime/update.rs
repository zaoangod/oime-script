//! 值的索引读取、映射写入及嵌套路径更新。

use std::sync::Arc;

use super::{Budget, Fault, RuntimeResult};
use crate::{
    Value,
    syntax::Binary,
    value::{Collection, Data, ValueBound, ValueMap},
};

impl Budget<'_> {
    #[inline]
    fn map_key<'k>(&mut self, key: &'k Value) -> RuntimeResult<&'k str> {
        let key = key
            .as_str()
            .ok_or_else(|| Fault::runtime("map key must be a string"))?;
        self.check_byte(key.len())?;
        Ok(key)
    }

    pub fn index(&mut self, object: &Value, key: &Value) -> RuntimeResult<Value> {
        match &object.data {
            Data::Map(map) => {
                let key = self.map_key(key)?;
                map.get(key).cloned().ok_or_else(|| missing_map_key(key))
            }
            Data::Module(module) => {
                let key = key
                    .as_str()
                    .ok_or_else(|| Fault::runtime("module member name must be a string"))?;
                self.check_byte(key.len())?;
                let member = module.member_map.get(key).ok_or_else(|| {
                    Fault::runtime(format!("module '{}' has no member '{key}'", module.name))
                })?;
                // 模块成员按需检查，路径更新和复合赋值读取的成员不会经过虚拟机入栈检查。
                self.check(member)?;
                Ok(member.clone())
            }
            Data::List(list) => Ok(list[offset(key, list.len())?].clone()),
            Data::String(text) => {
                self.check_byte(text.len())?;
                string_char(text, key).map(Value::from_char)
            }
            _ => Err(Fault::runtime(format!(
                "cannot index {}",
                object.type_name()
            ))),
        }
    }

    // 独占父容器时移出子值，避免父容器本身的引用触发子容器复制。
    // 路径更新失败会丢弃整个临时根，空槽不会被脚本观察到。
    fn take_child(&mut self, object: &mut Value, key: &Value) -> RuntimeResult<Value> {
        if let Data::List(list) = &mut object.data
            && let Some(list) = Arc::get_mut(list)
        {
            return Ok(list.take_for_update(offset(key, list.len())?));
        }
        if let Data::Map(map) = &mut object.data
            && let Some(map) = Arc::get_mut(map)
        {
            let key = self.map_key(key)?;
            return map.take_for_update(key).ok_or_else(|| missing_map_key(key));
        }
        self.index(object, key)
    }

    /// 路径赋值和 map.set 共用写入逻辑。复合赋值和路径回填已读到旧值，
    /// 只有未提供旧边界时才需要查找键，判断是否增加映射长度。
    #[inline]
    pub(crate) fn set_map_entry(
        &mut self,
        map: &mut Arc<Collection<ValueMap>>,
        key: Arc<str>,
        value: Value,
        previous: Option<ValueBound>,
    ) -> RuntimeResult<()> {
        self.check_byte(key.len())?;
        let insert = previous.is_none() && !map.contains_key(&key);
        self.check_item(map.len() + usize::from(insert))?;
        Arc::make_mut(map).set(key, value, previous);
        Ok(())
    }

    fn replace(
        &mut self,
        mut object: Value,
        key: Value,
        value: Value,
        previous: Option<ValueBound>,
    ) -> RuntimeResult<Value> {
        // 共享与独占的容器按同一规则扣费，实际写入时才按需复制。
        match &mut object.data {
            Data::List(list) => {
                let index = offset(&key, list.len())?;
                self.check_item(list.len())?;
                Arc::make_mut(list).set(index, value, previous);
            }
            Data::Map(map) => {
                let Data::String(key) = key.data else {
                    return Err(Fault::runtime("map key must be a string"));
                };
                self.set_map_entry(map, key, value, previous)?;
            }
            Data::Module(_) => return Err(Fault::runtime("cannot modify a module")),
            _ => return Err(Fault::runtime("indexed assignment requires a list or map")),
        }
        self.check(&object)?;
        Ok(object)
    }

    /// 调用前根值、各级键和右侧表达式均已求值。此处才沿路径查找并检查下标。
    /// 复合赋值还需读取末端旧值，普通赋值可新增末端映射键。逐层回填成功后返回新根。
    pub fn update(
        &mut self,
        mut object: Value,
        mut key_iter: impl DoubleEndedIterator<Item = Value> + ExactSizeIterator,
        operator: Option<Binary>,
        right_value: Value,
    ) -> RuntimeResult<Value> {
        let last = key_iter
            .next_back()
            .expect("a compiled assignment path has a key");
        let mut parent_stack = Vec::with_capacity(key_iter.len());
        for key in key_iter {
            let next = self.take_child(&mut object, &key)?;
            parent_stack.push((object, key, next.bound()));
            object = next;
        }
        let (leaf_value, before) = if let Some(operator) = operator {
            let previous = self.index(&object, &last)?;
            // 仅映射需要记录键已存在。列表可在覆盖原槽时直接读取旧边界。
            let previous_bound = matches!(object.data, Data::Map(_)).then(|| previous.bound());
            (
                self.binary(operator, previous, right_value)?,
                previous_bound,
            )
        } else {
            (right_value, None)
        };
        let mut new_root = self.replace(object, last, leaf_value, before)?;
        for (parent, key, before) in parent_stack.into_iter().rev() {
            new_root = self.replace(parent, key, new_root, Some(before))?;
        }
        Ok(new_root)
    }
}

fn missing_map_key(key: &str) -> Fault {
    Fault::runtime(format!("missing map key '{key}'"))
}

fn integer_index(key: &Value) -> RuntimeResult<i64> {
    key.as_i64()
        .ok_or_else(|| Fault::runtime("index must be an integer"))
}

fn invalid_index(index: i64, length: usize) -> Fault {
    Fault::runtime(format!("index {index} out of bounds for length {length}"))
}

fn string_char(text: &str, key: &Value) -> RuntimeResult<char> {
    let index = integer_index(key)?;
    let character = match index {
        0.. => usize::try_from(index)
            .ok()
            .and_then(|position| text.chars().nth(position)),
        -32..=-1 => text.chars().nth_back((-index - 1) as usize),
        _ => {
            // 一个 Unicode 标量至多占 4 字节。只统计能覆盖目标的后缀，
            // 越界时后缀必为全文，错误中仍能给出准确的标量总数。
            let byte_count = index.unsigned_abs().saturating_mul(4);
            let start = (text.len() as u64).saturating_sub(byte_count) as usize;
            let suffix = &text[text.floor_char_boundary(start)..];
            let position = resolve_index(index, suffix.chars().count())?;
            suffix.chars().nth(position)
        }
    };
    character.ok_or_else(|| invalid_index(index, text.chars().count()))
}

fn offset(key: &Value, length: usize) -> RuntimeResult<usize> {
    resolve_index(integer_index(key)?, length)
}

fn resolve_index(index: i64, length: usize) -> RuntimeResult<usize> {
    let position = if index < 0 {
        length as i128 + i128::from(index)
    } else {
        i128::from(index)
    };
    usize::try_from(position)
        .ok()
        .filter(|&offset| offset < length)
        .ok_or_else(|| invalid_index(index, length))
}
