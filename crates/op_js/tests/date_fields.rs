use op_js::{JsRuntime, JsValue};

fn check(source: &str) {
    let mut vm = JsRuntime::new();
    assert_eq!(vm.eval_script(source).unwrap(), JsValue::Boolean(true));
}

#[test]
fn clock_setters_normalize_overflow_and_preserve_omitted_fields() {
    check(
        r#"
        let d=new Date(12345);
        d.setSeconds(61)===61345 && d.setUTCSeconds(-1,-1)===58999 &&
        d.setMinutes(2)===178999 && d.setUTCMinutes(0,0,1.8)===1 &&
        d.setUTCHours(-1,59,59,999)===-1 && d.getSeconds()===59 &&
        d.getMinutes()===59 && d.getHours()===23 && d.getTimezoneOffset()===0 &&
        d.getDay()===3 && d.getUTCDay()===3 && d.getFullYear()===1969 &&
        d.getMonth()===11 && d.getDate()===31
        "#,
    );
}

#[test]
fn date_fields_handle_leap_days_invalid_dates_and_actual_years() {
    check(
        r#"
        let d=new Date(0);
        d.setUTCFullYear(2024,1,29);
        d.setMonth(1,29);
        d.setUTCDate(d.getUTCDate()+1);
        let iso=d.toISOString();
        let bad=d.setSeconds(0,undefined);
        let stillBad=d.setDate(1);
        d.setFullYear(99);
        iso==='2024-03-01T00:00:00.000Z' && bad!==bad && stillBad!==stillBad &&
        d.getUTCFullYear()===99 && d.setTime(-1.5)===-1 && d.setMilliseconds(10000001)===9999001
        "#,
    );
}

#[test]
fn missing_fields_and_timeclip_boundaries() {
    check(
        r#"
        let d=new Date(8640000000000000);
        let bad=d.setMilliseconds(1);
        let offset=d.getTimezoneOffset();
        d.setTime(0);
        let missing=d.setUTCMinutes();
        bad!==bad && offset!==offset && missing!==missing && d.setTime(123)===123 &&
        d.setSeconds.length===2 && d.setUTCHours.length===4
        "#,
    );
}
