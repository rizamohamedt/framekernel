"""Exercise stdio negotiation, discovery, and dataset tools against a local fixture."""
import json
import subprocess
import tempfile
from pathlib import Path

root = Path(__file__).resolve().parent.parent
binary = root / "target/debug/framekernel"
subprocess.run(["cargo", "build", "-p", "framekernel"], cwd=root, check=True)
with tempfile.TemporaryDirectory() as tmp:
    workspace = Path(tmp)
    sample = workspace / "sample.mp4"
    subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc2=size=160x120:rate=10:duration=2", "-c:v", "mpeg4", "-y", str(sample)], check=True)
    def cli(*args):
        subprocess.run([str(binary), "--workspace", str(workspace), *args], check=True, stdout=subprocess.DEVNULL)
    cli("init")
    cli("dataset", "create", "demo")
    cli("dataset", "import", "demo", str(sample))
    process = subprocess.Popen([str(binary), "--workspace", str(workspace), "mcp", "serve"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    def request(id, method, params):
        process.stdin.write(json.dumps({"jsonrpc": "2.0", "id": id, "method": method, "params": params}) + "\n")
        process.stdin.flush()
        response = json.loads(process.stdout.readline())
        assert response["id"] == id and "result" in response, response
        return response["result"]
    try:
        init = request(1, "initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "smoke", "version": "0.1"}})
        assert init["serverInfo"]["name"] == "framekernel"
        process.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}) + "\n")
        process.stdin.flush()
        tools = request(2, "tools/list", {})["tools"]
        names = {tool["name"] for tool in tools}
        assert {"list_datasets", "query_dataset", "extract_frame"} <= names
        datasets = request(3, "tools/call", {"name": "list_datasets", "arguments": {}})
        assert json.loads(datasets["content"][0]["text"])[0]["name"] == "demo"
        query = request(4, "tools/call", {"name": "query_dataset", "arguments": {"name": "demo"}})
        video = json.loads(query["content"][0]["text"])[0]
        frame = request(5, "tools/call", {"name": "extract_frame", "arguments": {"dataset": "demo", "hash": video["hash"], "timestamp": 0.5}})
        output = Path(json.loads(frame["content"][0]["text"])["path"])
        assert output.is_file() and output.parent.resolve() == (workspace / ".framekernel/artifacts").resolve()
        clip = request(6, "tools/call", {"name": "clip_video", "arguments": {"dataset": "demo", "hash": video["hash"], "start": 0.25, "end": 1.25}})
        segment = Path(json.loads(clip["content"][0]["text"])["path"])
        assert segment.is_file() and segment.suffix == ".mp4"
        print("mcp smoke test passed")
    finally:
        process.terminate()
        process.wait(timeout=5)
