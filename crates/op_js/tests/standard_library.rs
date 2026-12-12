use op_js::{JsErrorKind, JsRuntime, JsValue, compile_script};

fn check(src: &str) {
    let mut vm = JsRuntime::new();
    assert_eq!(
        vm.eval_script(src).unwrap(),
        JsValue::Boolean(true),
        "{src}"
    );
}

#[test]
fn arrays_snapshot_the_length_but_observe_mutations_and_skip_holes() {
    check(
        "let a=[,2,3],ops=[];let total=a.reduce((sum,v,i)=>{ops.push(i);if(i===1){a.push(9);a[2]=6;}return sum+v;},0);total===8 && ops.join(',')==='1,2' && a.reduceRight((s,v)=>s+v,'')==='962'",
    );
    check(
        "[2,4,5].some(n=>n%2) && [2,4].every(n=>!(n%2)) && [,1].findIndex(x=>x===undefined)===0 && [2,4,2].findLastIndex(n=>n===2)===2 && [3,1,3].lastIndexOf(3,-2)===0",
    );
    check(
        "let a=[,1,2];let b=a.toReversed();a.reverse();a[0]===2 && !(2 in a) && (2 in b) && a.fill(9,1).join('')==='299' && a.with(-1,4).join('')==='294'",
    );
    check("let e;try{[2].every(()=>{throw 'x'})}catch(x){e=x}e==='x'");
    assert_eq!(
        JsRuntime::new()
            .eval_script("[].reduce((a,b)=>a+b)")
            .unwrap_err()
            .kind,
        JsErrorKind::Type
    );
}

#[test]
fn array_conversion_uses_real_iterables_and_bounded_flattening() {
    check(
        "Array.from(new Set([2,4,2]),(v,i)=>v+i).join('/')==='2/5' && Array.from('a🌱').length===2",
    );
    check(
        "Array.from({0:'a',length:2}).join('!')==='a!' && [1,[2,[3]],,4].flat(2).join('')==='1234' && [1,2].flatMap(n=>[n,n*2]).at(-1)===4",
    );
    assert_eq!(
        JsRuntime::new()
            .eval_script("Array.from({length:4097})")
            .unwrap_err()
            .kind,
        JsErrorKind::ExecutionLimit
    );
}

#[test]
fn object_enumeration_is_ordered_and_invokes_accessors_only_for_values() {
    check(
        "let n=0,o={z:1,12:'t',2:'s',get a(){n++;return 3}};o.b=4;delete o.z;o.z=5;let names=Object.keys(o).join();let before=n;let vals=Object.values(o).join();names==='2,12,a,b,z' && before===0 && vals==='s,t,3,4,5' && n===1",
    );
    check(
        "let source={z:1,a:2};let clone={...source};let dest=Object.assign({},clone);Object.keys(dest).join()==='z,a' && Object.entries(dest)[0][0]==='z' && Object.fromEntries([['a',1],['a',2]]).a===2",
    );
    check(
        "let p={},d={};Object.setPrototypeOf(d,p);Object.defineProperties(d,{x:{value:5}});p.isPrototypeOf(d) && Object.getPrototypeOf(d)===p && Object.getOwnPropertyDescriptors(d).x.value===5 && !d.propertyIsEnumerable('x') && Object.keys(d).length===0 && Object.getOwnPropertyNames(d)[0]==='x'",
    );
    check(
        "let a=Symbol('x'),o={[a]:3}; Object.assign({},o)[a]===3 && Object.keys(o).length===0 && [].constructor===Array",
    );
}

#[test]
fn string_indices_slices_and_character_codes_use_utf16_positions() {
    check(
        "let s='A🌱B';s.slice(1,-1)==='🌱' && s.substring(3,1)==='🌱' && s.substr(-1)==='B' && s.codePointAt(1)===127793 && s.charCodeAt(3)===66 && s.at(-1)==='B'",
    );
    check(
        "String.fromCodePoint(127793)==='🌱' && String.fromCharCode(65,66)==='AB' && 'giraffe'.lastIndexOf('f')===5 && 'giraffe'.endsWith('ira',4) && 'giraffe'.startsWith('ff',4)",
    );
    check(
        "let a=' Йо '.trim().toUpperCase().toLowerCase(); a==='йо' && a.padStart(4,'-').padEnd(5,'-')==='--йо-' && 'ab'.repeat(2).replaceAll('a','c')==='cbcb' && 'ab2'.search(/[0-9]/)===2",
    );
    assert_eq!(
        JsRuntime::new()
            .eval_script("'e'.repeat(10000000)")
            .unwrap_err()
            .kind,
        JsErrorKind::ExecutionLimit
    );
}

#[test]
fn numeric_literals_conversion_and_formatting() {
    check(
        "0xF_F===255 && 0b110_1===13 && 0o12===10 && 1_000.0_5e+0_1===10000.5 && parseInt(' -0xaZ')===-10 && Number.parseFloat(' +2.5e2px')===250",
    );
    check(
        "Number.isInteger(3)&&!Number.isInteger('3')&& !Number.isSafeInteger(2**53) && (255).toString(16)==='ff' && (3.125).toFixed(3)==='3.125' && (1.5).toExponential(2)==='1.50e+0'",
    );
    for source in ["0x", "0b2", "1__0", "1_.2", "1e_1", "1_", "2x"] {
        assert!(compile_script(source).is_err(), "{source}");
    }
}

#[test]
fn nested_binding_patterns_defaults_and_assignment_keep_rhs_identity() {
    check(
        "const read=([t,{value:x},b=x+1,...rest])=>t+x+b+rest.length;read([1,{value:3},undefined,'a'])===9",
    );
    check(
        "let {el:{content:body},record:{id=7}={},...rest}={el:{content:8},more:9}; body===8 && id===7 && rest.more===9 && !('el' in rest)",
    );
    check(
        "let a=3,b=1;let original=[b,2,a];let result=([a,,b]=original);result===original && a===1 && b===3",
    );
}

#[test]
fn assignment_uses_descriptors_and_keeps_thrown_identity() {
    check("let target=Object.assign(true,{v:3}); target.valueOf()===true && target.v===3");
    check(
        "let target={};Object.defineProperty(target,'x',{value:1});let error;try{Object.assign(target,{x:2})}catch(e){error=e}error instanceof TypeError && target.x===1",
    );
    check(
        "let token={},seen;try{Object.assign({},{get x(){throw token;}})}catch(e){seen=e}seen===token",
    );
    check(
        "let v=0,t=Object.seal({set x(a){v=a;}});Object.assign(t,{x:9});!Object.isExtensible(t)&&Object.isSealed(t)&&v===9",
    );
    check(
        "let t=Object.freeze({x:1});t.x=2;t.y=3;!Reflect.set(t,'x',9)&&!(delete t.x)&&Object.isFrozen(t)&&t.x===1&&!('y' in t)",
    );
    check("let t=Object.preventExtensions({}); !Reflect.defineProperty(t,'x',{value:1})");
}

#[test]
fn reflection_forwards_calls_and_constructor_receivers() {
    check(
        "function Point(x,y){this.x=x;this.y=y} let p=Reflect.construct(Point,[5,6]);p instanceof Point && Reflect.apply(function(n){return this.x+n;},p,[3])===8",
    );
    check(
        "let o={get x(){return this.value}};let sym=Symbol('k');o[sym]=3;Reflect.has(o,sym)&&Reflect.get(o,'x',{value:8})===8&&Reflect.ownKeys(o).length===2&&Reflect.deleteProperty(o,sym)&&!(sym in o)",
    );
    check(
        "function Pack(n){this.size=n}let a=Array.of.call(Pack,'one','two');a instanceof Pack && a.size===2 && a.length===2 && a[1]==='two'",
    );
    check(
        "let error;try{Boolean.prototype.valueOf.call(new Number(1))}catch(e){error=e}error instanceof TypeError && Boolean.prototype.valueOf.call(false)===false",
    );
}
