# PP-OCRv4 device comparison

Compare CPU and CUDA on one Kaggle GPU host before choosing an inference
device. Preserve the current OCR models, PDF selection, detector dimensions,
page references, region coordinates and text. Do not change the app default.

Report fresh worker time, session startup, image OCR with initialized models
and evidence differences. Verify kernel placement for both ONNX graphs.
Reject any CPU fallback posing as GPU acceleration. No generation or embedding
service is needed.
