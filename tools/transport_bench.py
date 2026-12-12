"""Alternate two native probes against an identical HTTP/1.1 loopback page."""

import argparse
from collections import Counter
import http.server
from pathlib import Path
import statistics
import subprocess
import threading
import time


class Page(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    disable_nagle_algorithm = True

    def log_message(self, *args):
        pass

    def handle(self):
        try:
            super().handle()
        except ConnectionResetError:
            # A probe process can exit with its keep-alive socket still open.
            pass

    def do_GET(self):
        self.server.requests[self.path] += 1
        if self.path == "/":
            mime = "text/html; charset=utf-8"
            body = "<html><head>"
            body += "".join(f'<link rel="stylesheet" href="/s{i}.css">' for i in range(6))
            body += '</head><body><main><h1 id="t">Page</h1>'
            body += "".join(f'<p class="s{i % 6}">Stop {i}</p>' for i in range(80))
            body += "</main>"
            body += "".join(f'<script src="/n{i}.js"></script>' for i in range(6))
            body += "</body></html>"
        elif self.path.endswith(".css"):
            mime = "text/css"
            body = ".s" + self.path[2] + "{color: #002b29; margin:4px}"
        else:
            mime = "application/javascript"
            body = 'document.getElementById("t").textContent += " ' + self.path[2] + '";'
        data = body.encode()
        self.send_response(200)
        self.send_header("Content-Type", mime)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


def sample(binary, server):
    server.requests = Counter()
    url = f"http://127.0.0.1:{server.server_port}/"
    start = time.perf_counter()
    probe = subprocess.run(
        [binary, "--url", url, "--settle-ms", "0", "--width", "1000", "--height", "700"],
        check=True, timeout=30, capture_output=True,
    )
    wall = (time.perf_counter() - start) * 1000
    metrics = {}
    for line in probe.stdout.decode("utf-8", "replace").splitlines():
        if line.startswith("OP_SITE\t") and line.count("\t") >= 2:
            _, key, value = line.split("\t", 2)
            metrics[key] = value
    expected = ["/"] + [f"/s{i}.css" for i in range(6)] + [f"/n{i}.js" for i in range(6)]
    if (server.requests != Counter(expected) or metrics["script_executed"] != "6"
            or metrics["script_failed"] != "0" or metrics["script_skipped"] != "0"):
        raise RuntimeError(f"Incomplete workload for {binary}")
    return int(metrics["load_ms"]), wall, int(metrics["paint_commands"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("control", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--pairs", type=int, default=15)
    args = parser.parse_args()
    if args.pairs < 1:
        parser.error("--pairs must be positive")
    binaries = [args.control.resolve(), args.candidate.resolve()]
    rows = [[], []]
    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), Page) as server:
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            for n in range(args.pairs + 1):
                for i in ((0, 1) if n % 2 == 0 else (1, 0)):
                    measurement = sample(binaries[i], server)
                    if n:
                        rows[i].append(measurement)
        finally:
            server.shutdown()
            thread.join()
    paint = {row[2] for group in rows for row in group}
    if len(paint) != 1 or 0 in paint:
        raise RuntimeError("Paint workloads differ")
    for name, group in zip(("control", "candidate"), rows):
        load, wall, _ = zip(*group)
        print(f"{name} n={len(load)} load_ms={statistics.median(load)} "
              f"wall_ms={statistics.median(wall):.1f} paint={group[0][2]}")


if __name__ == "__main__":
    main()
