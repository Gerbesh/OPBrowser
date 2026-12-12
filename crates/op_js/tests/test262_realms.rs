use op_js::{JsErrorKind, JsRuntime, JsValue};

fn check(vm: &mut JsRuntime, script: &str) {
    assert_eq!(
        vm.eval_script(script).unwrap(),
        JsValue::Boolean(true),
        "{script}"
    );
}

#[test]
fn host_is_opt_in_and_foreign_constructors_keep_their_own_intrinsics() {
    let mut vm = JsRuntime::new();
    check(&mut vm, "typeof $262 === 'undefined'");
    vm.install_test262_host().unwrap();
    check(
        &mut vm,
        "let other = $262.createRealm().global;
         let C = new other.Function('n', 'this.count = n; this.target = new.target');
         C.prototype = null;
         other.Object.prototype.marker = 8;
         let values = Array.of.call(C, 7, 9);
         other !== globalThis && $262.global === globalThis && other.$262.global === other &&
         other.Object !== Object && other.Function !== Function &&
         other.Object.prototype !== Object.prototype && Object.prototype.marker === undefined &&
         Object.getPrototypeOf(C) === other.Function.prototype &&
         Object.getPrototypeOf(values) === other.Object.prototype && values.marker === 8 &&
         values.count === 2 && values[1] === 9 && values.target === C",
    );
    vm.collect_garbage_with_roots(&[]).unwrap();
    check(
        &mut vm,
        "let custom = {marker:1}; C.prototype = custom;
         Object.getPrototypeOf(new C(4)) === custom &&
         other.Object.getPrototypeOf(other.Object()) === other.Object.prototype &&
         other.Function('return Object.prototype')() === other.Object.prototype",
    );
}

#[test]
fn cross_realm_calls_restore_globals_after_errors_callbacks_and_collection() {
    let mut vm = JsRuntime::new();
    vm.install_test262_host().unwrap();
    check(&mut vm,
        "let a = $262.createRealm().global, b = $262.createRealm().global;
         a.n = 5; b.n = 7; var n = 2;
         let read = a.Function('return () => n')();
         let bridge = b.Function('f', 'return f() + n');
         let failed = false;
         try { a.Function('written = 9; throw new Error()')(); } catch(e) {failed = e.constructor === a.Error;}
         failed && a.written === 9 && typeof written === 'undefined' && n === 2 &&
         a.Function('return this')() === a && a.Function('return typeof document')() === 'undefined' &&
         bridge(read) === 12 && bridge(() => n) === 9 && a.Object !== b.Object");
    vm.collect_garbage_with_roots(&[]).unwrap();
    check(
        &mut vm,
        "a.n = 13;
         function alias(eval) { let n = 65; return eval('n'); }
         read() === 13 && bridge(read) === 20 && alias(a.eval) === 13 && n === 2",
    );
}

#[test]
fn realm_count_is_bounded_and_failure_keeps_the_original_global() {
    let mut vm = JsRuntime::new();
    vm.install_test262_host().unwrap();
    let error = vm
        .eval_script("for(let i = 0; i < 32; ++i) $262.createRealm();")
        .unwrap_err();
    assert_eq!(error.kind, JsErrorKind::ExecutionLimit);
    check(
        &mut vm,
        "$262.global === globalThis && Object.getPrototypeOf({}) === Object.prototype",
    );
}
