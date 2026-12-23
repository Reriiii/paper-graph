# Portable startup and chat

Use the release build outputs and place the site beside the executable. Respect explicit LEPTOS_SITE_ROOT. Serve on loopback and keep --data-dir. Refuse missing package inputs and existing destinations. Do not distribute .env, databases, downloaded models or arbitrary assets.

Use the existing ask stream and saved conversation contract. Failed replies do not become answers. Reuse the same send path for retry and the current source and model settings. Never send on load or while reconciling an uncertain reply.
