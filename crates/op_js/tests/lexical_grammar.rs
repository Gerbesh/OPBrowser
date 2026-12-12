use op_js::{JsErrorKind, JsRuntime, JsValue, TokenKind, compile_module, parse_script, tokenize};

fn rejects(cases: &[&str]) {
    for source in cases {
        assert_eq!(
            parse_script(source).unwrap_err().kind,
            JsErrorKind::Syntax,
            "{source}"
        );
    }
}

fn accepts(cases: &[&str]) {
    for source in cases {
        parse_script(source).unwrap_or_else(|e| panic!("{source}: {e}"));
    }
}

#[test]
fn resource_declarations_and_finally_await_are_validated_before_lowering() {
    use op_js::{compile_script, parse_module};
    for src in [
        "{using a=resource(),b=other;}",
        "async function f(){ {await using a=resource();} }",
        "async function f(){try { throw 1; } finally { await finish(); }}",
        "let f=async()=>{try{}finally{await finish();}};",
    ] {
        parse_script(src).unwrap_or_else(|e| panic!("{src}: {e}"));
        assert!(compile_script(src).is_err(), "{src}");
    }
    for src in [
        "using a=null;",
        "await using b=open();",
        "using x=null; export {x};",
    ] {
        parse_module(src).unwrap_or_else(|e| panic!("{src}: {e}"));
        assert!(compile_module(src).is_err(), "{src}");
    }
    rejects(&[
        "using a=null;",
        "{using a,b=null;}",
        "{using a=null,a=null;}",
        "{using a=null;let a;}",
        "{await using a=null;}",
        "if(false)using a=null;",
        "switch(x){case 0:using a=null;}",
    ]);
    assert!(parse_module("export using x=null;").is_err());
}

#[test]
fn syntax_retains_large_integers_and_decorators_without_executing_them() {
    use op_js::{Expression, Statement, compile_script};
    let large = "0xffffffffffffffff_ffffffffffffffff_ffffffffffffffffn";
    let parsed = parse_script(large).unwrap();
    assert!(
        matches!(&parsed.statements[0], Statement::Expression(Expression::LargeBigInt(raw)) if raw==large)
    );
    let decorated =
        r"@factory.decorate('x') @\u0064() class C { @mark m(){} @(choose(x)) static field; }";
    let parsed = parse_script(decorated).unwrap();
    let Statement::Variable { declarations, .. } = &parsed.statements[0] else {
        panic!("expected class binding")
    };
    let Some(Expression::Class(class)) = &declarations[0].initializer else {
        panic!("expected class")
    };
    assert_eq!(class.decorators.len(), 2);
    assert_eq!(class.members[0].decorators.len(), 1);
    assert_eq!(class.members[1].decorators.len(), 1);
    for src in [
        large,
        decorated,
        "let C=@deco() class {};",
        "class C {@d x;}",
    ] {
        parse_script(src).unwrap();
        assert_eq!(
            compile_script(src).unwrap_err().kind,
            JsErrorKind::ExecutionLimit
        );
    }
    rejects(&[
        "0xffff__ffffn",
        "@d function f(){}",
        "@class C{}",
        "@name[key] class C{}",
        "class C {@d constructor(){}}",
        "class C {@d static {}}",
    ]);
}

#[test]
fn conditional_for_no_in_and_let_expression_statement_boundaries() {
    rejects(&[
        "for(true ? 0 : 0 in {};false;);",
        "for(let x=0 in {};false;);",
        "if(false) let\n[x] = [];",
    ]);
    accepts(&[
        "for(true ? 0 in {} : 0;false;);",
        "for(true ? 0 : (0 in {});false;);",
        "for(let x=obj.in;false;);",
        "function* yield() { yield 1; }",
    ]);
    let mut vm = JsRuntime::new();
    assert_eq!(
        vm.eval_script("if(false) let // end\n x=3; while(false) let\n y=5; x+y;")
            .unwrap(),
        JsValue::Number(8.0)
    );
}

#[test]
fn sloppy_with_lookup_shadowing_and_receivers_survive_collection() {
    let mut vm = JsRuntime::new();
    assert_eq!(
        vm.eval_script(
            r"
        let x=2, read, result=0;
        with ({x:4, inc(){return ++this.x;}}) {
            result=inc();
            read=()=>x;
            { let x=20; result+=x; }
            x+=5;
        }
        x===2 && result===25 && read()===10
    "
        )
        .unwrap(),
        JsValue::Boolean(true)
    );
    vm.collect_garbage_with_roots(&[]).unwrap();
    assert_eq!(vm.eval_script("read()").unwrap(), JsValue::Number(10.0));
    rejects(&["'use strict'; with({}) {}", "class C { f(){with({}) {}} }"]);
}

#[test]
fn with_respects_live_unscopables_deletion_and_loop_exits() {
    let mut vm = JsRuntime::new();
    assert_eq!(
        vm.eval_script(
            r"
        var a=1, b=2, before=0, after=0;
        var obj={a:5,b:7};
        obj[Symbol.unscopables]={a:true};
        for(let i=0;i<2;i++){
            with(obj){
                before=a+b;
                obj[Symbol.unscopables].a=false;
                after=a+b;
                delete b;
                break;
            }
        }
        before===8 && after===12 && a===1 && b===2 && !('b' in obj)
    "
        )
        .unwrap(),
        JsValue::Boolean(true)
    );
}

#[test]
fn regexp_group_modifiers_are_scoped_and_case_sensitive() {
    accepts(&[
        r"/(?i:a)(?-s:b)(?sm-i:c)(?:d)/",
        r"/(?i-:a)/",
        r"/[()](?=[0-9])?\(/",
        r"/((?:a|b)+?){2,3}/u",
        r"/\p{Letter}+\u{1f4dd}{2}/u",
        r"/(?<=a)b(?<!c)d/u",
    ]);
    rejects(&[
        r"/(?-s)/",
        r"/(?-I:a)/",
        r"/(?m-m:a)/",
        r"/(?imsi-:a)/",
        r"/(?y-:a)/",
        r"/(?-İ:a)/",
        r"/(?d:a)/",
        r"/(?M:a)/",
        r"/(?-:x)/",
        r"/(?i--s:x)/",
        r"/.(?<=.)?/",
        r"/(?<!b){1,2}/",
        r"/(?=x)+/u",
        r"/(?<!x)*/u",
        r"/(foo/",
        r"/foo)/",
        r"/foo{88,2}/",
        r"/a*+/",
        r"/a/uv",
        r"/a/π",
        "/a\u{2028}b/",
        "/a\\\u{2029}b/",
    ]);
}

#[test]
fn regexp_names_are_decoded_before_validation_and_lookup() {
    accepts(&[
        r"/(?<name_1>x)\k<name_1>/u",
        r"/\k<a>(?<\u0061>.)/u",
        r"/(?<π>x)|(?<\u03c0>y)/u",
        r"/(?<\uD801\uDC00>a)\k<𐐀>/u",
        r"/\k<ascii>/",
        r"/[(?<foo>)]/",
    ]);
    rejects(&[
        r"/(?<ab>.)\k<a>/u",
        r"/(?<>a)/u",
        r"/\k<>/u",
        r"/(?<a\uD801>.)/",
        r"/(?<:a>a)/u",
        r"/(?<1>x)/",
        r"/(?<\u200c>.)/",
        r"/(?<x>.)\k<z>/",
        r"/(?<a>1)(?<\u0061>2)/",
        r"/(?:(?<q>.)|b)(?<q>b)/u",
    ]);
}

#[test]
fn statement_blocks_and_expression_bodies_have_different_slash_goals() {
    accepts(&["{}/a/;", "function f(x) {}/1/;", "if (true) /a/.test('a')"]);
    for src in [
        "x={} / 2",
        "let f=function(){} / 2",
        "f() / 2",
        "let x=()=>{} / 2",
    ] {
        let tokens = tokenize(src).unwrap();
        assert!(
            tokens.iter().any(|token| token.kind == TokenKind::Slash),
            "{src}"
        );
    }
}

#[test]
fn unicode_identifier_properties_cover_letters_marks_digits_and_joiners() {
    accepts(&[
        r"var x\u0eba\u{119d1}\u{119e4}\u{16f4f} = 0;",
        r"class Example { #_\u{11f50}\u{10efa}\u{11b67}\u{1e6f5}; }",
        "let x\u{1acf}\u{1ae0}\u{1aeb}=0;",
        "let \u{10940}\u{11de5}=1;",
        "let \u{2118}\u{200c}\u{200d}=true;",
    ]);
    rejects(&[
        r"let \u0eba=0",
        r"let \u{11de5}=0",
        r"let \u{1acf}=1",
        r"let \u{1e6f5}=0",
        r"let x\u{1f4dd}=1",
    ]);
}

#[test]
fn strict_targets_and_bindings_distinguish_references_from_writes() {
    accepts(&[
        "'use strict'; eval('1'); arguments.x++; obj.eval ||= 1;",
        "var eval=1; arguments--; eval *= 2;",
        "class C { eval(arguments2){return arguments2;} }",
        r#"'use strict'; let str="\\6"; let nul="\0";"#,
    ]);
    rejects(&[
        "'use strict'; eval *= 2;",
        "'use strict'; arguments ||= 0;",
        "'use strict'; eval--;",
        "'use strict'; ++arguments;",
        "'use strict'; function f(){ eval=42; }",
        "'use strict'; delete x;",
        "'use strict'; function arguments(){}",
        "function eval(){'use strict';}",
        "(function arguments(){'use strict';})",
        "'use strict'; var a,arguments,b;",
        "'use strict'; try{}catch(eval){}",
        "class yield {}",
        "let C=class eval {}",
        "class C { m(){ ++arguments; } }",
        "var import=0;",
        "var extends=0;",
        "var enum;",
        r#"function f(){"\6";"use strict";}"#,
        r#"'use strict'; "\8";"#,
        r#"'use strict'; ({"\036":true});"#,
    ]);
    let mut vm = JsRuntime::new();
    assert_eq!(
        vm.eval_script(r"'\377'==='\xff' && '\141'==='a'").unwrap(),
        JsValue::Boolean(true)
    );
}

#[test]
fn declarations_in_unbraced_statement_positions_and_import_aliases() {
    accepts(&[
        "if(true) function f(){}",
        "while(false){let x;}",
        "label: function f(){}",
    ]);
    rejects(&[
        "'use strict'; if(true) function f(){}",
        "while(false) let x;",
        "if(false);else class C{}",
        "for(;;) const x=1;",
        "for(x in {}) a:b:function f(){}",
        "do const a=1; while(false)",
        "with({}) const a=1;",
        "with({}) let [x]=a;",
    ]);
    for src in [
        "import {eval as f, class as C, default as D} from 'a';",
        "import {static as s} from 'a';",
    ] {
        compile_module(src).unwrap_or_else(|e| panic!("{src}: {e}"));
    }
    for src in [
        "import {x as eval} from 'a';",
        "import {static} from 'a';",
        "import * as yield from 'a';",
        "import extends from 'a';",
        "import {class} from 'a';",
    ] {
        assert!(compile_module(src).is_err(), "{src}");
    }
}
