# Security

Report vulnerabilities privately through GitHub's security advisory flow.

Framekernel currently runs locally with the permissions of its user. Video inputs are passed as path arguments to FFmpeg and ffprobe without shell evaluation. FFmpeg processes untrusted media, so run it under an OS account with access only to the intended workspace. FFmpeg and ffprobe calls have a 60 second wall time limit and bounded captured output. Single-frame detection has a 180 second limit, instance segmentation 300 seconds, mask tracking 600 seconds and classifier experiments 1,800 seconds. These limits do not constrain memory, disk writes, or child processes spawned by a dependency. The CLI has no remote listener. The optional inference command runs a fixed Python worker on the host, with no sandbox. Model weights are fetched from a fixed PyTorch URL and checked against a pinned SHA-256 digest before restricted weight loading.

Do not use this release as a multi-user service. It has no authentication, worker isolation, or resource quotas. The stdio MCP server inherits the invoking user's filesystem permissions; only connect it to trusted local clients. Dataset import recursively scans local directories and stores content in `.framekernel/objects`; avoid importing sensitive files into a workspace you plan to share.

Remote imports run curl or rclone as the invoking user. An rclone remote uses locally configured account credentials. Dataset snapshots contain copies of the selected videos and annotations. Review their contents before sharing.

Frame recipes require a trusted local Docker daemon. The CLI extracts the frame on the host and mounts a temporary directory containing only the frame and recipe into a resource-limited container. The stdio server does not expose arbitrary recipe execution.
