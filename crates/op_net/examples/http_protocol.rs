//! Fetch a public HTML document twice on the same thread. Print transport
//! observations only. No URLs, response content or headers are recorded.
use std::time::Instant;

fn main() -> Result<(), String> {
    let source = std::env::args().nth(1).ok_or("expected an HTTP(S) URL")?;
    if !source.starts_with("https://") && !source.starts_with("http://") {
        return Err("expected an HTTP(S) URL".into());
    }
    let network = op_net::NetworkContext::default();
    for attempt in 1..=2 {
        let start = Instant::now();
        let response = network.load_document(&source).map_err(|e| e.to_string())?;
        let timing = response.http_timing.ok_or("no HTTP timing")?;
        println!(
            "attempt={attempt} protocol={} headers_ms={} body_ms={} decoded_bytes={}",
            timing.protocol.label(),
            timing
                .headers_received
                .saturating_duration_since(start)
                .as_millis(),
            timing
                .body_finished
                .saturating_duration_since(timing.headers_received)
                .as_millis(),
            response.text.len()
        );
    }
    Ok(())
}
