//! The workspace topic list and its create, edit, and delete forms.

use domain::{dto::TopicSummary, error::AppError, ids::TopicId};
use leptos::{html, prelude::*};

use crate::{
    api::library::{create_topic, delete_topic, list_topics, update_topic},
    components::icon::{Glyph, Icon},
};

/// Lists the research topics in the workspace.
#[component]
pub(crate) fn TopicsPage() -> impl IntoView {
    let topics = Resource::new_blocking(|| (), |()| list_topics());
    let notice = RwSignal::new("");
    let creating = RwSignal::new(false);
    let trigger = NodeRef::<html::Button>::new();
    let dismiss = Callback::new(move |()| {
        creating.set(false);
        if let Some(button) = trigger.get_untracked() {
            let _ = button.focus();
        }
    });
    let changed = Callback::new(move |message| {
        notice.set(message);
        topics.refetch();
    });

    view! {
        <header class="page-heading workspace-heading">
            <h1>"Topics"</h1>
            <button type="button" class="topic-create-link topics-primary" node_ref=trigger
                aria-controls="new-topic" aria-expanded=move || creating.get().to_string()
                on:click=move |_| creating.update(|value| *value = !*value)>
                <Icon glyph=Glyph::Add/>"New topic"
            </button>
        </header>
        <div class="topics-page">
            <section class="topic-create" id="new-topic" aria-labelledby="topic-create-heading"
                hidden=move || !creating.get()
                on:keydown=move |event| if event.key()=="Escape" { dismiss.run(()); }>
                <h2 id="topic-create-heading">"Create a topic"</h2>
                <TopicForm creating on_cancel=dismiss on_save=Callback::new(move |()| {
                    dismiss.run(());
                    changed.run("Topic created.");
                })/>
            </section>
            <section aria-labelledby="topic-list-heading">
                <h2 class="sr-only" id="topic-list-heading">"Your topics"</h2>
                <p class="topics-notice" aria-live="polite">{move || notice.get()}</p>
                <Transition fallback=|| view! { <p role="status">"Loading topics…"</p> }>
                    <TopicList topics=Signal::derive(move || topics.get()) on_change=changed/>
                </Transition>
            </section>
        </div>
    }
}

#[component]
fn TopicList(
    topics: Signal<Option<Result<Vec<TopicSummary>, AppError>>>,
    on_change: Callback<&'static str>,
) -> impl IntoView {
    view! {
        {move || topics.with(|result| match result {
            Some(Ok(topics)) if topics.is_empty() => view! {
                <div class="topics-empty">
                    <span class="empty-graph" aria-hidden="true"><i></i><i></i><i></i></span>
                    <h3>"Start with your first paper"</h3>
                    <p>"Create a topic to organize your papers."</p>
                    <ol class="first-steps">
                        <li><strong>"Add a PDF"</strong><p>"Open your topic, add a file in Sources and wait for Ready."</p></li>
                        <li><strong>"Search without a key"</strong><p>"Open Tools → Search and choose Keyword only."</p></li>
                        <li><strong>"Ask and verify"</strong><p>"Check your model in "
                            <a href="/settings">"Settings"</a>". Ask in Chat, then select a citation to see the passage."</p></li>
                    </ol>
                    <p>"Hosted models receive questions and excerpts. Indexing can send text from existing papers."</p>
                </div>
            }.into_any(),
            Some(Err(error)) => view! { <p class="topics-error" role="alert">{error.to_string()}</p> }.into_any(),
            _ => ().into_any(),
        })}
        <ul class="topics-list">
            <For
                each=move || topics.get().and_then(Result::ok).unwrap_or_default()
                key=|topic| (topic.id, topic.updated_at, topic.paper_count)
                children=move |topic| view! { <TopicRow topic on_change/> }
            />
        </ul>
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TopicPanel {
    Edit,
    Delete,
}

#[component]
fn TopicRow(topic: TopicSummary, on_change: Callback<&'static str>) -> impl IntoView {
    let id = topic.id;
    let name = String::from(topic.name);
    let description = topic.description.unwrap_or_default();
    let panel = RwSignal::new(None);
    let topic_link = NodeRef::<html::A>::new();
    let cancel = Callback::new(move |()| {
        panel.set(None);
        if let Some(link) = topic_link.get_untracked() {
            let _ = link.focus();
        }
    });
    let saved = Callback::new(move |()| {
        cancel.run(());
        on_change.run("Topic updated.");
    });
    let paper_count = match topic.paper_count {
        1 => "1 paper".to_owned(),
        count => format!("{count} papers"),
    };
    let updated_at = topic.updated_at;
    let date = updated_at.date();
    let clock = format!("{:02}:{:02}", updated_at.hour(), updated_at.minute());
    let offset = updated_at.offset();
    let display_offset = if offset.is_utc() {
        String::new()
    } else {
        let sign = if offset.is_negative() { '-' } else { '+' };
        let minutes = offset.whole_minutes().unsigned_abs();
        format!("{sign}{:02}:{:02}", minutes / 60, minutes % 60)
    };
    let datetime_offset = if offset.is_utc() {
        "Z"
    } else {
        &display_offset
    };
    let edit_name = name.clone();
    let edit_description = description.clone();
    let delete_name = name.clone();
    let edit_label = format!("Edit {name}");
    let delete_label = format!("Delete {name}");

    view! {
        <li class="topics-card">
            <div class="topic-row-main">
                <h3><a href=format!("/topics/{id}") node_ref=topic_link>
                    <Icon glyph=Glyph::Folder/>{name}
                </a></h3>
                {(!description.trim().is_empty()).then(|| view! { <p class="topics-description">{description}</p> })}
                <p class="topics-meta">
                    <span class="topic-paper-count">{paper_count}</span>
                    <time datetime=format!("{date}T{clock}{datetime_offset}")>
                        "Updated " {format!("{date} at {clock} UTC{display_offset}")}
                    </time>
                </p>
            </div>
            <Show when=move || panel.get().is_none()>
                <div class="topics-actions">
                    <button type="button" class="icon-button" aria-label=edit_label.clone() title=edit_label.clone()
                        on:click=move |_| panel.set(Some(TopicPanel::Edit))>
                        <Icon glyph=Glyph::Edit/>
                    </button>
                    <button type="button" class="icon-button" aria-label=delete_label.clone() title=delete_label.clone()
                        on:click=move |_| panel.set(Some(TopicPanel::Delete))>
                        <Icon glyph=Glyph::Trash/>
                    </button>
                </div>
            </Show>
            <Show when=move || panel.get() == Some(TopicPanel::Edit)>
                <TopicForm
                    id
                    initial_name=edit_name.clone()
                    initial_description=edit_description.clone()
                    on_cancel=cancel
                    on_save=saved
                />
            </Show>
            <Show when=move || panel.get() == Some(TopicPanel::Delete)>
                <DeleteTopicForm id name=delete_name.clone() on_cancel=cancel on_change/>
            </Show>
        </li>
    }
}

#[component]
fn TopicForm(
    #[prop(optional)] creating: Option<RwSignal<bool>>,
    #[prop(optional)] id: Option<TopicId>,
    #[prop(optional)] initial_name: String,
    #[prop(optional)] initial_description: String,
    #[prop(optional)] on_cancel: Option<Callback<()>>,
    on_save: Callback<()>,
) -> impl IntoView {
    let name = NodeRef::<html::Input>::new();
    let description = NodeRef::<html::Textarea>::new();
    if let Some(creating) = creating {
        Effect::new(move |_| {
            if creating.get()
                && let Some(input) = name.get()
            {
                let _ = input.focus();
            }
        });
    }
    if id.is_some() {
        name.on_load(|input| {
            let _ = input.focus();
        });
    }

    let saved_name = initial_name.clone();
    let saved_description = initial_description.clone();
    let save = Action::new(move |(name, description): &(String, String)| {
        let name_changed = name != &saved_name;
        let description_changed = description != &saved_description;
        let name = name.clone();
        let description = description.clone();
        async move {
            match id {
                Some(id) => {
                    // An omitted description leaves it unchanged. Send an empty string to clear it.
                    update_topic(
                        id,
                        name_changed.then_some(name),
                        description_changed.then_some(description),
                        None,
                    )
                    .await
                }
                None => {
                    let description = (!description.is_empty()).then_some(description);
                    create_topic(name, description).await.map(|_| ())
                }
            }
        }
    });
    let pending = save.pending();
    let result = save.value();
    Effect::new(move |_| {
        if result.with(|result| matches!(result, Some(Ok(())))) {
            save.clear();
            if id.is_none() {
                if let Some(input) = name.get_untracked() {
                    input.set_value("");
                }
                if let Some(input) = description.get_untracked() {
                    input.set_value("");
                }
            }
            on_save.run(());
        }
    });

    let name_error = move || result.with(|value| field_error(value, "name"));
    let description_error = move || result.with(|value| field_error(value, "description"));
    let form_error = move || {
        result.with(|value| {
            let error = value.as_ref()?.as_ref().err()?;
            match error {
                AppError::Validation { field, .. } if field == "name" || field == "description" => {
                    None
                }
                error => Some(error.to_string()),
            }
        })
    };
    let prefix = id.map_or_else(
        || "topic-create".to_owned(),
        |id| format!("topic-edit-{id}"),
    );
    let name_id = format!("{prefix}-name");
    let name_error_id = format!("{name_id}-error");
    let description_id = format!("{prefix}-description");
    let description_error_id = format!("{description_id}-error");
    let description_value = initial_description.clone();

    view! {
        <form class="topics-form" method="post" novalidate on:submit=move |event| {
            event.prevent_default();
            if !pending.get_untracked()
                && let (Some(name), Some(description)) = (name.get_untracked(), description.get_untracked())
            {
                save.clear();
                save.dispatch((name.value(), description.value()));
            }
        }>
            <label for=name_id.clone()>"Name"</label>
            <input
                id=name_id name="name" type="text" value=initial_name required node_ref=name
                placeholder="e.g. Urban heat and health"
                aria-describedby=name_error_id.clone()
                aria-invalid=move || name_error().map(|_| "true")
                disabled=move || pending.get()
            />
            <p class="topics-notice topics-error" id=name_error_id aria-live="polite">{name_error}</p>
            <label for=description_id.clone()>"Description (optional)"</label>
            <textarea
                id=description_id name="description" rows="3" node_ref=description
                prop:value=description_value
                aria-describedby=description_error_id.clone()
                aria-invalid=move || description_error().map(|_| "true")
                disabled=move || pending.get()
            >{initial_description}</textarea>
            <p class="topics-notice topics-error" id=description_error_id aria-live="polite">
                {description_error}
            </p>
            <p class="topics-notice topics-error" aria-live="polite">{form_error}</p>
            <div class="topics-actions">
                <button type="submit" class="topics-primary" disabled=move || pending.get()>
                    {move || match (id, pending.get()) {
                        (Some(_), false) => "Save changes",
                        (Some(_), true) => "Saving…",
                        (None, false) => "Create topic",
                        (None, true) => "Creating…",
                    }}
                </button>
                {on_cancel.map(|cancel| view! {
                    <button type="button" disabled=move || pending.get() on:click=move |_| cancel.run(())>
                        "Cancel"
                    </button>
                })}
            </div>
        </form>
    }
}

fn field_error(result: &Option<Result<(), AppError>>, field: &str) -> Option<String> {
    match result {
        Some(Err(AppError::Validation {
            field: invalid,
            message,
        })) if invalid == field => Some(message.clone()),
        _ => None,
    }
}

#[component]
fn DeleteTopicForm(
    id: TopicId,
    name: String,
    on_cancel: Callback<()>,
    on_change: Callback<&'static str>,
) -> impl IntoView {
    let remove = Action::new(move |()| delete_topic(id));
    let pending = remove.pending();
    let result = remove.value();
    Effect::new(move |_| {
        if result.with(|result| matches!(result, Some(Ok(())))) {
            on_cancel.run(());
            on_change.run("Topic deleted.");
        }
    });

    let cancel = NodeRef::<html::Button>::new();
    cancel.on_load(|button| {
        let _ = button.focus();
    });

    view! {
        <form class="topics-form topics-confirm" method="post" on:submit=move |event| {
            event.prevent_default();
            if !pending.get_untracked() {
                remove.clear();
                remove.dispatch(());
            }
        }>
            <p>"Delete “"{name}"”? Papers in this topic will stay in the library."</p>
            <p class="topics-notice topics-error" aria-live="polite">
                {move || result.with(|value| value.as_ref()?.as_ref().err().map(ToString::to_string))}
            </p>
            <div class="topics-actions">
                <button type="button" node_ref=cancel disabled=move || pending.get() on:click=move |_| on_cancel.run(())>
                    "Cancel"
                </button>
                <button type="submit" class="topics-danger" disabled=move || pending.get()>
                    {move || if pending.get() { "Deleting…" } else { "Delete topic" }}
                </button>
            </div>
        </form>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use domain::values::TopicName;
    use time::{OffsetDateTime, format_description::well_known::Rfc3339};

    use super::*;

    fn render_list(topics: Result<Vec<TopicSummary>, AppError>) -> String {
        Owner::new().with(|| {
            let topics = Signal::derive(move || Some(topics.clone()));
            view! { <TopicList topics on_change=Callback::new(|_| ())/> }.to_html()
        })
    }

    #[test]
    fn empty_list_invites_topic_creation() {
        let html = render_list(Ok(vec![]));
        assert!(html.contains("Create a topic to organize your papers."));
        assert!(html.contains("Keyword only"));
        assert!(html.contains("href=\"/settings\""));
        assert!(html.contains("select a citation"));
        assert!(!html.contains("class=\"topics-card\""));
    }

    #[test]
    fn list_links_to_topics_and_escapes_their_text() -> Result<(), Box<dyn std::error::Error>> {
        let html = render_list(Ok(vec![TopicSummary {
            id: TopicId::new(12),
            name: TopicName::new("<Study>")?,
            paper_count: 1,
            updated_at: OffsetDateTime::UNIX_EPOCH,
            description: Some("A & B <em>as text</em>".to_owned()),
        }]));
        assert!(html.contains("href=\"/topics/12\""));
        assert!(!html.contains("first-steps"));
        assert!(html.contains("&lt;Study&gt;"));
        assert!(html.contains("A &amp; B &lt;em&gt;as text&lt;/em&gt;"));
        assert!(html.contains("1 paper"));
        assert!(html.contains("datetime=\"1970-01-01T00:00Z\""));
        assert!(!html.contains("Delete topic"));
        Ok(())
    }

    #[test]
    fn list_failure_displays_the_user_facing_error() {
        let html = render_list(Err(AppError::not_found("topic")));
        assert!(html.contains("The requested topic was not found."));
        assert!(!html.contains("Create a topic to organize your papers."));
    }

    #[test]
    fn list_renders_a_timestamp_at_the_edge_of_its_offset_range()
    -> Result<(), Box<dyn std::error::Error>> {
        let html = render_list(Ok(vec![TopicSummary {
            id: TopicId::new(12),
            name: TopicName::new("Study")?,
            paper_count: 0,
            updated_at: OffsetDateTime::parse("9999-12-31T23:59:59-01:00", &Rfc3339)?,
            description: None,
        }]));
        assert!(html.contains("datetime=\"9999-12-31T23:59-01:00\""));
        assert!(html.contains("9999-12-31 at 23:59 UTC-01:00"));
        Ok(())
    }

    #[test]
    fn forms_render_labeled_fields_and_prefill_the_edit_values() {
        let html = Owner::new().with(|| {
            view! {
                <TopicForm on_save=Callback::new(|()| ())/>
                <TopicForm
                    id=TopicId::new(12)
                    initial_name="Editing".to_owned()
                    initial_description="Existing notes".to_owned()
                    on_cancel=Callback::new(|()| ())
                    on_save=Callback::new(|()| ())
                />
            }
            .to_html()
        });
        assert!(html.contains("for=\"topic-create-name\""));
        assert!(html.contains("required"));
        assert!(html.contains("aria-describedby=\"topic-create-name-error\""));
        assert!(html.contains("for=\"topic-edit-12-description\""));
        assert!(html.contains("value=\"Editing\""));
        assert!(html.contains("Existing notes</textarea>"));
        assert!(html.contains("Create topic"));
        assert!(html.contains("Save changes"));
    }

    #[test]
    fn delete_confirmation_names_the_topic_and_explains_papers_stay() {
        let html = Owner::new().with(|| {
            view! {
                <DeleteTopicForm
                    id=TopicId::new(12)
                    name="Study".to_owned()
                    on_cancel=Callback::new(|()| ())
                    on_change=Callback::new(|_| ())
                />
            }
            .to_html()
        });
        assert!(html.contains("Study"));
        assert!(html.contains("Papers in this topic will stay in the library."));
        assert!(html.contains("Cancel"));
        assert!(html.contains("Delete topic"));
    }

    #[test]
    fn validation_messages_are_only_routed_to_the_matching_field() {
        let duplicate = Some(Err(AppError::validation(
            "name",
            "A topic already uses that name.",
        )));
        assert_eq!(
            field_error(&duplicate, "name").as_deref(),
            Some("A topic already uses that name.")
        );
        assert_eq!(field_error(&duplicate, "description"), None);
    }
}
