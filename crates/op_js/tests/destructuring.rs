use op_js::{JsRuntime, JsValue, compile_script};

fn check(source: &str) {
    let result = JsRuntime::new().eval_script(source).unwrap();
    assert_eq!(result, JsValue::Boolean(true), "{source}");
}

#[test]
fn nested_bindings_work_in_parameters_declarations_and_catch() {
    check(
        "function collect([[x], {v: [y = x]}], ...[z, ...tail]) {
             let [...{length: count}] = tail;
             return [x, y, z, count];
         }
         let result, outer = 99;
         try {throw {values: collect([[1], {v: []}], 3, 5, 6), left: 7};}
         catch ({values: [outer, ...[second, third, count]], ...rest}) {
             result = outer + second + third + count + rest.left;
         }
         outer === 99 && result === 14 && typeof second === 'undefined'",
    );
}

#[test]
fn object_assignments_keep_the_source_and_exclude_computed_and_symbol_keys() {
    check(
        "let k = Symbol('k'), count = 0, target = {}, source = {[k]: 11, nested: [[9]], other: 2};
         let key = { toString() { count++; return 'nested'; } };
         let result = ({[k]:target.first, [key]: [[target.second]], ...target.tail} = source);
         let {[k]: value, ...left} = source;
         result === source && count === 1 && target.first === 11 && target.second === 9 &&
         target.tail.other === 2 && !('nested' in target.tail) && !(k in target.tail) &&
         !(k in left) && left.nested === source.nested && value === 11",
    );
}

#[test]
fn array_assignment_interleaves_reference_evaluation_iteration_and_closing() {
    check(
        "let trace = '', values = { [Symbol.iterator]() {
             trace += 'i'; return {
                next() { trace += 'n'; return {done:false, get value(){trace += 'v'; return 4;}}; },
                return() { trace += 'c'; return {}; }
             };
         }};
         let dest = {set x(v){trace += 's' + v;}};
         function receiver(){trace += 't'; return dest;}
         function property(){trace += 'p'; return {toString(){trace += 'k'; return 'x';}};}
         let result = ([,receiver()[property()]] = values);
         result === values && trace === 'intpnvks4c'",
    );
    check(
        "let first, result = {}, source = new Set([1, 2, 3]);
         let rhs = ([first, ...result.tail] = source);
         first === 1 && result.tail.length === 2 && result.tail[1] === 3 && rhs === source",
    );
}

#[test]
fn parameter_initialization_observes_tdz_and_infers_only_anonymous_names() {
    check(
        "let later = 8, count = 0;
         function f(a = later, later) { count++; }
         function g([a = typeof later, later]) { count++; }
         function h(a = () => later, {later = 7} = {}) { return a(); }
         try { f(undefined, 4); } catch (e) { if (e instanceof ReferenceError) count += 10; }
         try { g([]); } catch (e) { if (e instanceof ReferenceError) count += 20; }
         count === 30 && h() === 7",
    );
    check(
        "function f({a = class {}, b = class Named {}, c = class {static name() {}}} = {},
                    [d = function*() {}] = [], e = () => 1) {
             return a.name === 'a' && b.name === 'Named' && typeof c.name === 'function' &&
                    d.name === 'd' && e.name === 'e';
         }
         f()",
    );
}

#[test]
fn invalid_nested_bindings_and_targets_are_early_errors() {
    for source in [
        "let [[a], {b:a}] = [];",
        "function f([[a]], ...{a}) {}",
        "try {} catch ({a, nested: [a]}) {}",
        "let {...{x}} = {};",
        "([x, ...tail,] = []);",
        "({x:1} = {});",
        "({x: obj?.key} = {});",
        "([...[a], b] = []);",
        "([a, ...b = 2] = []);",
    ] {
        assert!(compile_script(source).is_err(), "{source}");
    }
}

#[test]
fn new_target_respects_function_boundaries_and_inheritance() {
    check(
        "function Base(arg = new.target) {
            this.seen = arg;
            this.read = () => new.target;
            this.evaluated = eval('new.target');
            this.plain = (function() { return new.target; })();
         }
         class Derived extends Base { constructor(){ super(); this.child = new.target; } }
         let value = new Derived();
         value.seen === Derived && value.evaluated === Derived && value.read() === Derived &&
         value.child === Derived && value.plain === undefined",
    );
    check(
        "function F() { return () => new.target; }
         let capture = new F(), plain = F();
         let Dyn = Function('return new.target');
         capture() === F && plain() === undefined && new Dyn() === Dyn && Dyn() === undefined",
    );
    for source in [
        "new.target",
        "() => new.target",
        "function f() { new.other; }",
        r"function f() { new.tar\u0067et; }",
        "function f() { new.target = 3; }",
    ] {
        assert!(compile_script(source).is_err(), "{source}");
    }
}
