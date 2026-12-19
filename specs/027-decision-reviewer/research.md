# Hosted scoring
[NVIDIA model card](https://build.nvidia.com/nvidia/nemotron-3.5-decision-8b/modelcard)
documents the hosted systemone route, named noul questions and uncalibrated probabilities.
A synthetic request to the hosted endpoint returned HTTP 200 and two probabilities on
2026-12-19. We use the default accuracy layout. A chat adapter would lose the native
probabilities. Leave tool planning with Super because arguments need free text.
