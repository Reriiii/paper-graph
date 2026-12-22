//! Public configuration and monthly usage. Credentials stay on the server.
use super::library::{WireError, json_server};
use domain::{
    dto::{ModelCheck, SettingsView, UsageSummary},
    error::AppError,
    settings::GraphSettings,
};
use leptos::{prelude::server, server_fn::codec::Json};
#[cfg(feature = "ssr")]
use {
    super::library::state,
    domain::settings::Settings,
    std::{io::Write, path::Path, sync::Arc},
    store::usage::{UsageRepo, month_bounds},
    time::{Date, OffsetDateTime},
};

json_server! {
    /// Return public settings and key presence.
    fn get_settings()->SettingsView;
    "get_settings" {
        let app=state()?;
        let s=app.current_settings().await?;
        Ok(SettingsView{models:s.models.clone(),budget:s.budget.clone(),graph:s.graph.clone(),ingest:s.ingest.clone(),
            chat_retrieval:s.chat_retrieval(),cohere_key_configured:app.cohere_key_configured,
            nvidia_key_configured:s.models.is_nvidia() && app.model_key_configured,
            openai_key_configured:!s.models.is_nvidia() && app.model_key_configured,openalex_key_configured:app.openalex_key_configured})
    }
}

#[cfg(feature = "ssr")]
fn write_settings(dir: &Path, s: &Settings) -> Result<(), AppError> {
    let failed = || {
        AppError::validation(
            "settings",
            "Could not update paper-graph.toml. Check file permissions and syntax.",
        )
    };
    let path = dir.join("paper-graph.toml");
    let mut config = match std::fs::read_to_string(&path) {
        Ok(text) => text.parse::<toml::Table>().map_err(|_| failed())?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => toml::Table::new(),
        Err(_) => return Err(failed()),
    };
    for (name, key, value) in [
        (
            "ingest",
            "ocr_disabled",
            toml::Value::Boolean(s.ingest.ocr_disabled),
        ),
        (
            "budget",
            "monthly_limit_usd",
            toml::Value::Float(s.budget.monthly_limit_usd),
        ),
        (
            "models",
            "answer_model",
            toml::Value::String(s.models.answer_model.clone()),
        ),
        (
            "models",
            "utility_model",
            toml::Value::String(s.models.utility_model.clone()),
        ),
        (
            "graph",
            "similar_top_k",
            toml::Value::Integer(s.graph.similar_top_k),
        ),
        (
            "graph",
            "default_similarity_threshold",
            toml::Value::Float(s.graph.default_similarity_threshold),
        ),
    ] {
        let table = config
            .entry(name)
            .or_insert_with(|| toml::Value::Table(toml::Table::new()));
        table
            .as_table_mut()
            .ok_or_else(failed)?
            .insert(key.to_owned(), value);
    }
    let data = toml::to_string_pretty(&config).map_err(|_| failed())?;
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(|_| failed())?;
    temp.write_all(data.as_bytes()).map_err(|_| failed())?;
    temp.as_file().sync_all().map_err(|_| failed())?;
    temp.persist(path).map_err(|_| failed())?;
    Ok(())
}

json_server! {
    /// Inspect the trusted local installation, without sending paths to chat.
    fn ocr_status()->(bool,String);
    "ocr_status" {
        let app=state()?;
        let settings=app.current_settings().await?;
        let status=if !extract::pdf::OCR_ENABLED {
            "Not built with OCR"
        } else if let Some(dir)=settings.ingest.ocr_model_dir.as_deref() {
            if ["ch_PP-OCRv4_det_infer.onnx","en_PP-OCRv4_rec_infer.onnx","en_dict.txt"]
                .iter().all(|file|Path::new(dir).join(file).is_file()) {
                "Files installed"
            } else { "Missing files" }
        } else { "Not configured" };
        Ok((settings.ingest.ocr_disabled,status.to_owned()))
    }
}

json_server! {
    /// Serialize updates so one edit cannot silently discard a simultaneous edit.
    fn update_settings(answer_model:Option<String>,utility_model:Option<String>,monthly_limit_usd:Option<f64>,similarity_defaults:Option<GraphSettings>,ocr_disabled:Option<bool>)->();
    "update_settings" {
        let app=state()?;
        let mut current=app.runtime_settings.write().await;
        let mut s=current.as_deref().unwrap_or(&app.settings).clone();
        if let Some(model)=answer_model{s.models.answer_model=model.trim().to_owned();}
        if let Some(model)=utility_model{s.models.utility_model=model.trim().to_owned();}
        if let Some(limit)=monthly_limit_usd{s.budget.monthly_limit_usd=limit;}
        if let Some(value)=ocr_disabled{s.ingest.ocr_disabled=value;}
        if let Some(graph)=similarity_defaults{
            s.graph.similar_top_k=graph.similar_top_k;
            s.graph.default_similarity_threshold=graph.default_similarity_threshold;
        }
        s.validate().map_err(|errors|AppError::validation("settings",errors.iter().map(ToString::to_string).collect::<Vec<_>>().join(". ")))?;
        let dir=app.data_dir;
        let updated=tokio::task::spawn_blocking(move ||{
            write_settings(&dir,&s)?;
            Ok::<_,AppError>(Arc::new(s))
        }).await.map_err(|_|AppError::validation("settings","Could not save settings."))??;
        app.pricing.set_budget(&updated);
        app.ocr_disabled.store(updated.ingest.ocr_disabled,std::sync::atomic::Ordering::Relaxed);
        *current=Some(updated);
        Ok(())
    }
}

#[cfg(feature = "ssr")]
fn period_start(period: &str) -> Result<OffsetDateTime, AppError> {
    if period.is_empty() {
        return Ok(OffsetDateTime::now_utc());
    }
    let invalid = || AppError::validation("period", "Use a month in YYYY-MM format.");
    let (y, m) = period.split_once('-').ok_or_else(invalid)?;
    if y.len() != 4 || m.len() != 2 || !y.bytes().chain(m.bytes()).all(|b| b.is_ascii_digit()) {
        return Err(invalid());
    }
    let year = y.parse().map_err(|_| invalid())?;
    let month = m
        .parse::<u8>()
        .map_err(|_| invalid())?
        .try_into()
        .map_err(|_| invalid())?;
    Ok(Date::from_calendar_date(year, month, 1)
        .map_err(|_| invalid())?
        .midnight()
        .assume_utc())
}

json_server! {
    /// Monthly totals use UTC month boundaries. Empty input selects this month.
    fn usage_summary(period:String)->UsageSummary;
    "usage_summary" {
        let (start,end)=month_bounds(period_start(&period)?);
        let app=state()?;
        let limit_usd=app.current_settings().await?.budget.monthly_limit_usd;
        let (by_topic,by_operation,total_usd)=UsageRepo::new(app.db).month_summary(start,end).await?;
        Ok(UsageSummary{by_topic,by_operation,total_usd,limit_usd,remaining_usd:(limit_usd>0.0).then(||(limit_usd-total_usd).max(0.0))})
    }
}

json_server! {
    /// Check account access without generating text or embeddings.
    fn check_models()->ModelCheck;
    "check_models" {
        let app=state()?;
        let s=app.current_settings().await?;
        let local = s.models.is_local();
        let answer_models = if local || app.model_key_configured {
            app.model.list_models().await.ok()
        } else {
            None
        };
        let available = |id: &str| answer_models.as_ref().is_some_and(|models| models.iter().any(|model| model.id == id));
        let answer_model_ok = available(s.models.answer());
        let utility_model_ok = available(s.models.utility());
        let local_embedding = s.models.local_vector_model();
        let embedding_model_ok = if s.models.uses_bge() {
            // The NVIDIA catalog cannot verify Cloudflare access.
            false
        } else if s.models.is_nvidia(){available(domain::settings::NVIDIA_EMBED)}else if let (Some(alias), Some(port)) = (local_embedding, s.models.local_embedding_port) {
            use llm::traits::LanguageModel;
            match llm::local::LocalLlama::new(port) {
                Ok(client) => client.list_models().await.is_ok_and(|models| models.iter().any(|model| model.id == alias)),
                Err(_) => false,
            }
        } else {
            !local && available(&s.models.embedding_model)
        };
        let message = if local {
            Some(if !answer_model_ok || !utility_model_ok {
                "Check the llama.cpp generation server and its model alias."
            } else if embedding_model_ok {
                "Local generation and embedding servers are available."
            } else if local_embedding.is_some() {
                "Local generation is available. Check the embedding server. Keyword retrieval is available."
            } else {
                "Local generation is available. Retrieval uses keywords."
            }.into())
        } else if !app.model_key_configured {
            Some(if s.models.is_nvidia(){"NVIDIA key not configured."}else{"OpenAI key not configured."}.into())
        } else if answer_models.is_none() {
            Some("Could not check model availability.".into())
        } else if s.models.uses_bge() {
            Some(format!("NVIDIA reader {}. Cloudflare and Cohere are checked during hybrid search.",if answer_model_ok {"listed"} else {"unavailable"}))
        } else if s.models.is_nvidia() && answer_model_ok && embedding_model_ok {
            Some("NVIDIA lists the chat and embedding models. Reranking uses a separate service and is checked during retrieval.".into())
        } else {
            None
        };
        Ok(ModelCheck { answer_model_ok, utility_model_ok, embedding_model_ok, message })
    }
}
