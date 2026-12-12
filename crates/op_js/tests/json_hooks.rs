use op_js::{JsErrorKind, JsRuntime, JsValue};

fn check(source: &str) {
    let value = JsRuntime::new().eval_script(source).unwrap();
    assert_eq!(value, JsValue::Boolean(true));
}

#[test]
fn stringify_observes_key_order_wrappers_and_indentation() {
    check(
        r#"
        let value = JSON.parse('{"z":3,"2":true,"1":null,"x":1,"z":2}');
        let other = {a:1, b:{a:2, c:3}, c:4};
        JSON.stringify(value) === '{"1":null,"2":true,"z":2,"x":1}' &&
        JSON.stringify(other, ['b', 'a', 'b', true], 2) ===
           '{\n  "b": {\n    "a": 2\n  },\n  "a": 1\n}' &&
        JSON.stringify(other, []) === '{}' &&
        JSON.stringify([1, , function(){}, Symbol("x")], []) === '[1,null,null,null]' &&
        JSON.stringify([new Boolean(false), new Number(3), new String('x')]) === '[false,3,"x"]' &&
        JSON.stringify([1], null, 20) === '[\n          1\n]' &&
        JSON.stringify([1], null, '1234567890zz') === '[\n12345678901\n]'
        "#,
    );
}

#[test]
fn stringify_runs_getters_then_to_json_then_replacer_with_correct_receivers() {
    check(
        r#"
        let trace = '', item = {tag:'ok', toJSON(k){ trace += this.tag + k; return 5; }};
        let source = {get x() { trace += 'get'; return item; }, skip:1};
        let result = JSON.stringify(source, function(k,v) {
            if (k === '') { if (this[''] !== source) throw 1; return v; }
            if (this !== source) throw 2;
            trace += k;
            if (k === 'x') return v + 1;
        });
        result === '{"x":6}' && trace === 'getokxxskip' &&
        JSON.stringify(null, (k,v) => k === '' ? [null] : 42) === '[42]' &&
        JSON.stringify({toJSON:false}) === '{"toJSON":false}' &&
        JSON.stringify({toJSON:/re/}) === '{"toJSON":{}}'
        "#,
    );
}

#[test]
fn revive_is_postorder_deletes_without_splicing_and_preserves_own_proto_keys() {
    check(
        r#"
        let trace = '', source = '{"list":[1,2],"skip":3,"__proto__":9}';
        let result = JSON.parse(source, function(k,v) {
            trace += '[' + k + ']';
            if (k === 'skip' || k === '0') return undefined;
            if (k === '1') return v * 3;
            if (k === '') { if (this[''] !== v) throw 1; return v; }
            return v;
        });
        trace === '[0][1][list][skip][__proto__][]' &&
        !(0 in result.list) && result.list.length === 2 && result.list[1] === 6 &&
        !('skip' in result) && result.__proto__ === 9 &&
        JSON.parse('1', () => undefined) === undefined &&
        JSON.parse('true', 42) === true &&
        Object.is(JSON.parse('-0'), -0) && Object.is(JSON.parse(-0), 0)
        "#,
    );
}

#[test]
fn cycles_are_path_local_and_user_exceptions_are_preserved() {
    check(
        r#"
        let count = 0, sentinel = {}, shared = {x:1};
        let cycle = {get repeat(){return cycle;}};
        try { JSON.stringify(cycle); } catch(e) { if (e instanceof TypeError) count++; }
        try { JSON.stringify({get x(){throw sentinel}}); } catch(e) { if (e === sentinel) count++; }
        try { JSON.stringify({toJSON(){throw sentinel}}); } catch(e) { if (e === sentinel) count++; }
        try { JSON.stringify([1], () => {throw sentinel}); } catch(e) { if (e === sentinel) count++; }
        try { JSON.parse('[1]', () => {throw sentinel}); } catch(e) { if (e === sentinel) count++; }
        count === 5 && JSON.stringify([shared,shared]) === '[{"x":1},{"x":1}]' &&
        JSON.stringify(cycle, (k,v) => k === 'repeat' ? null : v) === '{"repeat":null}'
        "#,
    );
}

#[test]
fn nested_callbacks_share_the_traversal_depth_and_unwind_after_failure() {
    let mut vm = JsRuntime::new();
    for source in [
        "let item = {toJSON(){return JSON.stringify(item)}}; JSON.stringify(item)",
        "function revive(){return JSON.parse('1', revive)} JSON.parse('1', revive)",
        "let root = []; for (let i=0; i<70; i++) root = [root]; JSON.stringify(root)",
    ] {
        assert_eq!(
            vm.eval_script(source).unwrap_err().kind,
            JsErrorKind::ExecutionLimit
        );
        assert_eq!(
            vm.eval_script("JSON.stringify([1])").unwrap(),
            JsValue::String("[1]".into())
        );
    }
}

#[test]
fn json_hooks_cannot_reset_instruction_or_output_budgets() {
    for source in [
        "JSON.parse('[1]', function(){while(true){}})",
        "JSON.stringify(1, function(){while(true){}})",
        "JSON.stringify({toJSON(){while(true){}}})",
        "JSON.stringify({get x(){while(true){}}})",
    ] {
        let mut vm = JsRuntime::with_instruction_budget(150);
        assert_eq!(
            vm.eval_script(source).unwrap_err().kind,
            JsErrorKind::ExecutionLimit
        );
    }
    let string = "x".repeat(33_000);
    let mut vm = JsRuntime::new();
    let source = format!(
        "let s = '{string}'; let caught = false; try {{ JSON.stringify([s,s]); }} catch(e) {{caught = e instanceof TypeError;}} caught"
    );
    assert_eq!(vm.eval_script(&source).unwrap(), JsValue::Boolean(true));
}
