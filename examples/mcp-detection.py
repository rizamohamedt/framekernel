"""Run and retrieve object detection through Framekernel's stdio MCP server."""
import json
import subprocess
import sys
from pathlib import Path

root = Path(__file__).resolve().parent.parent
workspace, video_hash, python = sys.argv[1:]
process = subprocess.Popen([str(root / "target/debug/framekernel"), "--workspace", workspace, "mcp", "serve", "--python", python], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)

def request(id, method, params):
    process.stdin.write(json.dumps({"jsonrpc": "2.0", "id": id, "method": method, "params": params}) + "\n")
    process.stdin.flush()
    response = json.loads(process.stdout.readline())
    if "error" in response:
        raise RuntimeError(response["error"])
    return response["result"]

try:
    request(1, "initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "framekernel-demo", "version": "0.1"}})
    process.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}) + "\n")
    process.stdin.flush()
    result = request(2, "tools/call", {"name": "run_inference", "arguments": {"dataset": "animals", "hash": video_hash, "timestamp": 0.5, "threshold": 0.3}})
    assert not result.get("isError"), result
    run = json.loads(result["content"][0]["text"])
    assert any(d["label"] == "dog" for d in run["detections"]), run
    listed = request(3, "tools/call", {"name": "list_inference", "arguments": {"name": "animals"}})
    runs = json.loads(listed["content"][0]["text"])
    assert any(item["id"] == run["id"] for item in runs)
    found = request(4, "tools/call", {"name": "find_annotations", "arguments": {"dataset": "animals", "label": "dog", "min_score": 0.3}})
    annotations = json.loads(found["content"][0]["text"])
    assert any(item["inference_run_id"] == run["id"] for item in annotations), annotations
    clip = request(5, "tools/call", {"name": "clip_video", "arguments": {"dataset": "animals", "hash": video_hash, "start": 0.25, "end": 1.25}})
    segment = Path(json.loads(clip["content"][0]["text"])["path"])
    assert segment.is_file()
    import time
    def tool(index, name, args):
        reply = request(index, "tools/call", {"name":name,"arguments":args})
        assert not reply.get("isError"), reply
        return json.loads(reply["content"][0]["text"])
    batch = tool(6, "analyze_batch", {"dataset":"animals","interval":1})["id"]
    deadline = time.monotonic() + 120
    while True:
        status = tool(7, "batch_status", {"id":batch})
        if status["state"] in ("complete","failed"):
            break
        assert time.monotonic() < deadline, status
        time.sleep(0.25)
    assert status["state"] == "complete" and status["frames"] == 2, status
    first = tool(8, "batch_results", {"id":batch,"limit":1})[0]
    second = tool(9, "batch_results", {"id":batch,"after":first["run"]})[0]
    def dogs(frame):
        return [o["track_id"] for o in frame["objects"] if o["detection"]["label"]=="dog"]
    assert dogs(first) and dogs(first)==dogs(second)
    print("mcp detection and batch workflows passed")
finally:
    process.terminate()
    process.wait(timeout=5)
