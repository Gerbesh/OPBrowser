use op_js::{JsErrorKind, JsRuntime, JsValue};

fn check(vm: &mut JsRuntime, script: &str) {
    assert_eq!(
        vm.eval_script(script).unwrap(),
        JsValue::Boolean(true),
        "{script}"
    );
}

#[test]
fn map_and_set_compare_by_same_value_zero_and_keep_insertion_order() {
    let mut vm = JsRuntime::new();
    for script in [
        "var k={}, m=new Map([[k,1],[NaN,2],[-0,3]]); m instanceof Map && m.size===3",
        "m.set(k,7)===m && m.get(k)===7 && !m.has({}) && m.get({})===undefined",
        "m.set(NaN,8).set(0,9); m.size===3 && m.get(NaN)===8 && m.get(-0)===9",
        "var i=m.keys(); i.next().value===k && isNaN(i.next().value) && 1/i.next().value===Infinity && i.next().done",
        "m.delete(k) && !m.delete(k) && m.set(k,10).size===3",
        "var v=m.values(); v.next().value===8 && v.next().value===9 && v.next().value===10",
        "var s=new Set([1,'1',NaN,NaN,0,-0,k,k]); s.size===5 && s.has(k) && !s.has({})",
        "s.add(2)===s && s.delete(1) && s.has('1') && !s.has(1) && s.size===5",
        "s[Symbol.iterator]===s.values && s.keys===s.values && m[Symbol.iterator]===m.entries",
        "var e=s.entries().next().value; e[0]==='1' && e[1]==='1'",
        "new Set('aba').size===2 && new Set(m.keys()).has(k) && new Map(m).get(k)===10",
        "m.clear()===undefined && !m.has(k) && m.size===0 && s.clear()===undefined && s.size===0",
    ] {
        check(&mut vm, script);
    }
}

#[test]
fn live_iterators_and_callbacks_follow_changes_until_exhausted() {
    let mut vm = JsRuntime::new();
    check(
        &mut vm,
        r#"
        var m=new Map([['a',1],['b',2]]), i=m[Symbol.iterator]();
        var first=i.next().value;
        m.delete('b'); m.set('c',3);
        var second=i.next().value;
        m.clear(); m.set('d',4);
        var third=i.next().value, done=i.next().done;
        m.set('e',5);
        var keys='', values=0;
        for(var pair of m) {keys+=pair[0]; values+=pair[1];}
        for(var k of m.keys()){keys+=k;}
        i[Symbol.iterator]()===i && first[0]==='a' && second[1]===3 &&
            third[0]==='d' && done && i.next().done && keys==='dede' && values===9
    "#,
    );
    check(
        &mut vm,
        r#"
        var s=new Set([1,2]), log='', receiver={};
        s.forEach(function(value,key,owner){
            if (owner===s && this===receiver && key===value) log+=value;
            if (value===1) { s.delete(2); s.add(3); }
        }, receiver);
        var result=0;
        m.forEach(function(value,key,owner){ if(owner===m && m.get(key)===value) result+=value; });
        var caught=false;
        try { m.forEach(function(){throw receiver;}); } catch (x){caught=x===receiver;}
        log==='13' && result===9 && caught
    "#,
    );
}

#[test]
fn weak_collections_validate_identity_and_do_not_expose_enumeration() {
    let mut vm = JsRuntime::new();
    check(
        &mut vm,
        r#"
        var k={}, s=Symbol('key'), m=new WeakMap([[k,1]]), w=new WeakSet([s]);
        m.set(s,2)===m && w.add(k)===w && w.has(s) && w.has(k) && m.get(k)===1 &&
          m.get(s)===2 && m.get(Symbol('key'))===undefined && !w.has(1) &&
          !m.delete(null) && !m.has(1) && m.get('x')===undefined &&
          m.delete(k) && !m.delete(k) && w.delete(s) && !w.has(s) &&
          m.size===undefined && w[Symbol.iterator]===undefined && m.clear===undefined
    "#,
    );
    for source in [
        "WeakMap()",
        "new Set(1)",
        "new Map([1])",
        "m.set(1,2)",
        "w.add(null)",
        "m.set(Symbol.for('key'),2)",
        "Map.prototype.has.call(m,k)",
        "Set.prototype.add.call({},1)",
        "new Map.prototype.get()",
        "new Map().forEach(null)",
    ] {
        assert_eq!(
            vm.eval_script(source).unwrap_err().kind,
            JsErrorKind::Type,
            "{source}"
        );
    }
}

#[test]
fn ephemeron_chains_trace_independent_keys_and_drop_cycles() {
    let mut vm = JsRuntime::new();
    vm.eval_script(
        r#"
        var m=new WeakMap(), second=new WeakMap(), seen=new WeakSet(), root={};
        (function() {
            var a={}, b={}, c={tail:42}, cycle={}, dead={};
            m.set(root,a); second.set(a,b); m.set(b,c); seen.add(c);
            c.root=root;
            m.set(cycle,dead); second.set(dead,cycle);
            seen.add(dead); seen.add(cycle);
        })();
    "#,
    )
    .unwrap();
    let report = vm.collect_garbage_with_roots(&[]).unwrap();
    assert!(report.freed_objects >= 2);
    check(
        &mut vm,
        "seen.has(m.get(second.get(m.get(root)))) && m.get(second.get(m.get(root))).tail===42",
    );
    let host = vm.global("root").unwrap().clone();
    vm.eval_script("root=null").unwrap();
    vm.collect_garbage_with_roots(std::slice::from_ref(&host))
        .unwrap();
    assert!(vm.get_property(&host, "root").is_ok());
    let after = vm.collect_garbage_with_roots(&[]).unwrap();
    assert!(after.freed_objects >= 4);
    assert!(vm.get_property(&host, "root").is_err());
    check(
        &mut vm,
        "var fresh={}; !m.has(fresh) && !second.has(fresh) && !seen.has(fresh)",
    );
    vm.collect_garbage_with_roots(&[]).unwrap();
}

#[test]
fn reachable_symbol_keys_and_iterators_keep_values_alive() {
    let mut vm = JsRuntime::new();
    vm.eval_script(
        r#"
        var m=new WeakMap(), o={}, s=Symbol('hidden'), i, v;
        o[s]=7;
        m.set(s,{n:8});
        i=new Map([[{n:2},{n:3}]]).entries();
        v=s; s=null;
    "#,
    )
    .unwrap();
    let key = vm.global("v").unwrap().clone();
    vm.eval_script("v=null").unwrap();
    let before = vm.collect_garbage_with_roots(&[]).unwrap();
    check(
        &mut vm,
        "var p=i.next().value; p[0].n===2 && p[1].n===3 && i.next().done",
    );
    vm.eval_script("o=null; p=null").unwrap();
    let live = vm.collect_garbage_with_roots(&[key]).unwrap();
    assert!(live.live_objects < before.live_objects);
    let after = vm.collect_garbage_with_roots(&[]).unwrap();
    assert_eq!(after.freed_objects, 1);
}

#[test]
fn entry_and_mutating_iteration_limits_are_enforced() {
    let mut vm = JsRuntime::new();
    vm.eval_script("var m=new Map(); for(var i=0;i<4096;i++){m.set(i,i);}")
        .unwrap();
    assert_eq!(
        vm.eval_script("m.set(4096,0)").unwrap_err().kind,
        JsErrorKind::ExecutionLimit
    );
    check(
        &mut vm,
        "m.set(0,4).size===4096 && m.delete(1) && m.set(4096,5).size===4096",
    );
    assert_eq!(
        vm.eval_script("var s=new Set([1]); s.forEach(function(x){s.delete(x);s.add(x);})")
            .unwrap_err()
            .kind,
        JsErrorKind::ExecutionLimit
    );
}

#[test]
fn own_property_queries_distinguish_holes_and_prototypes_without_getters() {
    let mut vm = JsRuntime::new();
    for script in [
        "var m=new Map(); !m.hasOwnProperty('size') && Object.hasOwn(Map.prototype,'size')",
        "Object.hasOwn(Map.prototype,Symbol.iterator) && !Object.hasOwn(m,Symbol.iterator)",
        "var a=[,undefined]; !a.hasOwnProperty(0) && a.hasOwnProperty(1) && a.hasOwnProperty('length')",
        "var obj=Object.create(null); obj.hasOwnProperty=5; Object.hasOwn(obj,'hasOwnProperty')",
        "var n=0; Object.defineProperty(obj,'x',{get:function(){n++;}}); Object.prototype.hasOwnProperty.call(obj,'x') && n===0",
        "var s=Symbol(); obj[s]=null; Object.hasOwn(obj,s) && !Object.hasOwn(obj,Symbol())",
        "Object.hasOwn('abc','1') && !Object.hasOwn('abc','01') && Object.hasOwn(new String('abc'),'length')",
    ] {
        check(&mut vm, script);
    }
    for source in [
        "Object.hasOwn(null,'x')",
        "Object.prototype.hasOwnProperty.call(undefined,'x')",
        "new Object.hasOwn()",
    ] {
        assert_eq!(
            vm.eval_script(source).unwrap_err().kind,
            JsErrorKind::Type,
            "{source}"
        );
    }
}
