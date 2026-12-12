use op_js::{JsRuntime, JsValue, parse_script};

fn check(source: &str, expected: &str) {
    let mut vm = JsRuntime::new();
    vm.eval_script(source).unwrap();
    vm.drain_microtasks();
    assert_eq!(
        vm.eval_script("out").unwrap(),
        JsValue::String(expected.into()),
        "{source}"
    );
}

#[test]
fn sync_iteration_observes_mutations_and_closes_on_early_exits() {
    check(
        r#"
        let out="", source={
            [Symbol.iterator](){ let i=0; return {
                next(){ out+="n"; return {value:++i}; },
                return(){ out+="r"; return {}; }
            }; }
        };
        for (let x of source){out+=x; if(x===2)break;}
        function first(){ for(const x of source) return x; }
        out=out+":"+first()+":"+out;
    "#,
        "n1n2r:1:n1n2rnr",
    );
    check(
        "let a=[1,2],out=''; for (let x of a) {out+=x; if(x===1)a.push(3);}",
        "123",
    );
    check(
        "let out='';function* g(){yield 1;throw 2;} for(let x of g()){out+=x;break;}",
        "1",
    );
}

#[test]
fn iteration_assignments_include_member_patterns_and_for_in_keys() {
    check(
        r#"
      let out='', obj={}, y;
      for ([obj.x, y] of [[1,2],[3,4]]) out+=obj.x+":"+y;
      for ({a:obj.x} of [{a:'a'}]) out+=obj.x;
      for ([obj.x] in {bc:1}) out+=obj.x;
      for (obj.x of ["c"]) out+=obj.x;
    "#,
        "1:23:4abc",
    );
}

#[test]
fn thrown_next_is_preserved_and_failed_assignment_closes() {
    check(
        r#"
       let out='', bad={ [Symbol.iterator](){return {next(){throw "x";},return(){out+="q";}};} };
       try { [...bad] } catch(e) {out+=e;}
       let src={ [Symbol.iterator](){return {next(){return {value:1}},return(){out+="r";return {}}};} };
       const x=0;
       try {for(x of src) {} }catch(e){out+="e";}
    "#,
        "xre",
    );
}

#[test]
fn async_from_sync_values_are_awaited_and_lexical_bindings_are_fresh() {
    check(
        r#"
        let out='', reads=[];
        async function run(){
            for await (const [x] of [Promise.resolve([1]),[2],[3]]) {
                if (x===2) continue;
                reads.push(()=>x);
                out += await Promise.resolve(x);
            }
            return reads[0]()+reads[1]();
        }
        run().then(x=>out+=x,e=>out+="error");
    "#,
        "134",
    );
    check(
        "let out='';async function* g(){yield 1;yield 2} (async()=>{ for await(let n of g()) out+=n; })();",
        "12",
    );
}

#[test]
fn async_iterator_next_and_close_are_sequential() {
    check(
        r#"
        let out='', source={
            [Symbol.asyncIterator](){return {
                next(){out+='n'; return Promise.resolve({value:4,done:false});},
                return(){return Promise.resolve().then(()=>{out+='r';return {};});}
            }}
        };
        async function run(){for await(let x of source){out+=x;break;}out+='b';}
        run().then(()=>out+='d');
    "#,
        "n4rbd",
    );
    check(
        "let out='';async function f(){for await(let x of [Promise.reject('X')])out+=x}f().catch(e=>out+=e)",
        "X",
    );
}

#[test]
fn using_for_of_disposes_each_value_before_advancing_or_breaking() {
    check(
        "let out='';let r={ [Symbol.dispose](){out+='d'} };for(using x of [r,null,r]){out+='b';if(out.length>3)break;}",
        "bdbbd",
    );
}

#[test]
fn protected_generator_frames_resume_and_close_under_iteration() {
    check(
        "let out='';function* g(){try{yield 1;out+='wrong';}finally{out+='f';}} for (let x of g()){out+=x;break;}",
        "1f",
    );
    check(
        "let out='';function* g(){try{yield* [1,2];out+='t';}catch(e){out+='c';}out+='d';} for (const x of g()) out+=x;",
        "12td",
    );
    check(
        "let out='';function* g(){try{yield 1;}catch(e){out+=e;}finally{out+='f';}}let it=g();it.next();it.throw('x');",
        "xf",
    );
    check(
        "let out='';async function run(){try{for await(const v of [Promise.reject('X')])out+=v;}catch(e){out+=e;}}run();",
        "X",
    );
}

#[test]
fn inherited_iterator_replaces_array_indexing() {
    check(
        "let out='';Array.prototype[Symbol.iterator]=function*(){yield this[0];yield 42;};function read([x,y]){out+=x+':'+y}read([1,2]);",
        "1:42",
    );
}

#[test]
fn iterator_rest_preserves_a_thrown_value_getter() {
    check(
        "let out='';let src={ [Symbol.iterator](){return {next(){return {get value(){throw 'X'}}},return(){out+='wrong';}}}};function take([...x]){} try{take(src)}catch(e){out+=e}",
        "X",
    );
}

#[test]
fn invalid_iteration_heads_fail_early() {
    for s in [
        "for await (x of xs) {}",
        "async function f(){for await (let x in xs) {}}",
        "async function f(){for await (;;) {}}",
        "for (const [a,a] of xs) {}",
        "for (async of xs) {}",
    ] {
        assert!(parse_script(s).is_err(), "{s}");
    }
}
