//! 集合存储、写入和资源边界缓存。

use std::{ops::Deref, sync::Arc};

use super::{Data, Value, ValueMap};

impl Value {
    pub(crate) fn has_same_collection_storage(&self, other: &Self) -> bool {
        match (&self.data, &other.data) {
            (Data::List(left), Data::List(right)) => Arc::ptr_eq(left, right),
            (Data::Map(left), Data::Map(right)) => Arc::ptr_eq(left, right),
            _ => false,
        }
    }

    pub(crate) fn bound(&self) -> ValueBound {
        match &self.data {
            Data::List(list) => list.bound,
            Data::Map(map) => map.bound,
            Data::Closure(closure) => closure.bound,
            Data::Module(module) => ValueBound {
                depth: module.depth,
                ..ValueBound::EMPTY
            },
            Data::String(text) => ValueBound {
                string_byte: text.len(),
                ..ValueBound::EMPTY
            },
            Data::Float(number) => ValueBound {
                non_finite: !number.is_finite(),
                ..ValueBound::EMPTY
            },
            Data::Null
            | Data::Bool(_)
            | Data::Int(_)
            | Data::Range(_)
            | Data::Native(_)
            | Data::Builtin(_) => ValueBound::EMPTY,
        }
    }
}

/// 汇总嵌套深度、最大字符串字节数、最大集合长度及非有限浮点标记，供虚拟机常数时间检查。
/// 映射键也参与字节数统计。模块只传递深度，闭包只汇总捕获槽位中的值。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ValueBound {
    pub depth: usize,
    pub string_byte: usize,
    pub collection_len: usize,
    pub non_finite: bool,
}

impl ValueBound {
    const EMPTY: Self = Self {
        depth: 0,
        string_byte: 0,
        collection_len: 0,
        non_finite: false,
    };

    fn container(length: usize) -> Self {
        Self {
            depth: 1,
            collection_len: length,
            ..Self::EMPTY
        }
    }

    fn include(&mut self, bound: Self) {
        self.depth = self.depth.max(bound.depth + 1);
        self.string_byte = self.string_byte.max(bound.string_byte);
        self.collection_len = self.collection_len.max(bound.collection_len);
        self.non_finite |= bound.non_finite;
    }

    fn replace_child<I>(
        &mut self,
        before: Self,
        next: Self,
        length: usize,
        make_child_iter: impl FnOnce() -> I,
    ) where
        I: DoubleEndedIterator<Item = Self>,
    {
        if before == next {
            return;
        }
        self.include(next);
        // 旧边界和新子值共同给出上界。只有旧子值达到上界的维度才可能缩小。
        let mut candidate_bound = *self;
        if before.depth + 1 == self.depth {
            candidate_bound.depth = next.depth + 1;
        }
        if before.string_byte == self.string_byte {
            candidate_bound.string_byte = next.string_byte;
        }
        if before.collection_len == self.collection_len {
            candidate_bound.collection_len = next.collection_len.max(length);
        }
        if before.non_finite {
            candidate_bound.non_finite = next.non_finite;
        }
        if candidate_bound == *self {
            return;
        }

        // 顺序更新时先查集合两端。找到相同的最大值后无需再遍历其余元素。
        let mut child_iter = make_child_iter();
        for child in child_iter.next_back().into_iter().chain(child_iter) {
            candidate_bound.include(child);
            if candidate_bound == *self {
                return;
            }
        }
        *self = candidate_bound;
    }

    pub(super) fn from_child_iter<'a>(
        child_iter: impl Iterator<Item = &'a Value>,
        length: usize,
    ) -> Self {
        let mut bound = Self::container(length);
        for child in child_iter {
            bound.include(child.bound());
        }
        bound
    }

    fn with_key(mut self, key_len: usize) -> Self {
        self.string_byte = self.string_byte.max(key_len);
        self
    }

    fn map_child_bound_iter(inner: &ValueMap) -> impl DoubleEndedIterator<Item = Self> {
        inner
            .iter()
            .map(|(key, value)| value.bound().with_key(key.len()))
    }

    #[inline]
    fn map(inner: &ValueMap) -> Self {
        let mut bound = Self::container(inner.len());
        for child in Self::map_child_bound_iter(inner) {
            bound.include(child);
        }
        bound
    }
}

/// 共享集合只提供只读借用。写入独占集合时同步维护限额信息。
#[derive(Clone)]
pub(crate) struct Collection<T> {
    inner: T,
    bound: ValueBound,
}

impl Collection<Vec<Value>> {
    #[inline]
    pub(super) fn list(inner: Vec<Value>) -> Self {
        let bound = ValueBound::from_child_iter(inner.iter(), inner.len());
        Self { inner, bound }
    }

    pub(crate) fn push(&mut self, value: Value) {
        self.bound.include(value.bound());
        self.inner.push(value);
        self.bound.collection_len = self.bound.collection_len.max(self.inner.len());
    }

    // 取出子值期间保留原边界，回填时由调用方传回取出前的子值边界。
    pub(crate) fn take_for_update(&mut self, index: usize) -> Value {
        std::mem::take(&mut self.inner[index])
    }

    pub(crate) fn set(&mut self, index: usize, value: Value, previous: Option<ValueBound>) {
        let next = value.bound();
        let old = std::mem::replace(&mut self.inner[index], value);
        let before = previous.unwrap_or_else(|| old.bound());
        self.bound
            .replace_child(before, next, self.inner.len(), || {
                self.inner.iter().map(Value::bound)
            });
    }
}

impl Collection<ValueMap> {
    #[inline]
    pub(super) fn map(inner: ValueMap) -> Self {
        let bound = ValueBound::map(&inner);
        Self { inner, bound }
    }

    pub(crate) fn take_for_update(&mut self, key: &str) -> Option<Value> {
        self.inner.get_mut(key).map(std::mem::take)
    }

    pub(crate) fn set(&mut self, key: Arc<str>, value: Value, previous: Option<ValueBound>) {
        let key_len = key.len();
        let next = value.bound().with_key(key_len);
        let old = self.inner.insert(key, value);
        let before = previous.or_else(|| old.as_ref().map(Value::bound));
        if let Some(before) = before {
            self.bound
                .replace_child(before.with_key(key_len), next, self.inner.len(), || {
                    ValueBound::map_child_bound_iter(&self.inner)
                });
        } else {
            self.bound.include(next);
            self.bound.collection_len = self.bound.collection_len.max(self.inner.len());
        }
    }
}

impl<T> Deref for Collection<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

#[cfg(test)]
mod test {
    use std::sync::Arc;

    use super::{Data, Value, ValueBound};

    #[test]
    fn distinguish_collection_identity_from_value_equality() {
        let list = || Value::list([1.into()]);
        let map = || Value::map([("key", 1.into())]);
        for (value, other) in [(list(), list()), (map(), map())] {
            assert_eq!(value, other);
            assert!(value.has_same_collection_storage(&value.clone()));
            assert!(!value.has_same_collection_storage(&other));
        }
    }

    #[test]
    fn scan_once_when_replacing_the_last_maximum() {
        let mut item_list = vec![Value::from("aa"); 1024];
        let mut bound = ValueBound::from_child_iter(item_list.iter(), item_list.len());
        let mut visit_count = 0;
        for index in 0..item_list.len() {
            let before = std::mem::replace(&mut item_list[index], "b".into()).bound();
            bound.replace_child(before, item_list[index].bound(), item_list.len(), || {
                item_list
                    .iter()
                    .map(Value::bound)
                    .inspect(|_| visit_count += 1)
            });
            assert_eq!(
                bound.string_byte,
                if index == item_list.len() - 1 { 1 } else { 2 }
            );
        }
        assert!(visit_count <= 2 * item_list.len());
    }

    #[test]
    fn compare_list_bound_with_full_scan_after_push_and_replace() {
        let Data::List(mut list) = Value::list([]).data else {
            unreachable!()
        };
        let list = Arc::get_mut(&mut list).unwrap();
        let child_list = Value::list([Value::from(f64::NAN), "long".into(), 0.into(), 1.into()]);
        for value in [child_list.clone(), "abc".into(), child_list] {
            list.push(value);
            assert_eq!(
                list.bound,
                ValueBound::from_child_iter(list.iter(), list.len())
            );
        }
        let previous = list.take_for_update(0).bound();
        list.set(0, Value::NULL, Some(previous));
        assert_eq!(
            list.bound,
            ValueBound::from_child_iter(list.iter(), list.len())
        );
        list.set(2, Value::list([Value::list([])]), None);
        assert_eq!(
            list.bound,
            ValueBound::from_child_iter(list.iter(), list.len())
        );
        list.set(2, Value::NULL, None);
        assert_eq!(
            list.bound,
            ValueBound::from_child_iter(list.iter(), list.len())
        );
    }

    #[test]
    fn retain_key_size_and_discard_old_child_bound_on_map_replace() {
        let child_list = Value::list([Value::from(f64::INFINITY), "longer".into(), 1.into()]);
        let Data::Map(mut map) = Value::map([("k", child_list)]).data else {
            unreachable!()
        };
        let map = Arc::get_mut(&mut map).unwrap();
        map.set("key".into(), "v".into(), None);
        let previous = map.take_for_update("k").unwrap().bound();
        map.set("k".into(), Value::NULL, Some(previous));
        assert_eq!(
            map.bound,
            ValueBound {
                depth: 1,
                collection_len: 2,
                string_byte: 3,
                non_finite: false
            }
        );
    }
}
