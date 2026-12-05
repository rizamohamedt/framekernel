"""Exercise training, comparison, held-out prediction and split validation."""
import json
import subprocess
import tempfile
from pathlib import Path

repo = Path(__file__).resolve().parents[1]
subprocess.run(["cargo","build","--locked"],cwd=repo,check=True)
python = repo/"workers/python/.venv/bin/python"
with tempfile.TemporaryDirectory() as tmp:
    def fk(*args,check=True):
        result = subprocess.run([repo/"target/debug/framekernel","--workspace",tmp,*args],
                              capture_output=True,text=True)
        if check and result.returncode: raise RuntimeError(result.stderr)
        return result
    def experiment(*args):
        return json.loads(fk("experiment","--python",python,*args).stdout)
    fk("init")
    for split,size in [("training",96),("validation",128)]:
        fk("dataset","create",split)
        for label,color in [("warm","red"),("cool","blue")]:
            path=Path(tmp)/f"{split}-{label}.mp4"
            subprocess.run(["ffmpeg","-v","error","-f","lavfi","-i",f"color={color}:s={size}x{size}:d=1","-c:v","mpeg4",path],check=True)
            fk("dataset","import",split,path)
            video=next(v for v in json.loads(fk("dataset","query",split).stdout) if v["source_name"]==path.name)
            fk("curate","section",split,video["hash"],label,"0","1")
    a,b=[experiment("train","training","validation","--epochs","30","--seed",str(seed)) for seed in (42,43)]
    report=experiment("compare",a["experiment"],b["experiment"])
    predicted=experiment("predict",a["experiment"],video["hash"],"0.5")
    assert report["accuracy"]["left"] == 1 and predicted["label"]=="cool", (report,predicted)
    seg=experiment("segment",a["experiment"],"validation",video["hash"],"--interval","0.5")
    assert seg["windows"]==2 and len(seg["sections"])==1 and seg["sections"][0]["label"]=="cool", seg
    artifact=json.loads(fk("curate","clip",str(seg["sections"][0]["id"])).stdout)
    assert Path(artifact["path"]).is_file()
    bad=fk("experiment","--python",python,"train","training","training",check=False)
    assert bad.returncode and "share source videos" in bad.stderr
    print(json.dumps(dict(comparison=report,prediction=predicted)))
