"""Exercise real HTML forms against only the bundled loopback PHP demo."""

import argparse
from pathlib import Path
import socket
import subprocess
import time
import urllib.request


ROOT = Path(__file__).resolve().parents[1]
DEMO = ROOT / "examples/php/routes"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--php", default="php", help="Path to the PHP CLI")
    parser.add_argument("--binary", type=Path, default=ROOT / "target/debug/examples/php_forms.exe")
    parser.add_argument("--probe", type=Path, help="Optional native live_site_probe executable")
    parser.add_argument("--bitmap", type=Path, help="Optional BMP path for --probe")
    args = parser.parse_args()
    if args.bitmap and not args.probe:
        parser.error("--bitmap requires --probe")
    subprocess.run([args.php, "-n", "-l", DEMO / "index.php"], check=True, timeout=10)
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    addr = f"127.0.0.1:{port}"
    url = f"http://{addr}/index.php"
    with subprocess.Popen(
        [args.php, "-n", "-S", addr, "-t", DEMO],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
    ) as server:
        try:
            local = urllib.request.build_opener(urllib.request.ProxyHandler({}))
            for _ in range(60):
                if server.poll() is not None:
                    raise RuntimeError("PHP server exited during startup")
                try:
                    with local.open(url, timeout=1) as response:
                        if response.status == 200 and b'<form action="index.php"' in response.read():
                            break
                except OSError:
                    pass
                time.sleep(0.05)
            else:
                raise RuntimeError("PHP demo did not start")
            subprocess.run([args.binary.resolve(), str(port)], check=True, timeout=30)
            if args.probe:
                command = [args.probe.resolve(), "--url", url, "--settle-ms", "0",
                           "--width", "1000", "--height", "700"]
                if args.bitmap:
                    command.extend(["--bitmap", args.bitmap.resolve()])
                subprocess.run(command, check=True, timeout=30)
        finally:
            if server.poll() is None:
                server.terminate()


if __name__ == "__main__":
    main()
