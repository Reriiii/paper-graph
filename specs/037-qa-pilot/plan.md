# Pilot protocol

Use a Rust build of 2407061 in an ignored directory and a copy of the public
AirQA workspace. Use Playwright CLI on loopback, one paper per new conversation.
Pin Super, BGE embedding and BGE reranking, ten passages and a 150 s browser
deadline. Keep schema, temperature and output limit fixed. Never send labels
to the models. Record timings, usage, actions and public excerpt IDs locally.

Start with a feasibility pair on identical reviewer input. Compare low and
none, varying order. Check reader effort separately. Reject fast paths that
accept unsupported claims. Compare the current excerpt order with a selection
retaining labels, competing rows and context, using the same candidate pool.
Use manually located excerpts as a diagnostic only. Compare unrestricted
and bounded recovery separately where a second recovery is reached.

Allow up to 24 live chat turns for this exploratory run. Stop an arm on
provider failure or exhausted budget. Report missing pairs, including any
that make a causal comparison impossible. Do not run the full benchmark or
change user data. No new dependencies or native exceptions.
