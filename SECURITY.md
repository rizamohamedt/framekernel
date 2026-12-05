# Security

Report vulnerabilities privately through GitHub's security advisory flow.

Framekernel currently runs locally with the permissions of its user. Video inputs are passed as path arguments to FFmpeg and ffprobe without shell evaluation. FFmpeg processes untrusted media, so run it under an OS account with access only to the intended workspace. The CLI has no remote listener or code execution feature.

Do not use this release as a multi-user service. It has no authentication, worker isolation, or resource quotas. Dataset import recursively scans local directories and stores content in `.framekernel/objects`; avoid importing sensitive files into a workspace you plan to share.
