use op_js::{JsErrorKind, JsRuntime, JsValue, compile_script};

fn check(source: &str) {
    let result = JsRuntime::new().eval_script(source).unwrap();
    assert_eq!(result, JsValue::Boolean(true));
}

#[test]
fn bigint_literals_are_exact_and_validate_the_entire_token() {
    check(
        "let n = 9_007_199_254_740_993n;
         typeof n === 'bigint' && n === 0x20_0000_0000_0001n &&
         0b1010_0101n === 0O245n && 0XFFn === 255n &&
         ({0xfn: 2})[15n] === 2 && String(n) === '9007199254740993'",
    );
    for source in [
        "01n", "0_1n", "0xn", "1_n", "1.1n", "1e2n", "10na", "2nn", "0b102n", "0x_1n",
    ] {
        assert_eq!(
            compile_script(source).unwrap_err().kind,
            JsErrorKind::Syntax,
            "{source}"
        );
    }
}

#[test]
fn conversions_boxing_and_collection_keys_preserve_type() {
    check(
        "let v = BigInt('  -42 '), o = Object(v);
         let map = new Map([[1, 'number'], [1n, 'bigint']]);
         typeof o === 'object' && o instanceof BigInt && o.valueOf() === -42n &&
         o.toString(16) === '-2a' && String(o) === '-42' && Number(o) === -42 &&
         Object.prototype.toString.call(o) === '[object BigInt]' && !Boolean(0n) &&
         BigInt('0xAB') === 171n && BigInt('') === 0n && BigInt(true) === 1n &&
         BigInt(123) === 123n && BigInt({valueOf(){return '54'}}) === 54n &&
         map.size === 2 && map.get(1n) === 'bigint' && map.get(1) === 'number'",
    );
}

#[test]
fn arithmetic_and_comparisons_never_round_through_number() {
    check(
        "let n = 7n, o = {x: 2n}; let old = n++; o.x *= 5n;
         old === 7n && n === 8n && --o.x === 9n &&
         -7n / 3n === -2n && -7n % 3n === -1n && 2n ** 10n === 1024n &&
         (1n << 65n) === 36893488147419103232n && (8n << -2n) === 2n &&
         (-1n >> 200n) === -1n && (~4n & 7n) === 3n && 'v' + n === 'v8' &&
         1n != null && 0n != null && 1n === 1n && 1n !== 1 && 1n == 1 &&
         1n == '1' && !(1n == 1.1) && 1n < 1.1 && -2.1 < -2n &&
         9007199254740993n > 9007199254740992 && 2n < '10' && !(1n <= 'x')",
    );
}

#[test]
fn errors_are_catchable_but_precision_limits_do_not_wrap() {
    for expr in [
        "1n + 1",
        "3 - 1n",
        "+1n",
        "1n >>> 0n",
        "BigInt(null)",
        "new BigInt(2)",
        "Math.abs(1n)",
    ] {
        check(&format!(
            "let ok = false; try {{ {expr}; }} catch(e) {{ ok = e instanceof TypeError; }} ok"
        ));
    }
    for expr in [
        "1n / 0n",
        "3n % 0n",
        "2n ** (-1n)",
        "BigInt(1.5)",
        "BigInt(Infinity)",
        "1n.toString(37)",
    ] {
        check(&format!(
            "let ok = false; try {{ {expr}; }} catch(e) {{ ok = e instanceof RangeError; }} ok"
        ));
    }
    check("let ok = false; try { BigInt('1_0'); } catch(e) { ok = e instanceof SyntaxError; } ok");
    for expr in [
        "170141183460469231731687303715884105728n",
        "170141183460469231731687303715884105727n + 1n",
        "2n ** 127n",
        "1n << 128n",
        "-BigInt('-170141183460469231731687303715884105728')",
        "BigInt('-170141183460469231731687303715884105728') / -1n",
    ] {
        assert_eq!(
            JsRuntime::new().eval_script(expr).unwrap_err().kind,
            JsErrorKind::ExecutionLimit,
            "{expr}"
        );
    }
}

#[test]
fn json_processes_to_json_and_replacer_before_rejecting_remaining_bigints() {
    check(
        "let caught = 0, order = '';
         try { JSON.stringify(1n); } catch(e) { if (e instanceof TypeError) caught++; }
         BigInt.prototype.toJSON = function(k) { order += 't' + k; return this.valueOf() + 1n; };
         let out = JSON.stringify({x:1n}, function(k,v) {
             if (k === 'x') { order += 'r' + k; return String(v); }
             return v;
         });
         try { JSON.stringify(0n, (k,v) => Object(v)); } catch(e) { if (e instanceof TypeError) caught++; }
         out === '{\"x\":\"2\"}' && order === 'txrxt' && caught === 2",
    );
}
