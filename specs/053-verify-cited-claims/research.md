# Decision
The first boolean-only review let four unsupported candidates through on a local Qwen3 8B trial. Use the typed generation mechanism with ordered evidence checks instead. This caught a swapped marker even when the reviewer approved the answer.

In 676e1ee, a correct S1 was enough for prose about soil moisture to pass against a wind equipment passage. The marker parser and current_citation correctly protected source identity. The support check belongs after filtering draft claims. Word overlap alone cannot distinguish a reversed relation or allow translations reliably. Keep structural checks and verify the candidate as a whole. Test unsupported answers, absent verdicts and reviewer input independently.
