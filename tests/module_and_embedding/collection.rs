use std::sync::Arc;

use oime_script::{Engine, ErrorKind, Limit, Value};

#[test]
fn reuse_host_list_buffer_across_script_copy() {
    let mut value_list = Vec::with_capacity(8);
    value_list.extend([Value::from(1), Value::from(2)]);
    let buffer = value_list.as_ptr();

    let mut engine = Engine::new();
    engine.set_global("item_list", value_list);
    let result = engine
        .eval("copy = item_list; copy[1] = 9; return [item_list, copy];")
        .unwrap();
    let result_list = result.as_list().unwrap();
    let original = result_list[0].as_list().unwrap();
    assert_eq!(original.as_ptr(), buffer);
    assert_eq!(original, &[Value::from(1), Value::from(2)]);
    assert_eq!(result_list[1], Value::list([1.into(), 9.into()]));
}

#[test]
fn reuse_unique_list_buffer_on_update() {
    for source in [
        "item_list = load(); item_list[-1] += 5; return item_list;",
        "row_list = [{item_list: load()}]; row_list[0].item_list[-1] += 5; return row_list[0].item_list;",
    ] {
        let mut engine = Engine::new();
        let value_list = vec![Value::from(1), Value::from(2)];
        let buffer = value_list.as_ptr();
        let input = std::sync::Mutex::new(Some(value_list));
        engine.register_fn("load", 0, move |_| {
            Ok(input.lock().unwrap().take().unwrap().into())
        });
        let result = engine.eval(source).unwrap();
        assert_eq!(result.as_list().unwrap().as_ptr(), buffer, "{source}");
        assert_eq!(result, Value::list([1.into(), 7.into()]));
    }
}

#[test]
fn reuse_unique_storage_on_direct_and_pipe_update() {
    for source in [
        "import list; item_list = load(); item_list = list.push(item_list, item_list[0] + 1); return item_list;",
        "import list; add = list.push; item_list = load(); item_list = item_list |> add($, $[0] + 1); return item_list;",
    ] {
        let mut engine = Engine::new();
        let mut item_list = Vec::with_capacity(2);
        item_list.push(Value::from(1));
        let buffer = item_list.as_ptr();
        let input = std::sync::Mutex::new(Some(item_list));
        engine.register_fn("load", 0, move |_| {
            Ok(input.lock().unwrap().take().unwrap().into())
        });
        let result = engine.eval(source).unwrap();
        assert_eq!(result.as_list().unwrap().as_ptr(), buffer, "{source}");
        assert_eq!(result, Value::list([1.into(), 2.into()]));
    }
    let mut engine = Engine::new();
    let map = Value::map([("n", 2.into())]);
    let storage = std::ptr::from_ref(map.as_map().unwrap());
    let input = std::sync::Mutex::new(Some(map));
    engine.register_fn("load", 0, move |_| {
        Ok(input.lock().unwrap().take().unwrap())
    });
    let result = engine
        .eval(
            "import map; entry_map = load();
             entry_map = map.set(entry_map, 'n', entry_map.n + 1);
             entry_map = entry_map |> map.set($, 'other', $.n);
             return entry_map;",
        )
        .unwrap();
    assert!(std::ptr::eq(result.as_map().unwrap(), storage));
    assert_eq!(result, Value::map([("n", 3.into()), ("other", 3.into())]));
}

#[test]
fn preserve_snapshot_and_allow_self_reference_on_collection_update() {
    let engine = Engine::new();
    let result = engine
        .eval(
            "import list; import map;
             item_list = [1]; entry_map = {n: 1}; snapshot = () => [item_list, entry_map];
             item_list = list.push(item_list, 2);
             entry_map = entry_map |> map.set($, 'n', $.n + 1);
             item_list = item_list |> list.push($, $);
             entry_map = map.set(entry_map, 'old', entry_map);
             return [snapshot(), item_list, entry_map];",
        )
        .unwrap();
    assert_eq!(
        result,
        engine
            .eval("return [[[1], {n: 1}], [1, 2, [1, 2]], {n: 2, old: {n: 2}}];")
            .unwrap()
    );
}

#[test]
fn recover_after_update_error_and_honor_host_override() {
    let mut engine = Engine::with_limit(Limit {
        max_collection_len: 2,
        ..Limit::default()
    });
    let program = engine
        .compile_with_name(
            "import list; import map;
             export fn add(item_list) { item_list = item_list |> list.push($, 2); return item_list; }
             export fn put(entry_map, key) { entry_map = map.set(entry_map, key, 2); return entry_map; }",
            "update.ime",
        )
        .unwrap();
    let module = engine.run(&program).unwrap();
    let full = Value::list([0.into(), 1.into()]);
    let error = module.call("add", std::slice::from_ref(&full)).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Limit);
    assert_eq!(error.location.line, 2);
    assert_eq!(full, Value::list([0.into(), 1.into()]));
    let old = Value::map([("k", 1.into())]);
    let error = module.call("put", &[old.clone(), 1.into()]).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Runtime);
    assert_eq!(error.location.line, 3);
    assert_eq!(
        module.call("put", &[old.clone(), "k".into()]).unwrap(),
        Value::map([("k", 2.into())])
    );
    assert_eq!(old.as_map().unwrap()["k"], 1.into());
    engine.register_module("list", |module| {
        module.register_fn("push", 2, |argument_list| Ok(argument_list[1].clone()));
    });
    assert_eq!(
        engine
            .eval("import list; item_list = []; item_list = list.push(item_list, 42); return item_list;")
            .unwrap(),
        42.into()
    );
}

#[test]
fn retain_last_duplicate_key_and_value_bound_in_host_map() {
    let first: Arc<str> = Arc::from("k");
    let last: Arc<str> = Arc::from("k");
    let map = Value::map([(first, f64::NAN.into()), (last.clone(), 42.into())]);
    let entry_map = map.as_map().unwrap();
    assert_eq!(entry_map.len(), 1);
    assert!(Arc::ptr_eq(entry_map.first_key_value().unwrap().0, &last));

    let mut engine = Engine::new();
    engine.set_global("data", map);
    assert_eq!(engine.eval("return data.k;").unwrap(), 42.into());
}
