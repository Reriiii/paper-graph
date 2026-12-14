//! The topic workspace brings the source manager, grounded chat, and research tools together.

use crate::components::{
    citation::{EvidencePanel, WorkspaceEvidence},
    icon::{Glyph, Icon},
};
use domain::ids::TopicId;
use leptos::prelude::*;

use super::{
    ask::TopicChat,
    library::{TopicSources, load_topic_sources},
    use_route_id,
};

#[component]
pub(crate) fn WorkspacePage() -> impl IntoView {
    let route_id = use_route_id();
    view! {
        <For each=move || route_id.get() key=|id| *id let:id>
            <TopicWorkspace topic=TopicId::new(id)/>
        </For>
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SidePane {
    Sources,
    Chat,
    Tools,
}

#[component]
fn TopicWorkspace(topic: TopicId) -> impl IntoView {
    #[cfg(feature = "ssr")]
    if use_context::<crate::server::AppState>().is_none() {
        return workspace_layout(topic, ().into_any(), ().into_any(), None).into_any();
    }

    let initial = load_topic_sources(topic);
    view! {
        <Transition fallback=|| view! { <p role="status">"Loading workspace…"</p> }>
            {move || Suspend::new(async move {
                let sources = TopicSources::new(topic, initial.await);
                view! { <TopicChat topic sources/> }
            })}
        </Transition>
    }
    .into_any()
}

#[derive(Clone, Copy)]
pub(super) struct Panels {
    pub sources: Panel,
    pub tools: Panel,
}

#[derive(Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
struct Preference {
    hidden: bool,
    width: Option<i32>,
}

#[derive(Clone, Copy)]
pub(super) struct Panel {
    id: &'static str,
    name: &'static str,
    right: bool,
    preference: RwSignal<Preference>,
    visible: Memo<bool>,
    width: Memo<i32>,
    limit: Memo<i32>,
}

const MIN_PANEL: i32 = 248;

// Reserve at least 40% for the conversation, even with both panels at maximum.
fn panel_limit(viewport: i32) -> i32 {
    (viewport * 3 / 10).clamp(300, 480)
}

impl Panels {
    pub fn new(evidence: WorkspaceEvidence) -> Self {
        let viewport = RwSignal::new(1440);
        let limit = Memo::new(move |_| panel_limit(viewport.get()));
        Effect::new(move |_| {
            let measure = move || {
                if let Some(root) = document().document_element() {
                    viewport.set(root.client_width());
                }
            };
            measure();
            let listener = window_event_listener(leptos::ev::resize, move |_| measure());
            on_cleanup(move || listener.remove());
        });
        let panel = |id: &'static str, name, right: bool| {
            let preference = RwSignal::new(Preference::default());
            #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
            Effect::new(move |_| {
                if let Ok(Some(storage)) = window().local_storage()
                    && let Ok(Some(value)) = storage.get_item(&format!("paper-graph:{id}"))
                    && let Ok(saved) = serde_json::from_str(&value)
                {
                    preference.set(saved);
                }
            });
            Panel {
                id,
                name,
                right,
                preference,
                limit,
                // Temporarily reveal a hidden Tools panel while reading evidence.
                visible: Memo::new(move |_| {
                    !preference.get().hidden || (right && evidence.selected.with(Option::is_some))
                }),
                width: Memo::new(move |_| {
                    let default = if right {
                        (viewport.get() * 205 / 1000).clamp(270, 336)
                    } else {
                        (viewport.get() * 195 / 1000).clamp(MIN_PANEL, 315)
                    };
                    preference
                        .get()
                        .width
                        .unwrap_or(default)
                        .clamp(MIN_PANEL, limit.get())
                }),
            }
        };
        Self {
            sources: panel("workspace-sources", "Sources", false),
            tools: panel("workspace-tools", "Tools", true),
        }
    }
}

impl Panel {
    fn save(self) {
        #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
        if let Ok(Some(storage)) = window().local_storage()
            && let Ok(value) = serde_json::to_string(&self.preference.get_untracked())
        {
            let _ = storage.set_item(&format!("paper-graph:{}", self.id), &value);
        }
    }

    pub fn set_hidden(self, hidden: bool) {
        self.preference.update(|pref| pref.hidden = hidden);
        self.save();
    }

    fn resize(self, width: i32) {
        let width = width.clamp(MIN_PANEL, self.limit.get_untracked());
        self.preference.update(|pref| pref.width = Some(width));
    }
}

#[component]
pub(super) fn PanelToggle(panel: Panel, evidence: WorkspaceEvidence) -> impl IntoView {
    let label = move || {
        let action = if panel.visible.get() { "Hide" } else { "Show" };
        format!("{action} {}", panel.name)
    };
    view! {
        <button type="button" class="icon-button panel-toggle" class:right=panel.right
            aria-controls=panel.id aria-expanded=move || panel.visible.get().to_string()
            aria-label=label title=label on:click=move |_| {
                let hide = panel.visible.get_untracked();
                if hide && panel.right {
                    evidence.clear(false);
                }
                panel.set_hidden(hide);
            }>
            <Icon glyph=Glyph::Panel/>
        </button>
    }
}

#[component]
fn Divider(panel: Panel) -> impl IntoView {
    let handle = NodeRef::<leptos::html::Div>::new();
    let drag = RwSignal::new(None::<(i32, i32, i32)>);
    let direction = if panel.right { -1 } else { 1 };
    view! {
        <div node_ref=handle class="panel-divider" class:right=panel.right
            class:dragging=move || drag.get().is_some()
            role="separator" tabindex="0" aria-orientation="vertical"
            aria-controls=panel.id aria-label=format!("Resize {}", panel.name)
            aria-valuemin=MIN_PANEL aria-valuemax=move || panel.limit.get()
            aria-valuenow=move || panel.width.get()
            aria-valuetext=move || format!("{} pixels", panel.width.get())
            title="Drag to resize · Double-click to reset"
            on:pointerdown=move |event| {
                if event.button() == 0 && event.is_primary()
                    && let Some(node) = handle.get_untracked()
                    && node.set_pointer_capture(event.pointer_id()).is_ok()
                {
                    drag.set(Some((event.pointer_id(), event.client_x(), panel.width.get_untracked())));
                }
            }
            on:pointermove=move |event| {
                if let Some((id, x, width)) = drag.get_untracked() && id == event.pointer_id() {
                    panel.resize(width + direction * (event.client_x() - x));
                }
            }
            on:lostpointercapture=move |_| {
                drag.set(None);
                panel.save();
            }
            on:dblclick=move |_| {
                panel.preference.update(|pref| pref.width = None);
                panel.save();
            }
            on:keydown=move |event| {
                let current = panel.width.get_untracked();
                let width = match event.key().as_str() {
                    "ArrowLeft" => current - direction * 16,
                    "ArrowRight" => current + direction * 16,
                    "Home" => MIN_PANEL,
                    "End" => panel.limit.get_untracked(),
                    _ => return,
                };
                event.prevent_default();
                panel.resize(width);
                panel.save();
            }
        ></div>
    }
}

#[derive(Clone, Copy)]
pub(super) struct Workspace {
    pub panels: Panels,
    pub pane: RwSignal<SidePane>,
    pub evidence: WorkspaceEvidence,
    pub sources: TopicSources,
}

pub(super) fn workspace_layout(
    topic: TopicId,
    sources: AnyView,
    chat: AnyView,
    state: Option<Workspace>,
) -> impl IntoView {
    let pane = state.map_or_else(|| RwSignal::new(SidePane::Chat), |state| state.pane);
    let panels = state.map_or_else(
        || Panels::new(WorkspaceEvidence::new()),
        |state| state.panels,
    );
    let switch = move |next| {
        if let Some(state) = state {
            state.evidence.clear(false);
        }
        pane.set(next);
    };
    let sources_open = move || pane.get() == SidePane::Sources;
    let chat_open = move || pane.get() == SidePane::Chat;
    let tools_open = move || pane.get() == SidePane::Tools;

    view! {
        <div class="topic-workspace"
            class:sources-hidden=move || !panels.sources.visible.get()
            class:tools-hidden=move || !panels.tools.visible.get()
            style=move || format!("--source-width:{}px;--tools-width:{}px", panels.sources.width.get(), panels.tools.width.get())
            on:keydown=move |event| {
            if event.key() == "Escape" && !event.default_prevented()
                && let Some(state) = state && state.evidence.selected.with_untracked(Option::is_some)
                && document().query_selector("dialog[open]").ok().flatten().is_none()
            {
                state.evidence.clear(true);
            }
        }>
            <div class="workspace-toggles" role="group" aria-label="Workspace panes">
                <button type="button" class="icon-button pane-sources" aria-controls="workspace-sources"
                    aria-label="Sources" title="Sources"
                    aria-pressed=move || sources_open().to_string()
                    on:click=move |_| switch(SidePane::Sources)><Icon glyph=Glyph::Panel/></button>
                <button type="button" aria-controls="workspace-chat"
                    aria-pressed=move || chat_open().to_string()
                    on:click=move |_| switch(SidePane::Chat)>"Chat"</button>
                <button type="button" class="icon-button pane-tools" aria-controls="workspace-tools"
                    aria-label="Tools" title="Tools"
                    aria-pressed=move || tools_open().to_string()
                    on:click=move |_| switch(SidePane::Tools)><Icon glyph=Glyph::Tools/></button>
            </div>
            <aside id="workspace-sources" class="workspace-sources library-page" tabindex="-1"
                class:pane-open=sources_open aria-labelledby="workspace-sources-title">
                <h2 id="workspace-sources-title">"Sources"
                    {state.map(|state| view! { <span class="source-count">{move || state.sources.count()}</span> })}
                </h2>
                {sources}
                <a class="workspace-library" href=format!("/topics/{topic}/library")>
                    <Icon glyph=Glyph::Library/>"Library"<Icon glyph=Glyph::Chevron/>
                </a>
            </aside>
            <section id="workspace-chat" class="workspace-chat" class:pane-open=chat_open
                aria-labelledby="workspace-chat-title">
                {chat}
            </section>
            <aside id="workspace-tools" class="workspace-tools" class:pane-open=tools_open
                aria-labelledby="workspace-tools-title">
                <nav aria-label="Research tools">
                <h2 id="workspace-tools-title">"Tools"</h2>
                <ul>
                    <li><a href=format!("/topics/{topic}/search") aria-label="Search passages">
                        <Icon glyph=Glyph::Search/>
                        "Search"
                    </a></li>
                    <li><a href=format!("/topics/{topic}/graph") aria-label="Connection graph">
                        <Icon glyph=Glyph::Graph/>
                        "Graph"
                    </a></li>
                    <li><a href=format!("/topics/{topic}/notes")>
                        <Icon glyph=Glyph::Note/>
                        "Notes"
                    </a></li>
                    <li><a href=format!("/topics/{topic}/notes?tool=summary") aria-label="Summarize paper">
                        <Icon glyph=Glyph::File/>
                        "Summarize"
                    </a></li>
                    <li><a href=format!("/topics/{topic}/notes?tool=compare") aria-label="Compare papers">
                        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 4h7v16H3zM14 4h7v16h-7z"/></svg>
                        "Compare"
                    </a></li>
                    <li><a href=format!("/topics/{topic}/notes?tool=overview") aria-label="Topic overview">
                        <Icon glyph=Glyph::Tools/>
                        "Overview"
                    </a></li>
                </ul>
                </nav>
                {state.map(|state| {
                    let evidence = state.evidence;
                    let byline = Signal::derive(move || evidence.selected.with(|item| {
                        item.as_ref().and_then(|c| c.paper_id)
                            .map(|id| state.sources.byline(id)).unwrap_or_default()
                    }));
                    view! { <EvidencePanel evidence byline/> }
                })}
            </aside>
            <Divider panel=panels.sources/>
            <Divider panel=panels.tools/>
        </div>
    }
}
