"""Black-box tests against a temporary kernel. Python 3.9+ standard library."""
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import time
import urllib.error
import urllib.request
from contextlib import ExitStack

ROOT = Path(__file__).resolve().parents[1]
BINARY = "obsidian-bridge"
KERNEL = Path(os.environ["KERNEL_BIN"]).resolve()
APP = Path(os.environ.get("APP_BIN", ROOT / "target" / "release" / BINARY)).resolve()
TENANT = "test_" + os.urandom(6).hex()
TOKEN = os.urandom(32).hex()
STAMP = "2026-01-01T10:00:00Z"
OPENER = urllib.request.build_opener(urllib.request.ProxyHandler({}))
checks = 0


def check(value, label):
    global checks
    if not value:
        raise AssertionError(label)
    checks += 1
    print(f"PASS {checks} {label}", flush=True)


def address():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return f"127.0.0.1:{sock.getsockname()[1]}"


def request(host, path, data=None, tenant=None, expected=200):
    headers = {"Content-Type": "application/json"}
    if tenant:
        headers.update({"X-Tenant-ID": tenant, "X-UMEM-Internal-Token": TOKEN})
    body = None if data is None else json.dumps(data).encode()
    req = urllib.request.Request("http://" + host + path, body, headers)
    try:
        response = OPENER.open(req, timeout=15)
    except urllib.error.HTTPError as error:
        response = error
    with response:
        if response.status != expected:
            raise RuntimeError(f"{path} expected {expected}, received {response.status}")
        return json.load(response)


def wait_for(process, predicate):
    for _ in range(120):
        if process.poll() is not None:
            raise RuntimeError(f"Child exited with code {process.returncode}")
        try:
            if predicate() and process.poll() is None:
                return
        except (urllib.error.URLError, ConnectionError):
            pass
        time.sleep(0.1)
    raise TimeoutError("Test fixture did not become ready")


def stop(process):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(5)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()


def message(identity, text, **options):
    return dict(sessionId="test", timestamp=STAMP, type="user", sourceId=identity,
                content=text, idempotencyKey="key-" + identity, **options)


def verify():
    receipt = kernel("/verify")
    check(receipt["verified"] is True and receipt.get("verifyScope") == "full"
          and receipt["hashMismatches"] == 0, "Full kernel verification")


with ExitStack() as stack:
    root = Path(stack.enter_context(tempfile.TemporaryDirectory()))
    env = {k: os.environ[k] for k in ("PATH", "SystemRoot", "WINDIR") if k in os.environ}
    env.update(HOME=str(root), USERPROFILE=str(root), TMPDIR=str(root), TMP=str(root), TEMP=str(root))

    def launch(binary, **options):
        proc = subprocess.Popen([binary], cwd=root, env={**env, **options},
                                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        stack.callback(stop, proc)
        return proc

    host = address()
    engine = launch(KERNEL, UMEM_BASE_DIR=str(root / "store"), UMEM_HOST="127.0.0.1",
                    UMEM_PORT=host.split(":")[1])

    def kernel(path, data=None, tenant=TENANT):
        return request(host, path, data, tenant)

    wait_for(engine, lambda: kernel("/health").get("status") == "ok")
    kernel("/init", {})
    kernel("/session/start", {"sessionId": "test"})
    vault = root / "vault"
    vault.mkdir()
    note = vault / "Idea.md"
    note.write_text("Version one alpha", encoding="utf-8")
    for folder in ("_bubu", ".git", ".obsidian", ".trash", ".smart-env", ".space"):
        (vault / folder).mkdir()
        (vault / folder / "ignore.md").write_text("excluded", encoding="utf-8")
    (vault / "ignore.txt").write_text("unchanged", encoding="utf-8")

    def start():
        return launch(APP, BRIDGE_VAULT_PATH=str(vault), BRIDGE_TENANT=TENANT,
                      BRIDGE_KERNEL_URL="http://" + host, BRIDGE_KERNEL_TOKEN=TOKEN,
                      BRIDGE_POLL_MS="200", BRIDGE_GARDENER_MIN="1")

    def confirmed():
        state = vault / "_bubu" / ".bridge-state.json"
        return state.exists() and json.loads(state.read_bytes())["files"].get(note.name)

    bridge = start()
    wait_for(bridge, confirmed)
    version = confirmed()
    zone = vault / "_bubu"
    wait_for(bridge, lambda: (zone / "HEALTH.md").exists())
    index = (zone / "INDEX.md").read_text()
    check(note.name in index and str(root) not in index, "Relative index without host paths")
    check((zone / "ignore.md").read_text() == "excluded", "Unowned generated-zone file preserved")
    check(kernel("/stats")["totalMessages"] == 1, "Only one eligible note")
    check(note.read_bytes() == b"Version one alpha", "Original preserved")
    note.write_text("Version two beta", encoding="utf-8")
    wait_for(bridge, lambda: confirmed() != version)
    rows = kernel("/timeline")["messages"]
    check(sorted(r["content"] for r in rows) == ["Version one alpha", "Version two beta"], "Both versions")
    check(len({r["sourceId"] for r in rows}) == 2, "Distinct sources")
    stop(bridge)
    bridge = start()
    (vault / "Second.md").write_text("Last note", encoding="utf-8")
    wait_for(bridge, lambda: kernel("/stats")["totalMessages"] >= 3)
    time.sleep(0.7)
    check(kernel("/stats")["totalMessages"] == 3, "Restart and resume without extra records")
    check((vault / "ignore.txt").read_bytes() == b"unchanged", "Non-Markdown unchanged")
    check(note.read_bytes() == b"Version two beta", "Edited note preserved")
    verify()
