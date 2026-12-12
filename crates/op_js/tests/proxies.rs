use op_js::{JsErrorKind, JsRuntime, JsValue};

fn check(src: &str) {
    assert_eq!(
        JsRuntime::new().eval_script(src).unwrap(),
        JsValue::Boolean(true),
        "{src}"
    );
}

#[test]
fn traps_observe_receivers_and_string_keys_and_forward_when_absent() {
    check(
        "let a={x:1},p=new Proxy(a,{get(t,k,r){return r===p && k==='0' ? t.x+1 : t[k]},set(t,k,v,r){t[k]=v*2;return r===p}});p.x=7;p[0]===15 && 'x' in p && delete p.x && !('x' in a)",
    );
    check(
        "let p=new Proxy({x:4,y:9},{ownKeys(){return ['y']},get(t,k){return t[k]*2}});Object.keys(p).join()==='y' && Object.assign({},p).y===18 && Reflect.get(p,'y')===18",
    );
    check(
        "let a={};let p=new Proxy(new Proxy(a,{}),{});Reflect.set(p,'foo',8) && p.foo===8 && a.foo===8",
    );
    check(
        "let tag=Symbol('key');let p=new Proxy({[tag]:2},{});Object.assign({},p)[tag]===2 && Reflect.ownKeys(p)[0]===tag",
    );
}

#[test]
fn callable_and_constructible_proxy_and_revoked_brand() {
    check(
        "function F(a){this.x=a};let p=new Proxy(F,{construct(t,args){return new t(args[0]+1)},apply(t,receiver,args){return receiver.n+args[0]}});(new p(5)).x===6 && Reflect.apply(p,{n:3},[2])===5",
    );
    check(
        "let pair=Proxy.revocable(()=>3,{});let p=pair.proxy;let n=p();pair.revoke();pair.revoke();try{p()}catch(e){n+=1}typeof p==='function' && n===4",
    );
    check(
        "let pair=Proxy.revocable([],{});let ok=Array.isArray(pair.proxy);pair.revoke();try{Array.isArray(pair.proxy)}catch(e){ok=ok && e instanceof TypeError}ok",
    );
}

#[test]
fn protected_properties_and_throws_are_not_silently_discarded() {
    for src in [
        "let p=new Proxy(Object.freeze({x:1}),{get(){return 2}});p.x",
        "Object.keys(new Proxy({x:1},{ownKeys(){return ['x','x']}}))",
        "Reflect.ownKeys(new Proxy(Object.freeze({x:1}),{ownKeys(){return []}}))",
        "let pair=Proxy.revocable([],{});pair.revoke();Array.isArray(pair.proxy)",
    ] {
        assert_eq!(
            JsRuntime::new().eval_script(src).unwrap_err().kind,
            JsErrorKind::Type
        );
    }
    check(
        "let marker={};let p=new Proxy({},{get(){throw marker}});let error;try{p.x}catch(e){error=e}error===marker",
    );
}

#[test]
fn collection_retains_live_target_and_handler_until_revocation() {
    let mut vm = JsRuntime::new();
    vm.eval_script("let p=Proxy.revocable({x:9},{get(t,k){return t[k]+2}});")
        .unwrap();
    vm.collect_garbage_with_roots(&[]).unwrap();
    assert_eq!(vm.eval_script("p.proxy.x").unwrap(), JsValue::Number(11.0));
    vm.eval_script("p.revoke()").unwrap();
    vm.collect_garbage_with_roots(&[]).unwrap();
    assert_eq!(
        vm.eval_script("p.proxy.x").unwrap_err().kind,
        JsErrorKind::Type
    );
}

#[test]
fn json_visits_proxy_properties_via_their_traps() {
    check("let a=new Proxy([3],{get(t,k){return k==='0'?9:t[k]}});JSON.stringify(a)==='[9]'");
    check(
        "let p=new Proxy({x:1},{deleteProperty(){throw 'delete'}});let reason;try{JSON.parse('[1,2]',function(k){if(k==='0')this[1]=p})}catch(e){reason=e}reason==='delete'",
    );
    check(
        "let p=new Proxy([],{get(){return {valueOf(){throw 'length'}}}});let reason;try{JSON.parse('[1,2]',function(k){if(k==='0')this[1]=p})}catch(e){reason=e}reason==='length'",
    );
}
