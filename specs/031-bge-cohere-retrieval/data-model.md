# Data model
ModelSettings.bge_cohere is an explicit boolean for NVIDIA-backed workspaces. Missing means legacy routing. PassageVector.vector contains finite little-endian floats, 1024 for @cf/baai/bge-m3 and 512 for legacy models. The key stays (passage_id, model). Migration copies existing rows unchanged. Startup fills missing vectors in the selected space.
