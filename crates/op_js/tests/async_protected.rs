use op_js::{JsRuntime, JsValue, compile_script, parse_script};

#[test]
fn rejected_await_enters_catch_and_preserves_receiver_across_gc() {
    let mut vm = JsRuntime::new();
    vm.eval_script(
        r#"
        var fail,result='waiting',caught=0;
        var pending=new Promise(function(resolve,reject){fail=reject;});
        class Reader {
            #prefix='ok:';
            async read(source) {
                let text='';
                try { const first=await source, other=first.value; text=other; }
                catch(error) { caught++; text=await Promise.resolve(error); }
                return this.#prefix+text;
            }
        }
        new Reader().read(pending).then(value=>{result=value;});
    "#,
    )
    .unwrap();
    assert_eq!(
        vm.global("result"),
        Some(&JsValue::String("waiting".into()))
    );
    vm.collect_garbage_with_roots(&[]).unwrap();
    vm.eval_script("fail('failed')").unwrap();
    assert_eq!(
        vm.global("result"),
        Some(&JsValue::String("ok:failed".into()))
    );
    assert_eq!(vm.global("caught"), Some(&JsValue::Number(1.0)));
}

#[test]
fn try_return_distinguishes_awaited_and_returned_rejections() {
    let mut vm = JsRuntime::new();
    vm.eval_script(
        r#"
        var result='',uncaught='',caught='',early='',tail=0;
        async function read(value) {
            try { const parsed=await value, title=parsed.title;return title; }
            catch { throw 'bad'; }
            tail++;
        }
        async function forward() {
            try { await 1; return Promise.reject('outside'); }
            catch(e) { return 'wrong'; }
        }
        async function recover() {
            try { return await Promise.reject('inside'); }
            catch(e) { return e; }
        }
        read({title:'yes'}).then(v=>{result=v;});
        read(null).catch(e=>{early=e;});
        recover().then(v=>{caught=v;});
        forward().catch(e=>{uncaught=e;});
    "#,
    )
    .unwrap();
    for (name, value) in [
        ("result", "yes"),
        ("uncaught", "outside"),
        ("caught", "inside"),
        ("early", "bad"),
    ] {
        assert_eq!(
            vm.global(name),
            Some(&JsValue::String(value.into())),
            "{name}"
        );
    }
    assert_eq!(vm.global("tail"), Some(&JsValue::Number(0.0)));
}

#[test]
fn logical_await_in_comma_expressions_only_runs_the_selected_path() {
    let mut vm = JsRuntime::new();
    vm.eval_script(
        r#"
        var trace='';
        function step(value){trace+=value;return value;}
        async function run(flag) {
            flag || await step('x');
            return flag && await step('y'),step('z');
        }
        run(true);
        step('a');
    "#,
    )
    .unwrap();
    assert_eq!(vm.global("trace"), Some(&JsValue::String("yaz".into())));
    vm.eval_script("trace='';run(false);step('a');").unwrap();
    assert_eq!(vm.global("trace"), Some(&JsValue::String("xaz".into())));
    let syntax = "async function f(){try{await 0}finally{}}";
    parse_script(syntax).unwrap();
    assert!(compile_script(syntax).is_err());
}

#[test]
fn async_branch_resumes_once_or_returns_early() {
    let mut vm = JsRuntime::new();
    vm.eval_script(
        r#"
        var trace='',a,b,c;
        async function work(flag,answer) {
            if(flag) {
                let value=await Promise.resolve(answer);
                if(value)return value;
                trace+='resumed;';
            } else trace+='skip;';
            trace+='end;';
            return 9;
        }
        work(true,0).then(value=>{a=value;});
        work(false,1).then(value=>{b=value;});
        work(true,2).then(value=>{c=value;});
        trace+='sync;';
    "#,
    )
    .unwrap();
    assert_eq!(
        vm.global("trace"),
        Some(&JsValue::String("skip;end;sync;resumed;end;".into()))
    );
    assert_eq!(vm.global("a"), Some(&JsValue::Number(9.0)));
    assert_eq!(vm.global("b"), Some(&JsValue::Number(9.0)));
    assert_eq!(vm.global("c"), Some(&JsValue::Number(2.0)));
}

#[test]
fn for_of_waits_in_order_and_stops_on_rejection() {
    let mut vm = JsRuntime::new();
    vm.eval_script(
        r#"
        var trace='',complete,answer;
        let pending=new Promise(resolve=>{complete=resolve;});
        async function run(items) {
            try {
                for(let item of items) {
                    let value=await item;
                    trace+=value;
                }
                return 'done';
            } catch(error){return error;}
        }
        run([pending,'b',Promise.reject('failed'),'never']).then(v=>{answer=v;});
    "#,
    )
    .unwrap();
    assert_eq!(vm.global("trace"), Some(&JsValue::String(String::new())));
    vm.collect_garbage_with_roots(&[]).unwrap();
    vm.eval_script("complete('a')").unwrap();
    assert_eq!(vm.global("trace"), Some(&JsValue::String("ab".into())));
    assert_eq!(vm.global("answer"), Some(&JsValue::String("failed".into())));
    let syntax = "async function f(){for(const x of xs){await x; break;}}";
    parse_script(syntax).unwrap();
    assert!(compile_script(syntax).is_err());
}

#[test]
fn only_the_async_ternary_path_waits_before_unpacking() {
    let mut vm = JsRuntime::new();
    vm.eval_script(
        r#"
        var trace='';
        async function unpack(data) {
            try {
                let a,b;
                [a,b]=data.then?(await data)():data,trace+=a+b;
            }catch(e){trace+='error';}
        }
        unpack(Promise.resolve(()=>[3,4]));
        unpack([1,2]);
        trace+='sync;';
    "#,
    )
    .unwrap();
    assert_eq!(vm.global("trace"), Some(&JsValue::String("3sync;7".into())));
}

#[test]
fn guarded_nested_for_of_skips_synchronous_items_without_recursing() {
    let mut vm = JsRuntime::new();
    vm.eval_script(
        r#"
        var result='',items=[];
        for(let i=0;i<80;i++)items.push(null);
        items.push([1,2]);
        async function run(rows) {
            try {
                for(let row of rows) if(row) {
                    let active=row.length;
                    if(active){
                        for(let item of row){
                            let value=await Promise.resolve(item);
                            result+=value;
                        }
                        await 0;
                    }
                }
                result+='done';
            } catch(e) {result+='failed';}
        }
        run(items);
    "#,
    )
    .unwrap();
    assert_eq!(vm.global("result"), Some(&JsValue::String("12done".into())));
}
