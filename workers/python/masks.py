"""Write independent instance masks for one RGB frame."""
import io
import json
import sys
import zipfile

import torch
from PIL import Image
from torchvision.models.detection import MaskRCNN_ResNet50_FPN_Weights, maskrcnn_resnet50_fpn

from weights import checked_weights

digest = "bf2d0c1efbc936eeee2bc95a48e80ebc86b891f61b0106485937fc29f9315fc0"


def load_model(threshold):
    weights = MaskRCNN_ResNet50_FPN_Weights.COCO_V1
    model = maskrcnn_resnet50_fpn(weights=None, weights_backbone=None,
                                   box_score_thresh=float(threshold), box_detections_per_img=32)
    state = torch.load(checked_weights(weights.url, digest, 200 << 20), weights_only=True,
                       map_location="cpu")
    model.load_state_dict(state)
    return model.eval(), weights


def main():
    frame, output, threshold = sys.argv[1:]
    model, weights = load_model(threshold)
    with Image.open(frame) as image:
        width, height = image.size
        if width * height > 4096 * 2160:
            raise ValueError("frame exceeds 4K pixel limit")
        # Bound the number of pixels per predicted mask and record its coordinate system.
        image.thumbnail((1280, 1280))
        mask_size = image.size
        tensor = weights.transforms()(image.convert("RGB"))
    with torch.inference_mode():
        prediction = model.eval()([tensor])[0]
    manifest = dict(model="maskrcnn_resnet50_fpn/COCO_V1", sha256=digest, threshold=float(threshold),
                    source_size=[width, height], mask_size=mask_size, instances=[])
    with zipfile.ZipFile(output, "w") as archive:
        for i, (label, score, mask) in enumerate(zip(prediction["labels"], prediction["scores"], prediction["masks"])):
            name = f"mask-{i}.png"
            pixels = (mask[0] >= 0.5).to(torch.uint8).mul(255).numpy()
            data = io.BytesIO()
            Image.fromarray(pixels).save(data, format="PNG")
            archive.writestr(name, data.getvalue())
            manifest["instances"].append(dict(label=weights.meta["categories"][int(label)],
                                              score=float(score), path=name))
        archive.writestr("manifest.json", json.dumps(manifest))


if __name__ == "__main__":
    main()
