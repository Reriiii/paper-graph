//! Provider availability, local configuration, and cost estimates.
use crate::api::settings::{check_models, get_settings, update_settings, usage_summary};
use domain::{
    dto::{SettingsView, UsageSummary},
    settings::GraphSettings,
};
use leptos::prelude::*;

#[component]
pub(crate) fn SettingsPage() -> impl IntoView {
    view! {<section class="settings-page"><h1>"Settings & Usage"</h1><SettingsContent/></section>}
}

#[component]
fn SettingsContent() -> impl IntoView {
    #[cfg(feature = "ssr")]
    if use_context::<crate::server::AppState>().is_none() {
        return ().into_any();
    }
    let settings = Resource::new_blocking(|| (), |()| get_settings());
    let month = RwSignal::new(String::new());
    let usage = Resource::new_blocking(move || month.get(), usage_summary);
    view!{
        <div class="settings-grid">
            <Suspense>{move ||settings.get().map(|result|match result{
                Ok(initial)=>view!{<SettingsForm initial saved=Callback::new(move |()|usage.refetch())/>}.into_any(),
                Err(e)=>view!{<p role="alert">{e.to_string()}</p>}.into_any()
            })}</Suspense>
            <section class="usage">
                <h2>"Estimated usage"</h2>
                <label>"Month (UTC)"<input type="month" on:change=move |ev|month.set(event_target_value(&ev))/></label>
                <p>{move ||month.with(|m|if m.is_empty(){"Showing the current month.".to_owned()}else{format!("Showing {m}.")})}</p>
                <Suspense>{move ||usage.get().map(|result|match result{
                    Ok(data)=>view!{<Usage data/>}.into_any(),
                    Err(e)=>view!{<p role="alert">{e.to_string()}</p>}.into_any()
                })}</Suspense>
            </section>
        </div>
    }.into_any()
}

fn availability(ok: bool) -> &'static str {
    if ok { "available" } else { "unavailable" }
}

#[component]
fn SettingsForm(initial: SettingsView, saved: Callback<()>) -> impl IntoView {
    let nvidia = initial.models.is_nvidia();
    let bge = initial.models.uses_bge();
    let has_key = if nvidia {
        initial.nvidia_key_configured
    } else {
        initial.openai_key_configured
    };
    let local_port = initial
        .models
        .is_local()
        .then_some(initial.models.local_port);
    let local_alias = initial.models.local_model.clone();
    let local_embedding = initial.models.local_vector_model().map(str::to_owned);
    let answer = RwSignal::new(initial.models.answer_model);
    let utility = RwSignal::new(initial.models.utility_model);
    let limit = RwSignal::new(initial.budget.monthly_limit_usd.to_string());
    let neighbors = RwSignal::new(initial.graph.similar_top_k.to_string());
    let threshold = RwSignal::new(initial.graph.default_similarity_threshold.to_string());
    let assisted_chat = initial.graph.assisted_chat;
    let check = Action::new(|_: &()| async { check_models().await });
    let save = Action::new(move |_: &()| async move {
        let graph = GraphSettings {
            similar_top_k: neighbors
                .get_untracked()
                .parse()
                .map_err(|_| "Enter a whole number of neighbors.")?,
            default_similarity_threshold: threshold
                .get_untracked()
                .parse()
                .map_err(|_| "Enter a threshold from 0 to 1.")?,
            assisted_chat,
        };
        let budget = limit
            .get_untracked()
            .parse()
            .map_err(|_| "Enter the monthly limit in USD.")?;
        update_settings(
            Some(answer.get_untracked()),
            Some(utility.get_untracked()),
            Some(budget),
            Some(graph),
            None,
        )
        .await
        .map_err(|e| e.to_string())?;
        check.value().set(None);
        saved.run(());
        Ok::<_, String>("Saved. Restart the server to apply changes to background ingestion.")
    });
    let presence = |set| if set { "configured" } else { "missing" };
    view! {
        <section class="model-settings">
            <h2>"Models and limits"</h2>
            <p>"Switch providers in " <code>"paper-graph.toml"</code> " and restart Paper Graph."</p>
            <p class="providers">
                {local_port.map_or_else(
                    || view! { <span class:available=has_key>{if nvidia{"NVIDIA key "}else{"OpenAI key "}}{presence(has_key)}</span> }.into_any(),
                    |port| view! { <span>"Local llama.cpp on port "{port.to_string()}</span> }.into_any(),
                )}
                <span class:available=initial.openalex_key_configured>"OpenAlex key "{presence(initial.openalex_key_configured)}</span>
            </p>
            {(local_port.is_none() && !has_key).then(|| view! {
                <p id="openai-setup" tabindex="-1">
                    "Set " <code>{if nvidia{"NVIDIA_API_KEY"}else{"OPENAI_API_KEY"}}</code> " in the " <code>".env"</code>
                    " file in the folder where you start Paper Graph, then restart the app."
                </p>
            })}
            {initial.models.free_only.then(||view!{<p>"Free only · Keep NVIDIA, Groq and Google on free plans. Account billing cannot be checked here."</p>})}
            {if bge {
                view!{<p>"Reader and reviewer · "{initial.models.nvidia_model.id()}</p>
                <p>"Cloudflare BGE-M3 (1024 dimensions) · Cohere Rerank v5.0 Pro"</p>
                <p>"Cloudflare receives passages and queries. Cohere receives queries and candidate passages. NVIDIA receives evidence for answers. Retrieval charges are excluded from estimates."</p>}.into_any()
            }else if nvidia {
                view!{<p>"Reader and reviewer · "{initial.models.nvidia_model.id()}</p><p>"Nemotron 3.5 Embed 8B (512 dimensions) · Rerank 8B"</p>
                <p>"NVIDIA receives text for indexing and answering. Configure prices in paper-graph.toml for spending estimates."</p>}.into_any()
            }else if local_port.is_some() {
                let retrieval = local_embedding.map_or_else(
                    || "Keyword retrieval".to_owned(),
                    |model| format!("Hybrid retrieval · {model}"),
                );
                view! { <p>"Model "{local_alias}" · "{retrieval}</p> }.into_any()
            } else {
                view! { <p>"Embedding model "{initial.models.embedding_model}" ("{initial.models.embedding_dimensions}" dimensions)"</p> }.into_any()
            }}
            <button disabled=move ||check.pending().get() on:click=move |_|{check.dispatch(());}>"Check saved models"</button>
            <p role="status">{move ||check.value().get().map(|result|match result{
                Ok(m)=>m.message.unwrap_or_else(||format!("Answer {} · Utility {} · Embeddings {}",availability(m.answer_model_ok),availability(m.utility_model_ok),availability(m.embedding_model_ok))),
                Err(e)=>e.to_string()
            })}</p>
            <form on:submit=move |ev|{ev.prevent_default();save.dispatch(());}>
                {(local_port.is_none() && !nvidia).then(|| view! {
                    <label>"Answer model"<input required prop:value=move ||answer.get() on:input=move |ev|answer.set(event_target_value(&ev))/></label>
                    <label>"Utility model"<input required prop:value=move ||utility.get() on:input=move |ev|utility.set(event_target_value(&ev))/></label>
                    <p>"Set prices for new models in paper-graph.toml and restart before selecting them here."</p>
                })}
                {local_port.is_none().then(|| view! {
                    <label>"Monthly limit in USD (0 for unlimited)"<input required type="number" min=0 step="any" prop:value=move ||limit.get() on:input=move |ev|limit.set(event_target_value(&ev))/></label>
                })}
                <label>"Similar neighbors per paper"<input required type="number" min=1 step=1 prop:value=move ||neighbors.get() on:input=move |ev|neighbors.set(event_target_value(&ev))/></label>
                <label>"Similarity threshold for new topics"<input required type="number" min=0 max=1 step="any" prop:value=move ||threshold.get() on:input=move |ev|threshold.set(event_target_value(&ev))/></label>
                <button type="submit" disabled=move ||save.pending().get()>"Save settings"</button>
                <p role="status">{move ||save.value().get().map(|value|match value{Ok(message)=>message.to_owned(),Err(e)=>e})}</p>
            </form>
        </section>
    }
}

#[component]
fn Usage(data: UsageSummary) -> impl IntoView {
    let remaining = data.remaining_usd.map_or_else(
        || "Unlimited budget".to_owned(),
        |r| format!("${r:.4} remaining of ${:.4}", data.limit_usd),
    );
    let row = |label: String, input: u64, output: u64, cost: f64| {
        view! {
            <tr><th scope="row">{label}</th><td>{input}</td><td>{output}</td><td>{format!("${cost:.5}")}</td></tr>
        }
    };
    let topics = data
        .by_topic
        .into_iter()
        .map(|v| {
            row(
                v.topic_name
                    .map_or_else(|| "Unassigned".into(), |n| n.to_string()),
                v.input_tokens,
                v.output_tokens,
                v.total_usd,
            )
        })
        .collect_view();
    let operations = data
        .by_operation
        .into_iter()
        .map(|v| {
            row(
                v.operation.as_str().replace('_', " "),
                v.input_tokens,
                v.output_tokens,
                v.total_usd,
            )
        })
        .collect_view();
    view! {
        <p class="spending"><strong>{format!("${:.5} spent",data.total_usd)}</strong><br/>{remaining}</p>
        {data.remaining_usd.filter(|_| data.limit_usd > 0.).map(|_| view! {
            <meter min="0" max=data.limit_usd value=data.total_usd.min(data.limit_usd)
                aria-label="Monthly spending" aria-valuetext=format!("${:.5} spent of ${:.4}",data.total_usd,data.limit_usd)/>
        })}
        <table><thead><tr><th>"Topic"</th><th>"Input tokens"</th><th>"Output tokens"</th><th>"Cost"</th></tr></thead><tbody>{topics}</tbody></table>
        <table><thead><tr><th>"Operation"</th><th>"Input tokens"</th><th>"Output tokens"</th><th>"Cost"</th></tr></thead><tbody>{operations}</tbody></table>
    }
}
