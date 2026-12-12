use super::*;

fn make_frame_due(vm: &mut JsRuntime) {
    // Exercise the real host checkpoint without relying on wall-clock sleeps.
    let now = Instant::now();
    for timer in &mut vm.timers {
        if timer.kind == TimerKind::AnimationFrame {
            timer.due = now;
        }
    }
}

#[test]
fn frame_callbacks_share_timestamp_and_defer_nested_requests() {
    let mut vm = JsRuntime::new();
    vm.install_dom_snapshot([]).unwrap();
    vm.eval_script(r#"
        var trace='', stamp, seen=0;
        var schedule=window.requestAnimationFrame;
        window.requestAnimationFrame=function(f){seen++;return schedule(f);};
        (function(local){
            requestAnimationFrame(function(t){
                if(typeof t==='number' && t>=0 && t<=performance.now() && this===window) trace+=local;
                stamp=t;
                cancelAnimationFrame(drop);
                requestAnimationFrame(function(){trace+='C';});
                queueMicrotask(function(){trace+='M';});
            });
        })('A');
        var keep=requestAnimationFrame(function(t){if(stamp===t) trace+='B';});
        var drop=requestAnimationFrame(function(){trace+='X';});
        clearTimeout(keep);
    "#).unwrap();
    assert_eq!(vm.global("trace"), Some(&JsValue::String(String::new())));
    assert!(vm.next_timer_wait().is_some());
    vm.collect_garbage_with_roots(&[]).unwrap();
    make_frame_due(&mut vm);
    assert_eq!(
        vm.run_due_timers(16),
        TimerReport {
            fired: 2,
            failed: 0
        }
    );
    assert_eq!(vm.global("trace"), Some(&JsValue::String("AMB".into())));
    assert_eq!(vm.global("seen"), Some(&JsValue::Number(4.0)));
    make_frame_due(&mut vm);
    assert_eq!(
        vm.run_due_timers(16),
        TimerReport {
            fired: 1,
            failed: 0
        }
    );
    assert_eq!(vm.global("trace"), Some(&JsValue::String("AMBC".into())));
    assert!(vm.next_timer_wait().is_none());
}

#[test]
fn frames_share_timer_limits_but_keep_cancelation_separate() {
    let mut vm = JsRuntime::new();
    vm.install_dom_snapshot([]).unwrap();
    vm.eval_script(
        r#"
        var ran=0;
        function callback(){ran++;}
        var timeout=setTimeout(callback,0);
        cancelAnimationFrame(timeout);
    "#,
    )
    .unwrap();
    for _ in 1..MAX_PENDING_TIMERS {
        vm.eval_script("requestAnimationFrame(callback)").unwrap();
    }
    assert_eq!(
        vm.eval_script("requestAnimationFrame(callback)")
            .unwrap_err()
            .kind,
        JsErrorKind::ExecutionLimit
    );
    assert_eq!(
        vm.run_due_timers(1),
        TimerReport {
            fired: 1,
            failed: 0
        }
    );
    assert_eq!(vm.global("ran"), Some(&JsValue::Number(1.0)));
    assert_eq!(vm.timers.len(), MAX_PENDING_TIMERS - 1);
    for source in [
        "requestAnimationFrame(null)",
        "new requestAnimationFrame(callback)",
        "new cancelAnimationFrame(0)",
    ] {
        assert_eq!(
            vm.eval_script(source).unwrap_err().kind,
            JsErrorKind::Type,
            "{source}"
        );
    }
}

#[test]
fn mouse_event_has_real_event_prototype_and_dispatches_untrusted() {
    let mut vm = JsRuntime::new();
    vm.install_dom_snapshot([]).unwrap();
    vm.eval_script(
        r#"
        var t=new EventTarget(), other=new EventTarget(), received=false;
        var ev=new MouseEvent('click',{
            bubbles:true, cancelable:true, composed:true, button:1, buttons:4,
            screenX:-3, screenY:99, clientX:5.9, clientY:10, ctrlKey:1, shiftKey:true,
            relatedTarget:other, view:window, detail:2
        });
        t.addEventListener('click',function(e){
            received=e===ev && e.target===t && e.currentTarget===t && e.type==='click' &&
                e instanceof MouseEvent && e instanceof Event && !(e instanceof CustomEvent) &&
                !e.isTrusted && e.bubbles && e.cancelable && e.composed &&
                e.button===1 && e.buttons===4 && e.detail===2 && e.view===window &&
                e.screenX===-3 && e.screenY===99 && e.clientX===5 && e.x===5 &&
                e.clientY===10 && e.y===10 && e.ctrlKey && e.shiftKey && !e.altKey &&
                !e.metaKey && e.relatedTarget===other;
            e.preventDefault();
        });
        var canceled=!t.dispatchEvent(ev) && ev.defaultPrevented;
    "#,
    )
    .unwrap();
    assert_eq!(vm.global("received"), Some(&JsValue::Boolean(true)));
    assert_eq!(vm.global("canceled"), Some(&JsValue::Boolean(true)));
    assert_eq!(
        vm.eval_script(
            r#"
        var d=new MouseEvent('move');
        d.constructor===MouseEvent && d.buttons===0 && d.clientX===0 &&
        d.relatedTarget===null && d.view===null && d.detail===0 && !d.ctrlKey &&
        !Object.getOwnPropertyDescriptor(d,'clientX').writable
    "#
        )
        .unwrap(),
        JsValue::Boolean(true)
    );
    for source in [
        "MouseEvent('x')",
        "new MouseEvent()",
        "new MouseEvent('x',1)",
    ] {
        assert_eq!(
            vm.eval_script(source).unwrap_err().kind,
            JsErrorKind::Type,
            "{source}"
        );
    }
}

#[test]
fn apply_forwards_this_arguments_and_exceptions_through_normal_calls() {
    let mut vm = JsRuntime::new();
    for source in [
        "function add(x,y){return this.n+x+y;} add.apply.length===2 && add.apply({n:3},[4,5])===12",
        "var bound=add.bind({n:1},2); bound.apply({n:8},[3])===6",
        "var a=[1]; a.push.apply(a,[2,,4])===4 && 2 in a && a[2]===undefined && a[3]===4",
        "a.push.apply(a,null)===4 && a.push.apply(a,undefined)===4 && a.push.apply(a)===4",
        "a.push.apply(a,{length:-1})===4 && a.push.apply(a,{})===4",
        "var like={length:'2.9'}; like[0]=4; like[1]=5; add.apply({n:3},like)===12",
        "var marker={}, caught=false; function fail(){throw marker;}\n\
            try {fail.apply(null,[]);} catch(e){caught=e===marker;} caught",
        "var calls=0, seq={}; Object.defineProperty(seq,'length',{get:function(){calls++;return 1;}});\n\
            Object.defineProperty(seq,'0',{get:function(){calls++;return 77;}});\n\
            a.push.apply(a,seq)===5 && calls===2 && a[4]===77",
    ] {
        assert_eq!(
            vm.eval_script(source).unwrap(),
            JsValue::Boolean(true),
            "{source}"
        );
    }
    for source in [
        "add.apply(null,'abc')",
        "add.apply.call({},null,seq)",
        "new add.apply()",
    ] {
        assert_eq!(
            vm.eval_script(source).unwrap_err().kind,
            JsErrorKind::Type,
            "{source}"
        );
    }
    assert_eq!(vm.global("calls"), Some(&JsValue::Number(2.0)));
}

#[test]
fn apply_limits_array_like_arguments_before_reading_any_slot() {
    let mut vm = JsRuntime::new();
    vm.eval_script(
        r#"
        var touched=false, source={length:4097};
        Object.defineProperty(source,'0',{get:function(){touched=true;}});
        function f(){touched=true;}
    "#,
    )
    .unwrap();
    for source in [
        "f.apply(null,source)",
        "f.apply(null,{length:Infinity})",
        "f.bind(null,1).apply(null,{length:4096})",
    ] {
        assert_eq!(
            vm.eval_script(source).unwrap_err().kind,
            JsErrorKind::ExecutionLimit,
            "{source}"
        );
    }
    assert_eq!(vm.global("touched"), Some(&JsValue::Boolean(false)));
}

#[test]
fn splice_mutates_in_place_and_returns_sparse_deleted_slots() {
    let mut vm = JsRuntime::new();
    for source in [
        "Array.prototype.splice.length===2",
        "var obj={}; var a=[1,,obj,3,,5]; var same=a; var r=a.splice(-5,2,'x');\n\
            same===a && r.length===2 && !(0 in r) && r[1]===obj && a.length===5 &&\n\
            a[0]===1 && a[1]==='x' && a[2]===3 && !(3 in a) && a[4]===5 && !(5 in a)",
        "var removed=a.splice(1,1,'p',obj,'q'); removed.length===1 && removed[0]==='x' &&\n\
            a.length===7 && a[1]==='p' && a[2]===obj && a[3]==='q' && a[4]===3 && !(5 in a) && a[6]===5",
        "a.splice().length===0 && a.length===7",
        "a.splice(2,undefined).length===0 && a.length===7",
        "a.splice(2.9).length===5 && a.length===2 && !(2 in a) && !(6 in a)",
        "a.splice(Infinity,-1,9).length===0 && a[2]===9",
        "a.splice(-99,Infinity,7).length===3 && a.length===1 && a[0]===7",
        "var b=[0,,2]; Array.prototype[1]=8; b.splice(0,1)[0]===0 && b[0]===8 && b[1]===2",
    ] {
        assert_eq!(
            vm.eval_script(source).unwrap(),
            JsValue::Boolean(true),
            "{source}"
        );
    }
}

#[test]
fn splice_checks_capacity_before_mutation_and_obeys_slot_attributes() {
    let mut vm = JsRuntime::new();
    vm.eval_script("var a=[1]; a.length=4096; a[4095]=2")
        .unwrap();
    assert_eq!(
        vm.eval_script("a.splice(0,0,9)").unwrap_err().kind,
        JsErrorKind::ExecutionLimit
    );
    assert_eq!(
        vm.eval_script("a.length===4096 && a[0]===1 && a[4095]===2")
            .unwrap(),
        JsValue::Boolean(true)
    );
    for source in [
        "new Array.prototype.splice()",
        "Array.prototype.splice.call(null,0)",
        "a.splice(0,Symbol())",
        "var b=[1]; Object.defineProperty(b,'0',{writable:false}); b.splice(0,1,2)",
        "var c=[1]; Object.defineProperty(c,'0',{configurable:false}); c.splice(0,1)",
    ] {
        assert_eq!(
            vm.eval_script(source).unwrap_err().kind,
            JsErrorKind::Type,
            "{source}"
        );
    }
}

#[test]
fn array_index_of_and_slice_keep_sparse_slots_and_relative_offsets() {
    let mut vm = JsRuntime::new();
    for source in [
        "[,,undefined].indexOf(undefined)===2 && [,].includes(undefined)",
        "[NaN].indexOf(NaN)===-1 && [NaN].includes(NaN)",
        "var obj={}; [obj,{},obj].indexOf(obj,-2)===2 && [obj].indexOf({})===-1",
        "[1,2].indexOf(1,-0.5)===0 && [1,2].includes(1,-0)",
        "[1].indexOf(1,Infinity)===-1 && [1].indexOf(1,-Infinity)===0",
        "[1].indexOf(1,NaN)===0 && [1].indexOf(1,2)===-1",
        "var a=[1,,obj,3]; var b=a.slice(-3,-1); b.length===2 && !(0 in b) && b[1]===obj",
        "var c=a.slice(); c[0]=9; a[0]===1 && c.length===4 && !(1 in c)",
        "a.slice(3,1).length===0 && a.slice(-20,undefined).length===4",
        "Array.prototype.indexOf.length===1 && Array.prototype.slice.length===2",
        "Array.prototype[1]=7; a.indexOf(7)===1 && a.slice(1,2)[0]===7",
    ] {
        assert_eq!(
            vm.eval_script(source).unwrap(),
            JsValue::Boolean(true),
            "{source}"
        );
    }
    for source in [
        "new Array.prototype.indexOf(1)",
        "new Array.prototype.slice()",
        "[1].slice(Symbol())",
    ] {
        assert_eq!(
            vm.eval_script(source).unwrap_err().kind,
            JsErrorKind::Type,
            "{source}"
        );
    }
}
