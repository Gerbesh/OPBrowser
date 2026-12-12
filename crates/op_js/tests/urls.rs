use op_js::{JsErrorKind, JsRuntime, JsValue};

fn check(source: &str) {
    let mut vm = JsRuntime::new();
    assert_eq!(vm.eval_script(source).unwrap(), JsValue::Boolean(true));
}

#[test]
fn url_resolves_paths_and_preserves_or_replaces_components() {
    check(
        r#"
        let u = new URL('../path/./c?q=x y#frag','https://User:pass@EXAMPLE.test:443/a/b/index');
        u instanceof URL && u.toJSON()===u.href && String(u)===u.href &&
        u.href==='https://User:pass@example.test/a/path/c?q=x%20y#frag' &&
        u.origin==='https://example.test' && u.host===u.hostname && u.port==='' &&
        u.username==='User' && u.password==='pass' && u.pathname==='/a/path/c' &&
        u.search==='?q=x%20y' && u.hash==='#frag' &&
        new URL('#new',u).search===u.search && new URL('',u).hash==='' &&
        new URL('?n',u).pathname===u.pathname && new URL('?n',u).hash==='' &&
        new URL('%2e%2e/../../root',u).pathname==='/root' &&
        new URL('//OTHER.test:8080',u).href==='https://other.test:8080/'
        "#,
    );
}

#[test]
fn script_urls_work_with_synthetic_bases_and_plain_property_enumeration() {
    check(
        r#"
        let a = new URL('assets/chunk.js?v=3', 'x:/');
        let copy = {};
        for (let key in a) { copy[key]=a[key]; }
        a.protocol==='x:' && a.origin==='null' && copy.pathname==='/assets/chunk.js' &&
        copy.search==='?v=3' && URL.prototype.toString.call(a)==='x:/assets/chunk.js?v=3' &&
        URL.parse('file.js',a).href==='x:/assets/file.js' &&
        URL.canParse('../file.js',a) && !URL.canParse('file.js') &&
        URL.parse('https://bad host')===null && URL.parse('http://a:70000')===null
        "#,
    );
}

#[test]
fn url_setters_and_live_search_params_share_one_record() {
    check(
        r#"
        let u = new URL('http://a.test/p?old#b');
        const p = u.searchParams;
        u.protocol='https:';
        u.host='B.test:8123';
        u.port='443';
        u.pathname='test/../folder/name?';
        u.hash='a b';
        u.search='?foo=1&foo=2';
        p.set('foo','a b');
        let first = u.href;
        u.href='https://c.test/?a=1';
        p.append('a','2');
        let second = u.href;
        p.delete('a');
        first==='https://b.test/folder/name%3F?foo=a+b#a%20b' &&
        second==='https://c.test/?a=1&a=2' && p===u.searchParams &&
        p instanceof URLSearchParams && p.size===0 && u.href==='https://c.test/'
        "#,
    );
}

#[test]
fn form_encoding_duplicate_keys_stable_sort_and_iteration() {
    check(
        r#"
        let p=new URLSearchParams('?tag=1&name=Emma+Jones&tag=2&flag&x=%D1%8F');
        let before=p.size===5 && p.has('tag','2') && !p.has('tag','3') &&
            p.get('missing')===null && p.get('tag')==='1' && p.get('name')==='Emma Jones' &&
            p.getAll('tag').join(',')==='1,2' && p.get('flag')==='' && p.get('x')==='я';
        p.delete('tag','1');
        p.append('tag','3');
        p.set('flag',' ~+');
        p.sort();
        let fromEach='',fromLoop='';
        p.forEach((value,key,params)=>{ if (p===params) fromEach+=key+value; });
        for (let [key,value] of p) {fromLoop+=key+value;}
        before && String(p)==='flag=+%7E%2B&name=Emma+Jones&tag=2&tag=3&x=%D1%8F' &&
        fromEach===fromLoop && fromLoop==='flag ~+nameEmma Jonestag2tag3xя'
        "#,
    );
}

#[test]
fn records_pairs_copies_and_interpolation() {
    check(
        r#"
        let a = new URLSearchParams({q:'web docs',page:2});
        let b = new URLSearchParams([['a','b'],['a','c']]);
        let c = new URLSearchParams(b);
        c.set('a','d');
        `?${a}`==='?q=web+docs&page=2' && `${new URL('https://a.test')}`==='https://a.test/' &&
        b.toString()==='a=b&a=c' && c.toString()==='a=d'
        "#,
    );
}

#[test]
fn query_reference_keeps_owner_alive_during_collection() {
    let mut vm = JsRuntime::new();
    vm.eval_script("let p = new URL('https://a.test/?x=1').searchParams;")
        .unwrap();
    vm.collect_garbage_with_roots(&[]).unwrap();
    assert_eq!(
        vm.eval_script("p.append('y','2'); p.toString()").unwrap(),
        JsValue::String("x=1&y=2".into())
    );
}

#[test]
fn invalid_urls_and_wrong_receivers_fail_with_type_errors() {
    for src in [
        "new URL()",
        "URL('https://example.test/')",
        "new URL('/path')",
        "new URL('https://a.test','bad')",
        "new URLSearchParams([['a']])",
        "URLSearchParams.prototype.append.call({},'a','b')",
        "URL.prototype.toString.call({href:'x'})",
    ] {
        let mut vm = JsRuntime::new();
        assert_eq!(
            vm.eval_script(src).unwrap_err().kind,
            JsErrorKind::Type,
            "{src}"
        );
    }
}
