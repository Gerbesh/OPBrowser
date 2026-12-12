use op_js::{JsErrorKind, JsRuntime, JsValue, compile_script};

fn yes(source: &str) {
    assert_eq!(
        JsRuntime::new().eval_script(source).unwrap(),
        JsValue::Boolean(true),
        "{source}"
    );
}

#[test]
fn sticky_regex_anchors_at_the_utf16_cursor_and_resets_on_failure() {
    yes(
        r#"let p=/x/yi; p.lastIndex=2;let hit=p.exec('🌱X');let end=p.lastIndex;
    p.lastIndex=0;
    hit.index===2 && end===3 && p.flags==='iy' && p.sticky && !p.test('yx') && p.lastIndex===0"#,
    );
    yes("let p=new RegExp('a','gy');p.test('abba') && !p.test('abba') && p.lastIndex===0");
    assert!(compile_script("/a/yy").is_err());
}

#[test]
fn chain_skips_keys_and_arguments_while_preserving_this() {
    yes("let n=0,o={n:3,m(x){return this.n+x}}; let a=null;
    a?.[n++].f(n++)===undefined && o.missing?.(n++)===undefined && n===0 &&
    o.m?.(2)===5 && o?.m(4)===7 && (o?.m)(1)===4 && o?.['m']?.(...[5])===8 &&
    (false?.xx ?? 1)===1 && (true?.5:9)===0.5");
    yes("let calls=0; function f(){calls++;return {v:3}} let x=f()?.v; x===3 && calls===1");
    assert_eq!(
        JsRuntime::new()
            .eval_script("(null?.v).x")
            .unwrap_err()
            .kind,
        JsErrorKind::Type
    );
    assert!(compile_script("obj?.x = 2").is_err());
    assert!(compile_script("obj?.x++").is_err());
}

#[test]
fn delete_chain_has_reference_semantics() {
    yes("let a={b:{c:5}},i=0;delete a?.b.c && !('c' in a.b) && delete null?.[i++] && i===0");
}

#[test]
fn spread_snapshots_in_source_order_and_preserves_surrounding_holes() {
    yes(
        "let a=[3,4]; let b=[,...a,a.push(5),...a,...'🌱']; !(0 in b) && b.length===8 && b[3]===3 && b[6]===5 && b[7]==='🌱'",
    );
    yes(
        "function C(x,y){this.sum=x+y} function f(){return new C(...arguments)} f(...[5,7]).sum===12",
    );
    yes("let a=[1,2];function f(x,y,z){return x+y+z}f(...a,a.pop())===5");
    assert!(JsRuntime::new().eval_script("[...null]").is_err());
    assert_eq!(
        JsRuntime::new()
            .eval_script("[0,...Array(4096)]")
            .unwrap_err()
            .kind,
        JsErrorKind::ExecutionLimit
    );
}

#[test]
fn power_associates_right_and_compound_operators_use_one_reference() {
    yes(
        "let i=0,x=[2];x[i++]**=3; x[0]|=3; x[0]&=7; x[0]^=1; i===1 && x[0]===2 && 2**3**2===512 && (-2)**2===4 && 2**-2===0.25",
    );
    assert!(compile_script("-2**2").is_err());
}

#[test]
fn tagged_sites_keep_raw_and_cooked_parts_receiver_and_identity_after_gc() {
    let mut vm = JsRuntime::new();
    vm.eval_script(r#"let first=null;
    let o={k:4,tag(t,x){if(!first)first=t;return first===t && this.k===4 && t.raw[0]==='a\\nb' && t[0]==='a\nb' && t[1]==='z' && x===5;}};
    function paint(){return o.tag`a\nb${5}z`} paint()"#).unwrap();
    vm.collect_garbage_with_roots(&[]).unwrap();
    assert_eq!(vm.eval_script("paint()").unwrap(), JsValue::Boolean(true));
}

#[test]
fn terminal_class_assertions_keep_the_delimiter_for_the_next_match() {
    let mut vm = op_js::JsRuntime::new();
    for src in [
        r"var r=/(?:x|a(?:(?=[a;])|$))/g;var s='xaa;a';r.exec(s)[0]==='x' && r.exec(s).length===1 && r.lastIndex===2 && r.exec(s).index===2 && r.lastIndex===3 && r.exec(s).index===4",
        r"'abac'.replace(/(a)(?=[bc])/g,'[$1:$&]')==='[a:a]b[a:a]c'",
        r"'abac'.match(/a(?=[bc])/g).length===2 && 'abac'.split(/a(?=[bc])/).join('.')==='.b.c'",
        r"'baab'.match(/(?=[a])/g).length===2 && 'baab'.replace(/(?=[a])/g,'*')==='b*a*ab'",
        r"var item=/(?:p|[{]([^}]*)[}](?:(?=[;\s}])|$))/gi;var m=item.exec('{color} ;');m[1]==='color' && item.lastIndex===7 && m.length===2",
    ] {
        assert_eq!(
            vm.eval_script(src).unwrap(),
            op_js::JsValue::Boolean(true),
            "{src}"
        );
    }
}

#[test]
fn object_methods_retain_their_home_and_read_its_current_prototype() {
    yes(
        "let a={x:2,read(){return this.x+1}};let obj={__proto__:a,x:5,m(){return super.read()}};let f=obj.m;let first=f.call({x:8});Object.setPrototypeOf(obj,{read(){return this.x+3}});first===9 && obj.m()===8",
    );
    yes(
        "let a={set x(v){this.y=v*2}};let o={set x(v){super.x=v}};Object.setPrototypeOf(o,a);o.x=5;o.y===10 && !('y' in a)",
    );
    let mut vm = JsRuntime::new();
    vm.eval_script("let f=({__proto__:{x:12},method(){return super.x}}).method")
        .unwrap();
    vm.collect_garbage_with_roots(&[]).unwrap();
    assert_eq!(vm.eval_script("f()").unwrap(), JsValue::Number(12.0));
    assert!(vm.eval_script("new f()").is_err());
    assert!(compile_script("new import('./page.js').method").is_err());
}

#[test]
fn conflicting_block_bindings_are_rejected_before_script_execution() {
    for source in [
        "{ { var f; } async function* f(){} }",
        "{function* f(){} const f=1}",
        "{function f(){} function* f(){}}",
        "{let x; if(false){var x}}",
    ] {
        assert_eq!(
            compile_script(source).unwrap_err().kind,
            JsErrorKind::Syntax,
            "{source}"
        );
    }
    yes("let q=9;{function* r(){var q=4;yield q;}let q=r().next().value;}q===9");
}

#[test]
fn utf16_literals_keep_isolated_units_distinct_and_join_adjacent_pairs() {
    yes(
        r"let a='\ud800',b='\udc00'; typeof a==='string' && a.length===1 && a!==b && a!=='\ufffd' && a<b && (a+b)==='\u{10000}' && (a+b)[0]===a && b.charCodeAt(0)===56320",
    );
    yes(
        r"let p='\ud83d\udc1f';p.charAt(0)===p[0] && p.slice(0,1)===String.fromCharCode(55357) && p.at(1)===p[1] && p[0]+p[1]===p",
    );
    yes(
        r#"let s='A\udc01\ud800\udc00\ud802';JSON.stringify(s)==='"A\\udc01\u{10000}\\ud802"' && [...s].length===4 && new Set([s[1],s[4],'\ufffd']).size===3"#,
    );
}
