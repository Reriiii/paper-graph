---
name: Paper Graph
description: A local research notebook for tracing claims back to papers.
colors:
  ink: "#212326"
  muted: "#55595e"
  canvas: "#f5f5f3"
  surface: "#fdfdfc"
  surface-tint: "#edeeec"
  rail: "#1b1c1e"
  rail-active: "#34373b"
  rail-quiet: "#c5c8cb"
  link: "#292e35"
  accent: "#464e56"
  border: "#d9dcd9"
  control-border: "#848a8e"
  brand-highlight: "#e9eae7"
  graph-grid: "#c7ccca"
  focus: "#3a5b80"
  focus-on-dark: "#dce9f8"
  danger: "#932f2c"
  danger-bg: "#faeeea"
  warning: "#714618"
  warning-bg: "#fbf0db"
  cites: "#285784"
  manual: "#964819"
  selected: "#182737"
  highlight: "#ffe6a3"
typography:
  display:
    fontFamily: "Georgia, \"Times New Roman\", serif"
    fontSize: "clamp(2rem, 4vw, 3.35rem)"
    fontWeight: 500
    lineHeight: 1.09
    letterSpacing: "-.035em"
  headline:
    fontSize: "1.45rem"
    lineHeight: 1.2
    letterSpacing: "-.025em"
  title:
    fontSize: "1.075rem"
    lineHeight: 1.2
  body:
    fontFamily: "system-ui, sans-serif"
    lineHeight: 1.55
  label:
    fontSize: ".9rem"
    fontWeight: 600
  button:
    fontWeight: 650
    lineHeight: 1.3
  metadata:
    fontSize: ".875rem"
  status:
    fontSize: ".84rem"
    fontWeight: 700
rounded:
  control: ".5rem"
  panel: ".85rem"
  status: "1rem"
  marker: ".35em"
spacing:
  gutter: "clamp(1rem, 4vw, 3.5rem)"
  gap: "clamp(1rem, 2vw, 1.5rem)"
  panel-padding: "clamp(1rem, 2vw, 1.5rem)"
components:
  button-primary:
    backgroundColor: "{colors.link}"
    textColor: "{colors.surface}"
    typography: "{typography.button}"
    rounded: "{rounded.control}"
    padding: ".5rem .75rem"
  button-primary-hover:
    backgroundColor: "{colors.rail}"
  button-secondary:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.link}"
    typography: "{typography.button}"
    rounded: "{rounded.control}"
    padding: ".5rem .75rem"
  button-danger:
    backgroundColor: "{colors.danger-bg}"
    textColor: "{colors.danger}"
    typography: "{typography.button}"
    rounded: "{rounded.control}"
    padding: ".5rem .75rem"
  input:
    backgroundColor: "{colors.surface}"
    rounded: "{rounded.control}"
    padding: ".5rem .75rem"
  topic-tabs:
    textColor: "{colors.muted}"
    padding: ".5rem .9rem"
  status-ready:
    backgroundColor: "{colors.surface-tint}"
    textColor: "{colors.link}"
    rounded: "{rounded.status}"
    typography: "{typography.status}"
    padding: ".14rem .65rem"
  panel:
    backgroundColor: "{colors.surface}"
    rounded: "{rounded.panel}"
    padding: "{spacing.panel-padding}"
  citation-marker:
    backgroundColor: "{colors.surface-tint}"
    rounded: "{rounded.marker}"
    padding: ".08em .5em"
  citation-reader:
    backgroundColor: "{colors.surface}"
    width: "min(66rem, calc(100% - 2 * var(--gutter)))"
    rounded: "{rounded.panel}"
    padding: "{spacing.panel-padding}"
---

# Design System: Paper Graph

## Overview

**Creative North Star: "The Lab Notebook"**

Paper Graph feels practical, compact, and methodical. A researcher can scan a row for a paper, pause over a finding, and follow its marker to the passage that supports it.

Serif headings mark changes of subject. Thin rules keep related records together, and a dark navigation rail gives the light reading area a steady edge. The citation reader brings the selected claim and the source together so the researcher can compare them in place.

**Key Characteristics:**

- Graphite navigation and Slate accents on a Paper canvas.
- Compact rows with room for long titles and author lists.
- Inline source markers paired with a reader that keeps the cited claim visible.

## Colors

### Primary

- **Graphite** (rail, #1b1c1e) anchors navigation and deepens primary buttons on hover. The active rail item uses rail-active with surface text.
- **Slate** (accent, #464e56) marks the current tab, quoted evidence, and similarity edges. The darker link token carries text links and primary action fills.

### Neutral

- **Paper** (canvas, #f5f5f3) surrounds the brighter surface used for forms, results, and reading panels.
- **Ink** carries headings and body text. Muted text carries authors, timestamps, and hints. Use border for dividers and control-border for editable fields.

### States and evidence

Warnings use amber and failures use red. Pale yellow (#ffe6a3) marks matches in snippets and the selected passage in a paper. Graph citations use blue arrows, similarity uses dashed Slate strokes, and manual connections use brown. Selected nodes and edges darken to #182737.

## Typography

Georgia, Times New Roman, and the generic serif fallback give subjects a distinct voice. System UI sans-serif carries the working text. The hierarchy uses role-specific sizes.

| Role | Treatment and use |
| --- | --- |
| Display | Page and topic names scale from 2rem to 3.35rem at 4vw, weight 500 with 1.09 line height and −0.035em tracking. The Ask introduction uses a smaller serif heading at 1.85rem. |
| Headline and title | Section headings use 1.45rem with −0.025em tracking. Paper and panel titles use 1.075rem. Both use 1.2 line height. |
| Body | Browser base size with 1.55 line height. Paragraphs generally stop at 70ch. Preserve line breaks in paper text. |
| Labels and metadata | Form labels use 0.9rem at 600. Authors and dates use 0.875rem. Topic timestamps use tabular numerals. |

## Layout

The desktop grid gives the rail 13rem. The main column centers within 89rem, including horizontal gutters that grow from 1rem to 3.5rem. Panel padding and gaps share a 1rem to 1.5rem range.

Topics places the creation form beside the list. Library places the intake disclosure above the collection. On wide screens, Ask gives history 12–17rem beside the thread. On narrow screens, a Conversations disclosure sits above the thread and shows the active conversation title.

| Maximum width | Change |
| --- | --- |
| 62rem | The rail narrows to 10.5rem. The graph detail panel stacks below the viewport. |
| 48rem | Navigation moves to the top. Topics, Ask, Notes, and Settings stack. Text fields and selects use 1rem type. |
| 35rem | Topic actions, intake methods, and filters stack. Tabs share available space and can wrap. |

## Elevation & Depth

**The Passage Rule.** Reserve the broad offset shadow for the citation reader. Keep the answer and its surrounding panels flat.

**Shadow Vocabulary** uses `-8px 0 30px #1b1c1e33` at the reader’s left edge. Elsewhere, fine borders and tinted surfaces separate groups. Small shadows inside icons draw details.

## Shapes

Controls use a 0.5rem radius and a one-pixel border. Panels use 0.85rem corners. Rounded status labels use a 1rem radius and a dot in the text color. Citation markers use a tighter 0.35em radius that scales with the adjacent text.

## Components

### Navigation

The dark rail keeps Topics and Settings visible. Topic tabs use a light hover tint and a 3px bottom rule on the current page. The skip link appears on focus. Focus rings use focus-on-dark in the rail and focus elsewhere.

### Buttons and inputs

Submit actions use light text on a dark fill. Secondary actions use a fine border and tint on hover. Delete topic uses the danger pair. Controls have a 2.75rem minimum height and typical padding of 0.5rem by 0.75rem. Disabled fields and buttons use 65% opacity. Invalid fields use a danger border. Button color transitions last 160ms and stop with reduced motion.

### Rows, panels, and disclosures

Topic rows pair a linked name with a paper count, date, and quieter edit and delete actions. Paper rows keep status visible above Manage paper. Add papers starts expanded in an empty library and folds away for an existing collection. Clear filters returns focus to the search field.

### Citations

An inline marker such as S1 opens the same reader as its labeled citation button. Both controls announce the marker, paper title, and page. The dialog places the claim beside the source title, page, and quoted text on wide screens. At 48rem and below, the claim appears above the evidence. The page number sits below the title. Opening the reader focuses Close reader. Closing it or pressing Escape returns focus to the invoking citation. A 45vh frame shows the extracted text at the highlighted passage. A separate link opens the full paper at the passage in a new tab. A removed source retains the saved excerpt and a short explanation.

## Do's and Don'ts

### Do:

- **Do** keep the marker beside the claim and the paper title and page in the citation list.
- **Do** pair status color with text such as “Processing” or “Failed”.
- **Do** preserve the 3px focus outline and its 3px offset on keyboard controls.

### Don't:

- **Don't** add ornamental treatments to the reading area.
- **Don't** give each topic row its own elevated card.
- **Don't** truncate the title or hide the saved excerpt when a source is removed.
