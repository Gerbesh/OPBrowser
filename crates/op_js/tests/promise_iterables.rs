use op_js::{JsRuntime, JsValue};

fn check(source: &str, assertion: &str) {
    let mut vm = JsRuntime::new();
    vm.eval_script(source).unwrap();
    vm.collect_garbage_with_roots(&[]).unwrap();
    assert_eq!(vm.drain_microtasks(), 0);
    assert_eq!(vm.eval_script(assertion).unwrap(), JsValue::Boolean(true));
}

#[test]
fn all_and_race_accept_sets_and_keep_array_like_compatibility() {
    check(
        r#"
        let all, race, legacy, release;
        let later = new Promise(resolve => { release = resolve; });
        let input = new Set([later, 3, 3]);
        Promise.all(input).then(values => { all = values; });
        Promise.race(input).then(value => { race = value; });
        Promise.all({length:2, 0:'a', 1:'b'}).then(values => { legacy = values; });
        release(8);
        "#,
        "all.length === 2 && all[0] === 8 && all[1] === 3 && race === 3 && legacy.join('') === 'ab'",
    );
}

#[test]
fn invalid_capabilities_fail_before_resolving_or_opening_the_iterator() {
    check(
        r#"
        let count = 0, touched = false, input = { [Symbol.iterator]() { touched = true; } };
        function Missing(executor) { count++; }
        function Bad(executor) { executor(function(){}, 1); count++; }
        Object.defineProperty(Bad, "resolve", { get() { touched = true; } });
        try { Promise.all.call(Missing, input); } catch (e) { if (e instanceof TypeError) count++; }
        try { Promise.race.call(Bad, input); } catch (e) { if (e instanceof TypeError) count++; }
        "#,
        "count === 4 && !touched",
    );
}

#[test]
fn abrupt_resolve_and_then_close_once_preserving_the_original_rejection() {
    check(
        r#"
        let closed = 0, reads = 0, caught = 0, reason = {};
        let input = { [Symbol.iterator]() {
            return {
                next() { reads++; return { value:42, done:false }; },
                return() { closed++; throw 0; }
            };
        }};
        Promise.resolve = function(){ throw reason; };
        Promise.all(input).catch(e => { if (e === reason) caught++; });
        Promise.resolve = function(){ return { then(){ throw reason; } }; };
        Promise.race(input).catch(e => { if (e === reason) caught++; });
        "#,
        "closed === 2 && reads === 2 && caught === 2",
    );
}

#[test]
fn all_uses_the_constructor_resolve_once_and_each_element_settles_once() {
    check(
        r#"
        let getCount = 0, settled = 0, snapshot = '';
        function C(executor) {
            executor(values => { settled++; snapshot = values.join(','); }, e => { throw e; });
        }
        function toPromise(value) {
            if (this !== C) throw 'receiver';
            return { then(done){ done(value); done(99); } };
        }
        toPromise.call = function(){throw 'shadowed';};
        Object.defineProperty(C, 'resolve', { get(){ getCount++; return toPromise; } });
        let promise = Promise.all.call(C, [1,2,3]);
        "#,
        "promise instanceof C && getCount === 1 && settled === 1 && snapshot === '1,2,3'",
    );
}

#[test]
fn unbounded_input_is_closed_after_256_elements_and_oversized_arrays_reject() {
    check(
        r#"
        let closed = 0, converted = 0, rejected = 0;
        let infinite = { [Symbol.iterator]() {
            return {
                next(){ return {value:1, done:false}; },
                return(){ closed++; return {}; }
            };
        }};
        function C(executor) {
            executor(() => {}, e => { if (e instanceof TypeError) rejected++; });
        }
        C.resolve = value => { converted++; return {then(){}}; };
        Promise.race.call(C, infinite);
        Promise.all.call(C, {length:257});
        "#,
        "closed === 1 && converted === 256 && rejected === 2",
    );
}
