# Decisions
The existing NVIDIA client and BGE/Cohere client both implement Embedder. Dispatch by model ID to keep query and passage encoders paired. Versions of the same passage can coexist in the named index. Avoid a global switch or automatic full-library reindex.
