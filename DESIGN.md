---
name: Paper Graph
description: A dark research notebook for reading answers alongside their evidence.
colors:
  canvas: "#121315"
  surface: "#1c1d20"
  surface-tint: "#2a2c30"
  rail-active: "#34373b"
  rail-quiet: "#c5c8cb"
  ink: "#efefed"
  muted: "#a9adb4"
  link: "#e9ebee"
  border: "#34363b"
  control-border: "#737982"
  accent: "#c0cedd"
  focus: "#a8ceff"
  ready: "#9acdb4"
  warning: "#f2ca8f"
  warning-bg: "#392f22"
  danger: "#ffb4aa"
  danger-bg: "#412928"
  highlight: "#ffe6a3"
  highlight-ink: "#382011"
  workspace: "#111214"
  workspace-rail: "#17181b"
  selected-citation: "#efd491"
  passage: "#463b26"
  composer: "#1c1d20"
typography:
  display:
    fontFamily: "Georgia, 'Times New Roman', serif"
    fontSize: "clamp(2rem, 4vw, 2.8rem)"
    fontWeight: 500
    lineHeight: 1.09
    letterSpacing: "-.035em"
  introduction:
    fontFamily: "Georgia, 'Times New Roman', serif"
    fontSize: "clamp(1.55rem, 2.8vw, 2rem)"
    fontWeight: 500
    lineHeight: 1.2
  topic:
    fontFamily: "system-ui, sans-serif"
    fontSize: "1.3rem"
    fontWeight: 600
    lineHeight: 1.3
    letterSpacing: "-.02em"
  body:
    fontFamily: "system-ui, sans-serif"
    fontSize: "1rem"
    lineHeight: 1.55
  source:
    fontFamily: "'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif"
    fontSize: ".8125rem"
    fontWeight: 530
    lineHeight: 1.4
  metadata:
    fontFamily: "system-ui, sans-serif"
    fontSize: ".8rem"
    lineHeight: 1.45
rounded:
  control: ".5rem"
  radius: ".85rem"
  pane: "0"
  composer: ".8rem"
  marker: ".25rem"
spacing:
  gutter: "clamp(1rem, 4vw, 3.5rem)"
  gap: "clamp(1rem, 2vw, 1.5rem)"
  panel-padding: "clamp(1rem, 2vw, 1.5rem)"
components:
  button-primary:
    backgroundColor: "{colors.link}"
    textColor: "{colors.canvas}"
    rounded: "{rounded.control}"
    padding: ".5rem .75rem"
  button-secondary:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.link}"
    rounded: "{rounded.control}"
    padding: ".5rem .75rem"
  button-secondary-hover:
    backgroundColor: "{colors.surface-tint}"
  button-danger:
    backgroundColor: "{colors.danger-bg}"
    textColor: "{colors.danger}"
    rounded: "{rounded.control}"
    padding: ".5rem .75rem"
  field:
    backgroundColor: "{colors.canvas}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    padding: ".5rem .75rem"
  navigation-current:
    backgroundColor: "{colors.rail-active}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    padding: ".55rem .8rem"
  tool:
    textColor: "{colors.link}"
    padding: ".35rem .5rem"
  marker:
    backgroundColor: "{colors.surface-tint}"
    textColor: "{colors.accent}"
    rounded: "{rounded.marker}"
    padding: ".1rem .24rem"
  composer:
    backgroundColor: "{colors.composer}"
    rounded: "{rounded.composer}"
    padding: ".55rem"
  evidence:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink}"
    rounded: "{rounded.radius}"
    padding: "{spacing.panel-padding}"
---

# Design System: Paper Graph

## Overview

**Creative North Star: "The Lab Notebook"**

The transcript sits directly on graphite. Slate margins hold the source index and tools. The source count and selection controls stay visible beside the answer on desktop.

A citation is a small annotation in the line of text. Opening it brings the claim and source forward together. The warm highlight lets the reader find the relevant passage even in a long page of extracted text.

**Key Characteristics**

- Paper-white text on a continuous dark canvas
- Compact source rows and six labeled tool links
- Serif openings and a quiet sans-serif reading column
- A highlighted passage in the tools rail and a raised PDF reader

## Colors

Near-black neutrals carry the hierarchy. Color carries information.

### Primary

Use paper white for text and a cool white for links and solid submit buttons. Blue-gray accents pick out tool icons, quotation rules and citation markers. A brighter blue outline identifies keyboard focus.

### Neutral

Graphite runs through the header and transcript. Slate groups related controls. The lighter tint marks questions and selections. Use the quieter gray for metadata and the stronger control border for editable fields.

### Status and evidence

Ready sources have a selection box. Pair amber processing and warning text with its dark backing where space permits. Use coral for failures and destructive confirmation. Match the active citation number to its gold counterpart above the passage. Use pale text on dark amber for the quotation. The graph distinguishes citations in blue, similarity in blue-gray and manual links in ochre. Match legend strokes to their edges and hold node labels at 13 CSS pixels through zoom changes.

## Typography

Georgia gives page titles and the opening chat prompt a slower cadence. System sans-serif keeps the active topic, controls and paper titles compact. Source identifiers inherit the interface face.

- **Display and introduction** use the two fluid serif sizes. Keep the smaller one for the opening prompt.
- **Topic and pane titles** use semibold type. Workspace pane headings step down to .875rem.
- **Body** paragraphs run to 70ch. Use 1.62 line height for transcript entries and 1.8 for extracted pages, whose container reaches 74ch.
- **Sources** wrap to three lines with full titles available on hover and in the reader. Put bylines and status below the title in the metadata size.

## Layout

A horizontal header pairs the graph mark and product name with Topics and Settings. Standard pages stop at 78rem. Topics places a ruled list beside a creation form, Settings uses two equal columns and Notes gives the editor three shares of the space to the index's one.

The full-width workspace has a 3rem header. Sources spans 15.5–19.7rem and Tools spans 16.875–21rem. Thin rules separate the independent scrolling panes. Center the transcript and composer in a column up to 42.5rem wide. Keep short exchanges together and let long threads scroll above the composer.

| Maximum width | Adaptation |
| --- | --- |
| 65rem | Switch between Sources and Chat while keeping Tools visible. |
| 62rem | Stack graph details below the viewport. |
| 48rem | Switch among three panes. Open the cited passage underneath the chat. Stack Topics, Settings, Notes and the expanded reader columns. |
| 35rem | Stack filters and topic actions. |

## Elevation & Depth

**The Evidence Rule.** Reserve the large shadow for the citation dialog. Keep the transcript flat and separate its margins by tone.

The dialog casts `0 16px 64px #0009` above a `#050608b0` backdrop. Its width stops at 66rem and its contents scroll within the viewport. History uses a bordered menu. Thin rules divide repeated items.

## Shapes

Use small rounded corners on controls, broader curves on panels and a circular send button. The right-aligned question has a tighter lower-right corner (.3rem) and takes up to 85% of the column. The answer returns to the left margin. Tool icons use unfilled paths with round joins and 1.65-unit strokes.

## Components

- **Buttons** use a 2.75rem minimum height for standard actions. Submit turns white on hover, secondary buttons lighten to slate and destructive confirmation uses coral on deep red. Disabled controls retain their labels at 65% opacity.
- **Fields** sit in dark recesses in Settings, topic forms and search. Invalid fields use a coral border. Show the reason alongside the field. Keep the 3px focus outline visible with its 3px offset.
- **Navigation** pairs each tool icon with one short label. Workspace icons measure about 15px within 30px controls, expanding the target to 44px on touch screens.
- **Source rows** align the checkbox beside the title and keep extra actions in the trailing disclosure. Underline the title on hover. Show processing and failure messages under the title.
- **Composer** places the question, scope, model and send control in one row. Move scope and model underneath when the chat pane is 33rem wide or less. Explain a blocked send below the controls.
- **Citations** use inline numbers in Chat. Show the saved quotation, title, page and source navigation alongside the answer. Open the expanded reader for PDF and extracted text. Escape returns to the passage, then to the original citation.

## Do's and Don'ts

### Do:

- **Do** keep a citation beside the claim it supports and return focus to its trigger after inspection.
- **Do** preserve full paper titles and visible source counts in narrow windows.
- **Do** respect reduced motion by removing control transitions.

### Don't:

- **Don't** wrap every answer or source row in a raised card.
- **Don't** use color alone to distinguish readiness, processing and failure.
- **Don't** hide the active source scope inside the conversation menu.
