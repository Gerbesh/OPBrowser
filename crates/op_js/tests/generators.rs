use op_js::{JsErrorKind, JsRuntime, JsValue};

fn check(src: &str) {
    assert_eq!(
        JsRuntime::new().eval_script(src).unwrap(),
        JsValue::Boolean(true),
        "{src}"
    );
}

#[test]
fn suspension_keeps_receiver_locals_and_operands_until_next() {
    check(
        "let calls=0;function* g(n){calls++;let sum=n+(yield n*2);yield sum;return ++sum}let it=g(2);let lazy=calls===0;let a=it.next(99);let b=it.next(7);let c=it.next();lazy && a.value===4 && !a.done && b.value===9 && !b.done && c.done && c.value===10 && it.next().done && it[Symbol.iterator]()===it",
    );
    check("let o={a:5,*read(){yield this.a;}};let i=o.read();i.next().value===5 && i.next().done");
    check(
        "class A{*items(){for(let i=0;i<3;i++){yield i;}}}Array.from(new A().items()).join('')==='012'",
    );
    check(
        "let g=function*(){yield;yield 3};let i=g();i.next().value===undefined && i.next().value===3",
    );
}

#[test]
fn delegation_forwards_sent_values_and_preserves_return_values() {
    check(
        "function* part(){let n=yield 4;return n*2}function* g(){yield* ['a','b'];let k=yield* part();yield k;}let it=g();it.next().value==='a' && it.next().value==='b' && it.next().value===4 && it.next(7).value===14 && it.next().done",
    );
    check("function* g(){yield* [];yield 2;yield* 'ab'}[...g()].join('-')==='2-a-b'");
    check("let out='';function* g(){yield 1;yield 2;return 3}for(let x of g()){out+=x}out==='12'");
}

#[test]
fn completion_throw_reentry_and_resource_limits() {
    check(
        "function* g(){yield 4;yield 8}let a=g(),b=g();a.next();let end=a.return(9),caught;try{b.throw(12)}catch(e){caught=e}end.done && end.value===9 && caught===12 && b.next().done && a.next().done",
    );
    check(
        "function* g(){yield 1;throw 'lost'}let e;try{let x=[...g()]}catch(reason){e=reason}e==='lost'",
    );
    check(
        "let it;function* g(){yield it.next()}it=g();let failed=false;try{it.next()}catch(e){failed=e instanceof TypeError}failed && it.next().done",
    );
    let mut vm = JsRuntime::with_instruction_budget(200);
    assert_eq!(
        vm.eval_script("function* forever(){while(true)yield 1;}[...forever()]")
            .unwrap_err()
            .kind,
        JsErrorKind::ExecutionLimit
    );
    assert_eq!(
        vm.eval_script("function* g(){}new g()").unwrap_err().kind,
        JsErrorKind::Type
    );
}

#[test]
fn gc_marks_stack_environments_and_nested_iterators() {
    let mut vm = JsRuntime::new();
    vm.eval_script("function* inner(){let item={n:21};yield 1;return item.n}function* outer(){let f=x=>x+1;yield f(yield* inner())}let it=outer();it.next()").unwrap();
    vm.collect_garbage_with_roots(&[]).unwrap();
    assert_eq!(
        vm.eval_script("it.next().value").unwrap(),
        JsValue::Number(22.0)
    );
    vm.eval_script("it=null").unwrap();
    vm.collect_garbage_with_roots(&[]).unwrap();
}

#[test]
fn async_requests_queue_behind_await_and_adopt_promises() {
    let mut vm = JsRuntime::new();
    vm.eval_script(
        r"
        let deliver;let input=new Promise(r=>{deliver=r});let out='';
        async function* rows(){let n=await input;yield Promise.resolve(n);return 9}
        let it=rows();it.next().then(x=>out+=x.value);it.next().then(x=>out+=x.done?x.value:0);
    ",
    )
    .unwrap();
    vm.drain_microtasks();
    assert_eq!(
        vm.eval_script("out").unwrap(),
        JsValue::String(String::new())
    );
    vm.collect_garbage_with_roots(&[]).unwrap();
    vm.eval_script("deliver(4)").unwrap();
    vm.drain_microtasks();
    assert_eq!(vm.eval_script("out").unwrap(), JsValue::String("49".into()));
    vm.eval_script(
        "async function* fail(){yield Promise.reject('failed')}fail().next().catch(e=>out=e)",
    )
    .unwrap();
    vm.drain_microtasks();
    assert_eq!(
        vm.eval_script("out").unwrap(),
        JsValue::String("failed".into())
    );
}
