use op_js::{JsErrorKind, JsRuntime, JsValue};

fn check(source: &str) {
    let result = JsRuntime::new().eval_script(source).unwrap();
    assert_eq!(result, JsValue::Boolean(true));
}

#[test]
fn direct_eval_uses_the_caller_and_indirect_eval_uses_globals() {
    check(
        r#"
        let n = 20;
        function run() {
            let n = 1;
            let indirect = eval, o = { eval };
            let value = eval("let inner = 2; n += inner; n");
            eval("var shared = n + 4");
            eval("'use strict'; var isolated = 9;");
            return value === 3 && n === 3 && shared === 7 &&
                typeof inner === 'undefined' && typeof isolated === 'undefined' &&
                indirect('n') === 20 && o.eval('n') === 20 &&
                eval?.('n') === 20 && (0, eval)('n') === 20 && eval.call(null, 'n') === 20;
        }
        run() && typeof shared === 'undefined'
        "#,
    );
}

#[test]
fn direct_eval_checks_callee_identity_and_preserves_input_and_exception_identity() {
    check(
        r#"
        function shadow(eval) { return eval("n"); }
        let sentinel = {}, caught = false;
        try { eval("throw sentinel"); } catch (error) { caught = error === sentinel; }
        caught && eval() === undefined && eval(sentinel) === sentinel &&
            eval(null) === null && eval(123) === 123 && eval("") === undefined &&
            shadow(x => x + "!") === "n!"
        "#,
    );
}

#[test]
fn dynamic_constructor_is_callable_and_closes_over_global_scope() {
    check(
        r#"
        let base = 4;
        function create() {
            let base = 100;
            return Function('a', 'b', 'return a + b + base');
        }
        let f = create(), g = new Function('x, ...other', 'return x + other[0]');
        let C = f.constructor('v', 'this.value = v;');
        typeof Function.prototype === 'function' && Function.prototype() === undefined &&
            Function.prototype.constructor === Function && Function.constructor === Function &&
            f instanceof Function && f.name === 'anonymous' && f.length === 2 &&
            f(2, 3) === 9 && g(5, 6) === 11 && (new C(8)).value === 8 &&
            Function()() === undefined
        "#,
    );
}

#[test]
fn dynamic_syntax_errors_are_catchable_and_parameters_cannot_inject_a_body() {
    check(
        r#"
        let count = 0, touched = false;
        try { eval("return 3;"); } catch (e) { if (e instanceof SyntaxError) count++; }
        try { Function(") { touched = true; } function other(", ""); }
        catch (e) { if (e instanceof SyntaxError) count++; }
        try { Function("x/*", "*/ return 2;"); }
        catch (e) { if (e instanceof SyntaxError) count++; }
        try { Function("} touched = true; {"); } catch (e) { if (e instanceof SyntaxError) count++; }
        try { new eval("touched = true"); } catch (e) { if (e instanceof TypeError) count++; }
        try { new Function.prototype(); } catch (e) { if (e instanceof TypeError) count++; }
        count === 6 && !touched
        "#,
    );
}

#[test]
fn constructor_arguments_coerce_left_to_right_with_string_hint() {
    check(
        r#"
        let trace = "";
        let first = {toString(){ trace += "a"; return "x"; }, valueOf(){ throw 2 }};
        let last = {toString(){ trace += "b"; return "return x"; }};
        let f = Function(first, last), caught = false;
        try { Function(Symbol("x")); } catch (e) { caught = e instanceof TypeError; }
        trace === "ab" && f(3) === 3 && caught
        "#,
    );
}

#[test]
fn strict_dynamic_functions_validate_names_and_do_not_leak_bindings() {
    check(
        r#"
        let count = 0, touched = false, f = Function("'use strict'; return this");
        try { eval("'use strict'; touched = true; function bad(a, a) {}"); }
        catch (e) { if (e instanceof SyntaxError) count++; }
        try { eval("'use strict'; try { function bad(eval){} } finally {}"); }
        catch (e) { if (e instanceof SyntaxError) count++; }
        try { Function("arguments", "'use strict';"); }
        catch (e) { if (e instanceof SyntaxError) count++; }
        try { Function("a=2", "'use strict'; return a;"); }
        catch (e) { if (e instanceof SyntaxError) count++; }
        try { f.caller; } catch (e) { if (e instanceof TypeError) count++; }
        try { f.arguments; } catch (e) { if (e instanceof TypeError) count++; }
        function parent() { "use strict"; eval("var inner = 3"); return typeof inner; }
        count === 6 && !touched && f() === undefined && f.call(null) === null &&
            parent() === 'undefined' && Function("return typeof anonymous")() === 'undefined'
        "#,
    );
}

#[test]
fn eval_completion_distinguishes_empty_statements_and_branches() {
    check(
        r#"
        eval('1; if (false) { 2 }') === undefined &&
        eval('1; var x = 2;') === 1 &&
        eval('1; for (;false;) {}') === undefined &&
        eval('1; do { 3; if (true) { break; } } while (false)') === undefined &&
        eval('1; while (true) { 3; break; }') === 3 &&
        eval('1; switch (3) { case 2: 2; }') === undefined
        "#,
    );
}

#[test]
fn instanceof_reads_prototype_getters_only_for_objects_and_propagates_throws() {
    check(
        r#"
        let calls = 0, caught = false, sentinel = {};
        Object.defineProperty(Function.prototype, "prototype", {
            get: function() {
                if (++calls === 2) throw sentinel;
                return Array.prototype;
            }
        });
        let primitive = 3 instanceof Function.prototype;
        let array = [] instanceof Function.prototype;
        try { ({} instanceof Function.prototype) } catch (e) { caught = e === sentinel; }
        !primitive && array && calls === 2 && caught
        "#,
    );
}

#[test]
fn quoted_escapes_preserve_unicode_and_dynamic_whitespace() {
    check(
        r#"
        eval("1\u0009\u000b\u000C\u00a0\u2028\u2029\ufeff+\x202") === 3 &&
        eval("1// comment\u2028+ 2") === 3 &&
        '\ud83d\ude00' === '\u{1f600}' && '\я' === 'я' && '\x41' === 'A' &&
        'hello\
world' === 'helloworld'
        "#,
    );
    for source in [r"'\x0'", r"'\uXYZ0'", r"'\u{}'", r"'\u{110000}'"] {
        assert_eq!(
            JsRuntime::new().eval_script(source).unwrap_err().kind,
            JsErrorKind::Syntax
        );
    }
}

#[test]
fn var_declarations_are_hoisted_without_moving_initializers_or_nested_functions() {
    check(
        r#"
        let outer = 1, ran = 0;
        function test(p) {
            let before = outer === undefined && k === undefined && value === undefined &&
                         i === undefined && caught === undefined && p === 4;
            if (false) { var outer = ++ran, {field:value} = {}; }
            for (var k of []) { ++ran; }
            for (var i = 0; i < 1; i++) { ++ran; }
            try {} catch (e) { var caught; }
            var p;
            function nested() { var isolated = 2; }
            return before && p === 4 && typeof isolated === 'undefined';
        }
        test(4) && outer === 1 && ran === 1 && eval('let x = later; var later = 3; x') === undefined
        "#,
    );
}

#[test]
fn global_accessor_bindings_keep_the_receiver_and_respect_lexical_shadowing() {
    check(
        r#"
        let gets = 0, sets = 0, backing = 2, caught = false, sentinel = {}, root = this;
        Object.defineProperty(this, 'prop', {
            get() { if (this !== root) throw 1; gets++; return backing; },
            set(v) { if (this !== root) throw 2; sets++; backing = v; }
        });
        Object.defineProperty(this, 'bad', { get(){throw sentinel;} });
        function shadow(prop) { prop++; return prop; }
        let first = prop++, type = typeof prop;
        try { typeof bad; } catch (e) { caught = e === sentinel; }
        first === 2 && type === 'number' && backing === 3 && shadow(8) === 9 &&
        sets === 1 && gets === 2 && caught && typeof absent === 'undefined'
        "#,
    );
}

#[test]
fn async_function_declarations_stay_in_the_switch_scope() {
    check(
        "let seen = false; switch(1) { case 1: async function f() {} seen = typeof f === 'function'; } seen && typeof f === 'undefined'",
    );
}

#[test]
fn dynamic_compilation_and_execution_share_limits_with_the_caller() {
    for source in [
        "eval('while(true){}')",
        "let e = eval; e('while(true){}')",
        "new Function('while(true){}')()",
        "for(let i = 0; i < 10; i++) eval('1+1+1+1+1+1+1+1')",
        "for(let i = 0; i < 10; i++) Function('return 12345678901234567890')",
    ] {
        let mut vm = JsRuntime::with_instruction_budget(200);
        assert_eq!(
            vm.eval_script(source).unwrap_err().kind,
            JsErrorKind::ExecutionLimit,
            "{source}"
        );
    }
}

#[test]
fn dynamic_code_limits_nesting_source_size_and_recursive_evaluation() {
    for source in [
        "let s = 'eval(s)'; eval(s)".into(),
        "let e = eval; let s = 'e(s)'; e(s)".into(),
        format!("eval('{}1{}')", "(".repeat(200), ")".repeat(200)),
        format!("Function('return {}1')", "!".repeat(1000)),
        format!("eval('{}1')", " ".repeat(20_000)),
        format!("Function('{}', '{}')", " ".repeat(9000), " ".repeat(9000)),
    ] {
        let mut vm = JsRuntime::new();
        assert_eq!(
            vm.eval_script(&source).unwrap_err().kind,
            JsErrorKind::ExecutionLimit
        );
        assert_eq!(vm.eval_script("1 + 1").unwrap(), JsValue::Number(2.0));
    }
}
