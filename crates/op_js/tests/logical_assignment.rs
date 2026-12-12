use op_js::{JsErrorKind, JsRuntime, JsValue, compile_script};

#[test]
fn logical_assignment_short_circuits_reads_and_keeps_right_associativity() {
    let mut vm = JsRuntime::new();
    assert_eq!(
        vm.eval_script(
            "const truth = 4, zero = 0, empty = '';
             let left = null, right = false, calls = 0;
             let result = left ??= right ||= ++calls;
             (truth ||= missing()) === 4 && (zero &&= missing()) === 0 &&
             (empty ??= missing()) === '' && (zero ??= missing()) === 0 &&
             result === 1 && left === 1 && right === 1 && calls === 1"
        )
        .unwrap(),
        JsValue::Boolean(true)
    );
    assert_eq!(
        vm.eval_script("truth &&= 9").unwrap_err().kind,
        JsErrorKind::Type
    );
    assert_eq!(
        vm.eval_script("absent ||= ++calls").unwrap_err().kind,
        JsErrorKind::Reference
    );
    assert_eq!(vm.eval_script("calls").unwrap(), JsValue::Number(1.0));
}

#[test]
fn computed_targets_evaluate_receiver_key_and_getter_once_and_only_set_when_needed() {
    for (op, initial, expected) in [
        ("||=", "0", "bkgrs:23:9"),
        ("||=", "4", "bkg:13:4"),
        ("&&=", "4", "bkgrs:23:9"),
        ("&&=", "0", "bkg:5:0"),
        ("??=", "null", "bkgrs:23:9"),
        ("??=", "undefined", "bkgrs:23:9"),
        ("??=", "0", "bkg:5:0"),
    ] {
        let code = format!(
            "let trace = '', stored = {initial}, obj = {{}};
             Object.defineProperty(obj, 'value', {{
                 get:function() {{ trace += 'g'; return stored; }},
                 set:function(v) {{ trace += 's'; stored = v; }}
             }});
             function base() {{ trace += 'b'; return obj; }}
             function key() {{ trace += 'k'; return 'value'; }}
             function rhs() {{ trace += 'r'; return 9; }}
             let result = 5 + (base()[key()] {op} rhs()) * 2;
             trace + ':' + result + ':' + stored"
        );
        assert_eq!(
            JsRuntime::new().eval_script(&code).unwrap(),
            JsValue::String(expected.into()),
            "{initial} {op}"
        );
    }
}

#[test]
fn assignment_uses_the_original_reference_when_the_rhs_changes_the_object_and_key() {
    let value = JsRuntime::new()
        .eval_script(
            "let key = Symbol('key'), savedKey = key;
             let target = {}, saved = target;
             let assigned = target[key] ??= (target = {}, key = 'new', 17);
             let nested = (saved[savedKey] ||= 10) + (target.new ??= 3);
             assigned === 17 && saved[savedKey] === 17 && saved.new === undefined &&
             target.new === 3 && nested === 20",
        )
        .unwrap();
    assert_eq!(value, JsValue::Boolean(true));
}

#[test]
fn regular_expression_rhs_and_invalid_left_hand_sides() {
    let value = JsRuntime::new()
        .eval_script(
            "let a = false, b = true, c = null;
             a ||= /a/; b &&= /b/; c ??= /c/;
             a.test('a') && b.test('b') && c.test('c')",
        )
        .unwrap();
    assert_eq!(value, JsValue::Boolean(true));
    for source in ["(a + b) ||= c", "f() &&= 1", "null ??= 2", "a || = b"] {
        assert_eq!(
            compile_script(source).unwrap_err().kind,
            JsErrorKind::Syntax
        );
    }
}
