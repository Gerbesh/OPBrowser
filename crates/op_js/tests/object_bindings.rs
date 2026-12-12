use op_js::{JsErrorKind, JsRuntime, JsValue, compile_module, compile_script};

fn check(source: &str) {
    let result = JsRuntime::new().eval_script(source).unwrap();
    assert_eq!(result, JsValue::Boolean(true));
}

#[test]
fn computed_methods_accessors_and_proto_keys_preserve_the_receiver() {
    check(
        "let k = 'value', calls = 0, proto = {inherited:4};
         let item = { __proto__:proto, ['__proto__']:7, n:1,
                      [++calls]:5, ['in' + 'c'](x){ this.n += x; },
                      get [k](){ return this.n; }, set [k](v){ this.n = v; },
                      get(){ return this.n; }, set(v){ this.n = v; } };
         item.value = 6;
         item.inc(2);
         calls === 1 && item[1] === 5 && item.value === 8 && item.get() === 8 &&
         item.__proto__ === 7 && item.inherited === 4",
    );
}

#[test]
fn spread_reads_getters_before_later_properties_and_copies_enumerable_symbols() {
    check(
        "let trace = '', sym = Symbol('x'), secret = Symbol('hidden');
         let source = {__proto__:{inherited:1}, get x(){trace += 'g'; return 3},
                       get [sym](){return this.y}, set [sym](v){this.y = v}, y:1};
         source[sym] = 9;
         Object.defineProperty(source, 'hidden', {value:2});
         Object.defineProperty(source, secret, {value:5});
         let copy = {[(trace += 'k', 'a')]:(trace += 'v', 1),
                     ...source, ...null, ...undefined, b:(trace += 'b', 4)};
         source.y = 11;
         trace === 'kvgb' && copy.x === 3 && copy[sym] === 9 &&
         copy[secret] === undefined && copy.hidden === undefined &&
         copy.inherited === undefined && copy.a === 1 && copy.b === 4",
    );
}

#[test]
fn object_bindings_read_once_apply_defaults_lazily_and_exclude_original_keys() {
    check(
        "let calls = 0, reads = 0, s = Symbol('id');
         function make(){ ++calls; return {get a(){++reads; return 3}, b:null, c:5, [s]:7}; }
         const {a: renamed, b = missing(), absent = renamed + 1, ...rest} = make();
         let {'0': initial, ...letters} = 'abc';
         calls === 1 && reads === 1 && renamed === 3 && b === null && absent === 4 &&
         rest.a === undefined && rest.b === undefined && rest.c === 5 && rest[s] === 7 &&
         initial === 'a' && letters[0] === undefined && letters[2] === 'c'",
    );
}

#[test]
fn parameters_share_bindings_across_arrows_methods_functions_and_for_of() {
    check(
        "function combine({a=3, ...other} = {}, [b,,c] = [1,2,4], ...tail) {
             return a + b + c + tail.length + (other.b || 0);
         }
         const pick = ({x: value, ...extras}, y = value, ...rest) =>
             value + extras.z + y + rest[0];
         const obj = { add([x, y], ...nums){return x + y + nums.length;} };
         let sum = 0;
         for (let [n,m] of [[1,2],[3,4]]) sum += n + m;
         for (const {n, ...row} of [{n:5, m:1}]) sum += n + row.m;
         combine() === 8 && combine({a:5,b:1},[2,3,7],8,9) === 17 &&
         pick({x:2,z:5}, undefined, 7) === 16 && obj.add([2,4],1,2,3) === 9 && sum === 16",
    );
}

#[test]
fn module_exports_include_renamed_and_rest_bindings_after_collection() {
    let mut vm = JsRuntime::new();
    vm.eval_script("var result = 0").unwrap();
    let source = compile_module("export const {a: x, ...rest} = {a: 3, b: 5};").unwrap();
    let consumer = compile_module("import {x, rest} from './x.js'; result = x + rest.b;").unwrap();
    let handle = vm.evaluate_module(&source, &[]).unwrap();
    vm.collect_garbage_with_roots(&[]).unwrap();
    vm.evaluate_module(&consumer, &[handle]).unwrap();
    assert_eq!(vm.eval_script("result").unwrap(), JsValue::Number(8.0));
}

#[test]
fn computed_keys_and_values_are_captured_in_order_across_await() {
    let mut vm = JsRuntime::new();
    vm.eval_script(
        "let result = '', key = 'x';
         let obj = { async ['run']() {
           let value = {[key]: await 7, [await 'y']: 4};
           result = value.x + ':' + value.y;
         }};
         obj.run(); key = 'changed';",
    )
    .unwrap();
    assert_eq!(
        vm.eval_script("result").unwrap(),
        JsValue::String("7:4".into())
    );
}

#[test]
fn invalid_bindings_fail_before_writing_and_null_cannot_be_destructured() {
    for source in [
        "let {...x, b} = {}",
        "const {...x,} = {}",
        "let {a:} = {}",
        "function f(...x, y){}",
        "let f = (...x=1) => 1",
        "let foo = { [name] }",
        "let foo = { get ['x'](a){} }",
    ] {
        assert_eq!(
            compile_script(source).unwrap_err().kind,
            JsErrorKind::Syntax
        );
    }
    for source in ["const {} = null", "const {...x} = undefined"] {
        assert_eq!(
            JsRuntime::new().eval_script(source).unwrap_err().kind,
            JsErrorKind::Type
        );
    }
}
