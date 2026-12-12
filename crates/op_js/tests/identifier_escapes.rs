use op_js::{JsErrorKind, JsRuntime, JsValue, TokenKind, parse_script, tokenize};

#[test]
fn async_must_be_literal_only_when_used_as_a_modifier() {
    for src in [
        r"\u0061sync () => {}",
        r"({\u0061sync* m(){}})",
        r"class C { a\u0073ync m(){} }",
        r"(a\u0073ync function(){})",
    ] {
        assert!(parse_script(src).is_err(), "{src}");
    }
    check(r"let \u0061sync = 2; let o = {a\u0073ync(){return async;}}; o.async()===2");
}

#[test]
fn strict_reserved_names_reject_bindings_but_not_property_names() {
    for src in [
        r"'use strict'; var privat\u0065 = 1;",
        r"'other'; 'use strict'; let f = ({privat\u0065})=>{};",
        r"function f(){ 'use strict'; let \u0070rivate = 2; }",
        r"let f=()=>{ 'use strict'; return priv\u0061te; }",
        r"class C { m(){ let privat\u0065 = 2; } }",
    ] {
        assert!(parse_script(src).is_err(), "{src}");
    }
    check(r"'use strict'; let o={private:1}; o.privat\u0065===1");
    check(r"'use\x20strict'; function f(){'use strict';} var privat\u0065=1; private===1");
}

fn check(source: &str) {
    let mut vm = JsRuntime::new();
    assert_eq!(vm.eval_script(source).unwrap(), JsValue::Boolean(true));
}

#[test]
fn raw_and_escaped_names_agree_and_offsets_are_source_bytes() {
    let src = r"π\u0061\u{10400}2";
    let t = tokenize(src).unwrap();
    assert_eq!(t[0].kind, TokenKind::Identifier("πa𐐀2".into()));
    assert_eq!((t[0].start, t[0].end), (0, src.len()));
    check(r"let \u03c0=1; let 你好=2; let \u{10400}x=3; let \u0024\u005f=4; π+你\u597d+𐐀x+$_===10");
}

#[test]
fn escaped_keywords_are_property_names_only() {
    let tokens = tokenize(r"if i\u0066 iff i\u0066f").unwrap();
    assert_eq!(tokens[0].kind, TokenKind::If);
    assert_eq!(tokens[1].kind, TokenKind::EscapedKeyword("if".into()));
    assert_eq!(tokens[2].kind, TokenKind::Identifier("iff".into()));
    assert_eq!(tokens[2].kind, tokens[3].kind);
    check(
        r"let o={\u0069f:1,cl\u0061ss:2,in:3,typeof:4};o.if+o.\u{63}lass+o.\u0069n+o.typeof===10",
    );
    for src in [
        r"\u0069f(true){}",
        r"let r\u0065turn=1;",
        r"let cl\u0061ss = 0",
        r"\u0074rue",
        r"let \u{63}onst=1;",
        r"cl\u0061ss C{}",
    ] {
        assert_eq!(
            parse_script(src).unwrap_err().kind,
            JsErrorKind::Syntax,
            "{src}"
        );
    }
}

#[test]
fn private_names_and_continuations_decode_without_normalization() {
    check(r"class C { #\u03c0=9; value(){return this.#π;} } let o = new C(); o.value()===9");
    check(
        r"let x\u0301=4; let x\u200c\u200d=5; let a\u0031=6; let é=7; let e\u0301=8; x́+x\u{200c}\u{200d}+a1+é+é===30",
    );
}

#[test]
fn malformed_scalars_positions_and_numeric_suffixes_fail() {
    for src in [
        r"\u00",
        r"\u00zz",
        r"\u{}",
        r"\u{11ffff}",
        r"\u{61",
        r"\uD800",
        r"\uD801\uDC00",
        r"\x61",
        r"abc\x31",
        r"\u0030a",
        r"\u{301}",
        r"\u200c",
        r"\u200d",
        r"\u{1f600}",
        r"a\u{20}",
        r"a\u002d",
        r"a\u002e",
        r"a\u0000",
        r"#\u0030",
        r"1\u0061",
        r"1n\u0061",
        "1π",
        "0x1字",
        "π🎉",
    ] {
        assert_eq!(
            tokenize(src).unwrap_err().kind,
            JsErrorKind::Syntax,
            "{src}"
        );
    }
    let err = tokenize(r"πx\u0020y").unwrap_err();
    assert_eq!(err.offset, 3);
}
