use op_js::{JsErrorKind, JsRuntime, JsValue};

fn check(source: &str) {
    let mut vm = JsRuntime::new();
    assert_eq!(vm.eval_script(source).unwrap(), JsValue::Boolean(true));
}

#[test]
fn shared_storage_offsets_integer_conversion_and_bounds() {
    check(
        r#"
        let b=new ArrayBuffer(12);
        let ints=new Int32Array(b,4,2);
        let bytes=new Uint8Array(ints.buffer);
        ints[0]=-1;
        bytes[7]=0;
        ints[1]=4294967295;
        bytes[0]=257;
        bytes[12]=4;
        bytes[-1]=5;
        bytes[1.5]=6;
        bytes['01']=7;
        bytes[-1]===undefined && bytes[1.5]===undefined && bytes['01']===7 &&
        b.byteLength===12 && b instanceof ArrayBuffer && ArrayBuffer.isView(ints) &&
        !ArrayBuffer.isView(b) && ints instanceof Int32Array && ints.buffer===b &&
        ints.length===2 && ints.byteOffset===4 && ints.byteLength===8 &&
        ints.BYTES_PER_ELEMENT===4 && Uint8Array.BYTES_PER_ELEMENT===1 &&
        ints[0]===16777215 && ints[1]===-1 && bytes[0]===1 && bytes[3]===0 &&
        bytes[4]===255 && bytes[12]===undefined && (11 in bytes) && !(12 in bytes)
    "#,
    );
}

#[test]
fn large_fill_counts_against_the_script_budget() {
    let mut vm = JsRuntime::with_instruction_budget(100);
    assert_eq!(
        vm.eval_script("new Uint8Array(1048576).fill(1);")
            .unwrap_err()
            .kind,
        JsErrorKind::ExecutionLimit
    );
    check(
        "let a=new Int16Array(7); a.fill(4123,1,-1); a.join(',')==='0,4123,4123,4123,4123,4123,0'",
    );
}

#[test]
fn filled_words_spread_and_iterate_as_bytes() {
    check(
        r#"
        let words=new Uint32Array(2).fill(5381);
        words[0]=33*words[0]^65;
        let bytes=new Uint8Array(words.buffer);
        let sum=0;
        for(let v of bytes)sum+=v;
        let parts=[...bytes];
        let add=(a,b,c)=>a+b+c;
        words[0]===177636 && words[1]===5381 && parts.join(',')==='228,181,2,0,5,21,0,0' &&
        add(...bytes)===411 && sum===437
    "#,
    );
}

#[test]
fn subarrays_alias_slices_copy_and_overlapping_sets_snapshot() {
    check(
        r#"
        let a=new Uint16Array([1,2,3,4]);
        let v=a.subarray(1,-1);
        let c=v.slice();
        let b=new Uint16Array(a.buffer.slice(2,6));
        v[0]=5;
        a.set(a.subarray(0,3),1);
        let copy=new Uint8Array(a);
        a.fill(8,1,3);
        a.join(',')==='1,8,8,3' && c.join(',')==='2,3' && b.join(',')==='2,3' &&
        v.buffer===a.buffer && v.byteOffset===2 && v.at(-1)===8 && copy.join(',')==='1,1,5,3'
    "#,
    );
}

#[test]
fn floating_point_clamping_and_array_like_construction() {
    check(
        r#"
        let f=new Float32Array([1.25,-3.5]);
        let d=new Float64Array(f);
        let a=new Uint8ClampedArray([-1,1.5,2.5,5,256]);
        let b=new Int8Array({length:3,0:255,2:129});
        f[0]===1.25 && d[1]===-3.5 && a.join(',')==='0,2,2,5,255' && b.join(',')==='-1,0,-127'
    "#,
    );
}

#[test]
fn invalid_bounds_alignment_and_budgets_are_checked() {
    for (src, kind) in [
        ("new Uint8Array(-1)", JsErrorKind::Type),
        ("new Int16Array(new ArrayBuffer(5))", JsErrorKind::Type),
        ("new Int32Array(new ArrayBuffer(8),2,1)", JsErrorKind::Type),
        ("new Uint8Array(new ArrayBuffer(2),1,2)", JsErrorKind::Type),
        ("new Uint8Array(2).set([1,2],1)", JsErrorKind::Type),
        ("new ArrayBuffer(1048577)", JsErrorKind::ExecutionLimit),
        ("new Uint32Array(1048576)", JsErrorKind::ExecutionLimit),
        ("[...new Uint8Array(4097)]", JsErrorKind::ExecutionLimit),
    ] {
        let mut vm = JsRuntime::new();
        assert_eq!(vm.eval_script(src).unwrap_err().kind, kind, "{src}");
    }
}

#[test]
fn collection_reclaims_buffer_budget_and_retains_views() {
    let mut vm = JsRuntime::new();
    vm.eval_script("let p=new Uint8Array(new ArrayBuffer(1048576),7,8); p[0]=37; for(let i=0;i<7;i++)new ArrayBuffer(1048576);").unwrap();
    assert_eq!(
        vm.eval_script("new ArrayBuffer(1048576)").unwrap_err().kind,
        JsErrorKind::ExecutionLimit
    );
    vm.collect_garbage_with_roots(&[]).unwrap();
    assert_eq!(
        vm.eval_script("new ArrayBuffer(1048576); p[0]").unwrap(),
        JsValue::Number(37.0)
    );
}
