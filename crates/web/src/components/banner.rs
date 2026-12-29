//! Model availability, budget, and API key warnings.

use crate::api::settings::{get_settings, usage_summary};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// Refresh key and budget status after an Ask or Notes action completes.
pub(crate) fn paid_status(version: RwSignal<usize>) -> Resource<BannerStatus> {
    Resource::new_blocking(
        move || version.get(),
        |_| async {
            let (settings, usage) = futures::join!(get_settings(), usage_summary(String::new()));
            let settings = settings.ok();
            let usage = usage.ok();
            BannerStatus {
                free_only: settings.as_ref().is_some_and(|s| s.models.free_only),
                chat_retrieval: settings.as_ref().and_then(|s| s.chat_retrieval),
                cohere_key_configured: settings.as_ref().is_some_and(|s| s.cohere_key_configured),
                nvidia_model: settings
                    .as_ref()
                    .filter(|s| s.models.is_nvidia())
                    .map(|s| s.models.nvidia_model),
                nvidia_key_configured: settings
                    .as_ref()
                    .filter(|s| s.models.is_nvidia())
                    .map(|s| s.nvidia_key_configured),
                local_model: settings
                    .as_ref()
                    .and_then(|s| s.models.is_local().then(|| s.models.local_model.clone())),
                openai_key_configured: settings
                    .filter(|s| !s.models.is_nvidia())
                    .map(|s| s.openai_key_configured),
                budget_limit_usd: usage.as_ref().map_or(0.0, |u| u.limit_usd),
                budget_remaining_usd: usage.and_then(|u| u.remaining_usd),
                ..BannerStatus::default()
            }
        },
    )
}

#[component]
pub(crate) fn PaidStatus(version: RwSignal<usize>) -> impl IntoView {
    let status = paid_status(version);
    view! {
        <Suspense>
            {move || status.get().map(|status| view! { <StatusBanner status/> })}
        </Suspense>
    }
}

/// The known state of paid features, with an unknown status by default.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct BannerStatus {
    pub free_only: bool,
    pub chat_retrieval: Option<domain::settings::ChatRetrieval>,
    pub cohere_key_configured: bool,
    pub nvidia_model: Option<domain::settings::NvidiaModel>,
    pub nvidia_key_configured: Option<bool>,
    /// Model displayed in Ask when this workspace generates locally.
    pub local_model: Option<String>,
    /// Whether the OpenAI API key is configured, when known.
    pub openai_key_configured: Option<bool>,
    /// Whether all configured models are available, when checked.
    pub models_ok: Option<bool>,
    /// Remaining monthly spending allowance in USD, when known and limited.
    pub budget_remaining_usd: Option<f64>,
    /// Monthly spending limit in USD. Zero means unlimited when configured.
    pub budget_limit_usd: f64,
}

/// A warning shown when a paid feature prerequisite fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BannerMessage {
    MissingNvidiaKey,
    /// No OpenAI API key is configured.
    MissingOpenAiKey,
    /// At least one configured model is unavailable.
    ModelUnavailable,
    /// The configured monthly budget has been spent.
    SpendingLimitReached,
}

/// Returns the warnings corresponding to the known status.
pub fn banner_messages(status: &BannerStatus) -> Vec<BannerMessage> {
    let mut messages = Vec::new();
    if status.nvidia_key_configured == Some(false) {
        messages.push(BannerMessage::MissingNvidiaKey);
    }
    if status.local_model.is_none() && status.openai_key_configured == Some(false) {
        messages.push(BannerMessage::MissingOpenAiKey);
    }
    if status.models_ok == Some(false) {
        messages.push(BannerMessage::ModelUnavailable);
    }
    if status.local_model.is_none()
        && status.budget_limit_usd > 0.0
        && status.budget_remaining_usd.is_some_and(|usd| usd <= 0.0)
    {
        messages.push(BannerMessage::SpendingLimitReached);
    }
    messages
}

/// Displays known paid feature warnings without blocking navigation.
#[component]
pub fn StatusBanner(status: BannerStatus) -> impl IntoView {
    let messages = banner_messages(&status);
    if messages.is_empty() {
        return None;
    }

    let items = messages
        .into_iter()
        .map(|message| {
            let text = match message {
                BannerMessage::MissingNvidiaKey => {
                    "NVIDIA key not configured. Set NVIDIA_API_KEY in .env"
                }
                BannerMessage::MissingOpenAiKey => "OpenAI key not configured",
                BannerMessage::ModelUnavailable => "Configured model not available",
                BannerMessage::SpendingLimitReached => {
                    "Monthly spending limit reached: paid features paused"
                }
            };
            let setup = (message == BannerMessage::MissingOpenAiKey).then(|| {
                view! { ". Set " <code>"OPENAI_API_KEY"</code> " in " <code>".env"</code> "." }
            });
            view! { <li>{text}{setup}</li> }
        })
        .collect_view();

    Some(view! {
        <div class="status-banner" role="status">
            <ul>{items}</ul>
        </div>
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_and_healthy_statuses_are_quiet() {
        assert!(banner_messages(&BannerStatus::default()).is_empty());
        assert!(
            banner_messages(&BannerStatus {
                openai_key_configured: Some(true),
                models_ok: Some(true),
                budget_remaining_usd: Some(2.5),
                budget_limit_usd: 10.0,
                ..BannerStatus::default()
            })
            .is_empty()
        );
    }

    #[test]
    fn missing_key_and_unavailable_model_each_have_a_warning() {
        assert_eq!(
            banner_messages(&BannerStatus {
                openai_key_configured: Some(false),
                ..BannerStatus::default()
            }),
            vec![BannerMessage::MissingOpenAiKey]
        );
        assert_eq!(
            banner_messages(&BannerStatus {
                models_ok: Some(false),
                ..BannerStatus::default()
            }),
            vec![BannerMessage::ModelUnavailable]
        );
    }

    #[test]
    fn budget_warning_requires_a_positive_limit_and_nonpositive_remaining() {
        for remaining in [0.0, -0.5] {
            assert_eq!(
                banner_messages(&BannerStatus {
                    budget_limit_usd: 10.0,
                    budget_remaining_usd: Some(remaining),
                    ..BannerStatus::default()
                }),
                vec![BannerMessage::SpendingLimitReached]
            );
            assert!(
                banner_messages(&BannerStatus {
                    budget_limit_usd: 0.0,
                    budget_remaining_usd: Some(remaining),
                    ..BannerStatus::default()
                })
                .is_empty()
            );
        }

        assert!(
            banner_messages(&BannerStatus {
                budget_limit_usd: 10.0,
                ..BannerStatus::default()
            })
            .is_empty()
        );
    }

    #[test]
    fn warnings_can_appear_together() {
        assert_eq!(
            banner_messages(&BannerStatus {
                openai_key_configured: Some(false),
                models_ok: Some(false),
                budget_remaining_usd: Some(0.0),
                budget_limit_usd: 5.0,
                ..BannerStatus::default()
            }),
            vec![
                BannerMessage::MissingOpenAiKey,
                BannerMessage::ModelUnavailable,
                BannerMessage::SpendingLimitReached,
            ]
        );
    }
}
