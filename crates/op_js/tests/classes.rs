use op_js::{JsErrorKind, JsRuntime, JsValue, compile_module, parse_script};

fn check(source: &str) {
    let mut vm = JsRuntime::new();
    assert_eq!(vm.eval_script(source).unwrap(), JsValue::Boolean(true));
}

#[test]
fn class_fields_methods_and_accessors_preserve_the_receiver() {
    check(
        r#"
        let key='read';
        class Meter {
            #value;
            #bump(n){ this.#value += n; }
            update=this.#bump.bind(this);
            first=1;
            second=this.first+2;
            constructor(start=0){this.#value=start;}
            get value(){return this.#value;}
            set value(n){this.#value=n;}
            [key](){return this.#value;}
            static #total=1;
            static { this.#total++; }
            static get count(){return this.#total;}
            static add(){return ++this.#total;}
        }
        let a=new Meter(5),b=new Meter();
        a.update(2); b.value=4;
        let fields=0, methods=0;
        for(let key in a)fields++;
        for(let key in Meter.prototype)methods++;
        for(let key in Meter)methods++;
        a.read()===7 && b.value===4 && a.second===3 &&
        a.read===b.read && a.constructor===Meter && a instanceof Meter &&
        Meter.count===2 && Meter.add()===3 &&
        fields===3 && methods===0 && a['#value']===undefined;
    "#,
    );
}

#[test]
fn private_brands_are_per_evaluation_own_and_retained_by_gc() {
    let mut vm = JsRuntime::new();
    vm.eval_script(
        r#"
        function factory(value) {
            return class Counter {
                #v = {value:value};
                static has(obj){return #v in obj;}
                static read(obj){return obj.#v.value;}
                static write(obj){obj.#v=0;}
                self(){return Counter;}
            };
        }
        let A=factory(3),B=factory(4),a=new A(),b=new B();
    "#,
    )
    .unwrap();
    vm.collect_garbage_with_roots(&[]).unwrap();
    assert_eq!(
        vm.eval_script(
            r#"
        A.has(a) && !B.has(a) && !A.has(Object.create(a)) && !A.has({...a}) &&
        A.read(a)===3 && B.read(b)===4 && b.self()===B && typeof Counter==='undefined'
    "#
        )
        .unwrap(),
        JsValue::Boolean(true)
    );
    for source in [
        "A.read(b)",
        "A.read(Object.create(a))",
        "B.write(a)",
        "A()",
        "new a.self()",
    ] {
        assert_eq!(
            vm.eval_script(source).unwrap_err().kind,
            JsErrorKind::Type,
            "{source}"
        );
    }
}

#[test]
fn derived_classes_initialize_after_super_and_forward_the_receiver() {
    check(
        r#"
        class Base {
            #value=1;
            constructor(n){this.start=n+this.#value;}
            getValue(){return this.start+this.extra;}
            static who(){return this.label;}
        }
        class Child extends Base {
            static label='child';
            #value=2;
            extra=this.start+this.#value;
            constructor(n){super(n+1);this.done=true;}
            getValue(){return super.getValue()+1;}
            static who(){return super.who()+'!';}
        }
        class Leaf extends Child {}
        let c=new Leaf(3);
        c.done && c.start===5 && c.extra===7 && c.getValue()===13 &&
        Leaf.who()==='child!' && c instanceof Leaf && c instanceof Child && c instanceof Base;
    "#,
    );
}

#[test]
fn base_constructor_sees_overrides_and_super_accessors_use_the_instance() {
    check(
        r#"
        class A {
            #n=1;
            constructor(){this.initial=this.label();}
            label(){return 'A';}
            get score(){return this.#n;}
            set score(n){this.#n=n;}
        }
        class B extends A {
            label(){return 'B';}
            bump(){super.score=3;let old=super.score++;super.score+=2;return old+super.score;}
        }
        class C extends B {constructor(){super();}}
        let c=new C();
        c.initial==='B' && c.bump()===9 && c.score===6 && c instanceof C;
    "#,
    );
}

#[test]
fn private_accessors_and_optional_reads_still_check_the_brand() {
    check(
        r#"
        class Token {
            #value=1;
            get #v(){return this.#value;}
            set #v(v){this.#value=v;}
            static read(item){return item?.#v;}
            static write(item,v){item.#v=v;}
        }
        let token=new Token();
        Token.write(token,6);
        Token.read(token)===6 && Token.read(null)===undefined;
    "#,
    );
    assert!(parse_script("class X { #x; clear(){delete this.#x;} }").is_err());
}

#[test]
fn public_and_default_class_exports_are_linked_after_collection() {
    let mut vm = JsRuntime::new();
    vm.eval_script("var result=0").unwrap();
    let module=compile_module("export class A { value=2 } export default class B extends A { read(){return this.value+3} }").unwrap();
    let id = vm.evaluate_module(&module, &[]).unwrap();
    vm.collect_garbage_with_roots(&[]).unwrap();
    let entry = compile_module(
        "import B,{A} from './classes'; let b=new B(); if(b instanceof A) result=b.read();",
    )
    .unwrap();
    vm.evaluate_module(&entry, &[id]).unwrap();
    assert_eq!(vm.eval_script("result").unwrap(), JsValue::Number(5.0));
    assert!(compile_module("export default class { field=2; }").is_ok());
}

#[test]
fn invalid_private_access_and_constructor_states_are_rejected() {
    for source in [
        "value.#field",
        "class A { read(){return this.#x} }",
        "class A { #x; #x; }",
        "class A { #constructor; }",
        "class A { constructor(){} constructor(){} }",
        "class A { constructor(){super()} }",
        "class A { static prototype=4 }",
    ] {
        assert_eq!(
            parse_script(source).unwrap_err().kind,
            JsErrorKind::Syntax,
            "{source}"
        );
    }
    for body in ["this.x=1;super()", "super();super()", ""] {
        let err = JsRuntime::new()
            .eval_script(&format!(
                "class A {{}} class B extends A {{constructor(){{{body}}}}} new B()"
            ))
            .unwrap_err();
        assert_eq!(err.kind, JsErrorKind::Reference);
    }
}

#[test]
fn superclass_rest_arguments_and_tagged_method_calls() {
    check(
        r#"
        class Base {
            constructor(a,b){this.sum=a+b;}
            tag(parts,value){return this.sum + value;}
        }
        let Child=class extends Base {
            constructor(...args){super(...args);}
            read(){return super.tag`sum ${4}`;}
        };
        new Child(2,3).read()===9;
    "#,
    );
}
