# Data model
A turn owns an excerpt window, stable IDs, seen set, search history, tool observations and review gaps.
Reset replaces the window while preserving repetition detection. Terminal reason codes and timing are
safe to log without source text. A verified partial answer carries a persisted partial flag and citations.
Existing not_found, error and refused_budget remain distinct. Never promote an uncited partial draft.
