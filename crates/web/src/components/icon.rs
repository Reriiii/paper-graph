//! Shared outline icons. Interactive elements supply their own accessible names.

use leptos::prelude::*;

#[derive(Clone, Copy)]
pub(crate) enum Glyph {
    Add,
    Back,
    Bookmark,
    Chat,
    Chevron,
    Close,
    Edit,
    External,
    File,
    Filter,
    Fit,
    Folder,
    Graph,
    History,
    Library,
    Minus,
    More,
    Note,
    Panel,
    Tools,
    Search,
    SelectAll,
    Settings,
    Text,
    Trash,
}

impl Glyph {
    fn path(self) -> &'static str {
        match self {
            Self::Add => "M12 5v14M5 12h14",
            Self::Back => "M19 12H5m7 7-7-7 7-7",
            Self::Bookmark => "M6 4h12v16l-6-4-6 4z",
            Self::Chat => {
                "M5 4h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H9l-6 3V6a2 2 0 0 1 2-2ZM7 9h10M7 13h6"
            }
            Self::Chevron => "m6 9 6 6 6-6",
            Self::Close => "m6 6 12 12M18 6 6 18",
            Self::Edit => "m14 6 4 4M4 20l4-.8L20 7l-3-3L5 16z",
            Self::External => "M13 5h6v6m0-6-8 8m5 0v6H5V8h6",
            Self::File => "M14 3H6v18h12V7l-4-4zm0 0v5h4M9 12h6m-6 4h6",
            Self::Filter => "M4 7h4m4 0h8M8 4v6m-4 7h8m4 0h4m-4-3v6",
            Self::Fit => "M9 4H4v5m11-5h5v5M4 15v5h5m11-5v5h-5",
            Self::Folder => "M3 7h7l2 2h9v10H3z",
            Self::Graph => {
                "M9 5a3 3 0 1 1 6 0 3 3 0 1 1-6 0ZM2 18a3 3 0 1 1 6 0 3 3 0 1 1-6 0ZM16 18a3 3 0 1 1 6 0 3 3 0 1 1-6 0ZM6 15l5-7m2 0 5 7M8 18h8"
            }
            Self::History => "M4 11a8 8 0 1 1 2 7m-2-7V5m0 6h6m2-3v5l3 2",
            Self::Library => "M4 5h4v15H4zM12 5v15m3-14 3-1 4 14-3 1z",
            Self::Minus => "M5 12h14",
            Self::More => {
                "M5 11a1 1 0 1 0 0 2 1 1 0 1 0 0-2m7 0a1 1 0 1 0 0 2 1 1 0 1 0 0-2m7 0a1 1 0 1 0 0 2 1 1 0 1 0 0-2"
            }
            Self::Note => "M20 14V3H4v18h9l7-7Zm-7 7v-7h7M8 8h8m-8 4h3",
            Self::Panel => {
                "M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2Zm4 0v16"
            }
            Self::Tools => "M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z",
            Self::Search => "M16 10a6 6 0 1 1-12 0 6 6 0 0 1 12 0Zm-2 4 6 6",
            Self::SelectAll => {
                "M8 4H5a1 1 0 0 0-1 1v3m12-4h3a1 1 0 0 1 1 1v3M4 16v3a1 1 0 0 0 1 1h3m8 0h3a1 1 0 0 0 1-1v-3M8 12l3 3 6-6"
            }
            Self::Settings => {
                "M9 4h6l.5 2.5 2 1.2L20 7l2 4-2 1.5v2L22 16l-2 4-2.5-.7-2 1.2L15 23H9l-.5-2.5-2-1.2L4 20l-2-4 2-1.5v-2L2 11l2-4 2.5.7 2-1.2z M15 13.5a3 3 0 1 1-6 0 3 3 0 1 1 6 0Z"
            }
            Self::Text => "M5 5h14M5 10h14M5 15h14M5 20h9",
            Self::Trash => "M4 7h16M9 7V4h6v3m3 0-1 13H7L6 7m4 4v5m4-5v5",
        }
    }
}

#[component]
pub(crate) fn BrandMark() -> impl IntoView {
    view! {
        <svg viewBox="0 0 32 32" class="brand-mark" aria-hidden="true" fill="currentColor">
            <path d="M5 21L13 6l13 7-6 13-15-5 21-8M13 6l7 20" fill="none" stroke="currentColor" stroke-width="1.65"/>
            <circle cx="13" cy="6" r="4"/><circle cx="26" cy="13" r="3.5"/>
            <circle cx="20" cy="26" r="3.5"/><circle cx="5" cy="21" r="3.7"/>
        </svg>
    }
}

#[component]
pub(crate) fn Icon(glyph: Glyph) -> impl IntoView {
    view! {
        <svg class="ui-icon" viewBox="0 0 24 24" aria-hidden="true" focusable="false">
            <path d=glyph.path()/>
        </svg>
    }
}
