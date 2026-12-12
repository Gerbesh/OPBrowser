use op_js::{JsErrorKind, JsRuntime, JsValue, compile_module, parse_module, parse_script};

#[test]
fn import_grammar_is_independent_of_host_module_types() {
    for source in [
        "import value from './data' with {type:'json',};",
        "import './text' with {'type':'bytes'};",
        "export {x} from './text' with {type:'json'}",
        "import defer * as ns from 'dep';",
        "import source mod from 'binary';",
        "await load(); finish();",
    ] {
        parse_module(source).unwrap_or_else(|e| panic!("{source} {e}"));
        assert!(compile_module(source).is_err(), "{source}");
    }
    for source in [
        "import 'x' with {a:1}",
        "import 'x' with {a:'1','a':'2'}",
        "import 'x' with {a:'1' b:'2'}",
        "import 'x' with {'key'}",
        "import defer {a} from 'x'",
        "import source * as ns from 'x'",
    ] {
        assert!(parse_module(source).is_err(), "{source}");
    }
    for source in [
        "import source from 'mod';",
        "import defer from 'mod';",
        "import 'mod' with {};",
    ] {
        compile_module(source).unwrap_or_else(|e| panic!("{e}"));
    }
}

#[test]
fn import_evaluates_operands_in_order_and_rejects_unsupported_phases() {
    for source in [
        "new import.source('x')",
        "new import.defer('x').a",
        "import('x',1,2)",
        "import.other('x')",
        "import.meta",
        "import(,1)",
    ] {
        assert!(parse_script(source).is_err(), "{source}");
    }
    let mut vm = JsRuntime::new();
    assert_eq!(
        vm.eval_script(
            "let i='';import.source((i+='a'),(i+='b'),).catch(()=>{}); import.defer('x',); i"
        )
        .unwrap(),
        JsValue::String("ab".into())
    );
}

#[test]
fn switch_cases_share_one_lexical_scope() {
    for source in [
        "switch(a){case 1: let x;break;default:const x=1;}",
        "switch(a){case 0:var v;case 1:let v;}",
    ] {
        assert!(parse_script(source).is_err(), "{source}");
    }
    parse_script("switch(a){case 1:{let x;}break;default:{let x;}}").unwrap();
}

#[test]
fn tail_reuse_keeps_limits_and_preserves_captured_parameters() {
    let mut vm = JsRuntime::with_instruction_budget(5_000_000);
    let result = vm
        .eval_script("'use strict';function f(n,x){return n===0 ? x : f(n-1,x+1)} f(100000,1)")
        .unwrap();
    assert_eq!(result, JsValue::Number(100001.0));
    let result = vm
        .eval_script(
            "let saved;function g(n){if(n===1)saved=()=>n;return n===0 ? saved() : g(n-1)} g(2)",
        )
        .unwrap();
    assert_eq!(result, JsValue::Number(1.0));
    for body in ["return loop(n+1);", "return 1+loop(n+1);"] {
        let mut vm = JsRuntime::with_instruction_budget(10000);
        let err = vm
            .eval_script(&format!("function loop(n){{{body}}} loop(0)"))
            .unwrap_err();
        assert_eq!(err.kind, JsErrorKind::ExecutionLimit);
    }
}

#[test]
fn symbol_order_descriptors_and_getter_throws_survive_copy() {
    let mut vm = JsRuntime::new();
    for source in [
        "let a=Symbol('a'),b=Symbol('b');let obj={[b](){},[a]:1};let clone=Object.assign({},obj);Object.getOwnPropertySymbols(clone)[0]===b && clone[b].name==='[b]'",
        "let token={};let o={get x(){throw token;}};let same=false;try{o.x;}catch(e){same=e===token;}same",
        "class C{static k(x){}};!Object.getOwnPropertyDescriptor(C,'k').enumerable && C.k.length===1 && C.k.name==='k'",
        "Promise.race.name==='race' && JSON.stringify.length===3 && JSON.parse.length===2",
        "function Fixed(){Object.defineProperty(this,'0',{value:0,configurable:true})};let array=Array.of.call(Fixed,5);array[0]===5 && Object.getOwnPropertyDescriptor(array,'0').writable",
    ] {
        assert_eq!(
            vm.eval_script(source).unwrap(),
            JsValue::Boolean(true),
            "{source}"
        );
    }
}
