# UI pattern

Use this pattern for every new or changed Streamerz screen. It describes the intended design; existing
screens may still need to be brought into line when they are changed. Follow `PLAN.md` for behavior and
the project rules in `AGENTS.md` for implementation and verification.

## The window

The window is GPUI. Shared controls live in `frontend/src/controls/` and use GPUI Component, the shadcn
family and Lucide.

| Need | Shared block |
|---|---|
| Editable entity lists, singleton settings, selection, filtering and actions | `controls/list.rs` |
| Virtualized tables, cell rendering and matching context menus | `controls/rows.rs` |
| Schema forms and masked secrets | `controls/form.rs` |
| Key combinations in forms and settings | `controls/shortcut.rs` |
| Input, confirmation, choice and report prompts | `controls/prompt.rs` |
| Validation messages | `controls/notice.rs` |
| Connection and file health | `controls/health.rs` |
| Zinc colors, the desktop's look (accent, palette, contrast) and component tokens | `theme.rs` |
| Lucide bodies and brand assets | `assets/lucide.rs`, `frontend/src/assets.rs` |

All dialogs stay inside the window. Pending core prompts belong to `src/core/prompts.rs` and are
answered through the same dispatcher as MCP. Closing the renderer must preserve pending prompts.
Forms send changed field values to the core; validation, wire types and persistence belong to
`src/automation/`. Keep unknown imported fields and unchanged values intact.
Singleton server schemas and their atomic saves live in `src/core/settings.rs`. Settings rows reuse
the same forms and expose Edit in both their buttons and context menus. A displayed settings section
does not allocate a table or search input.

The frontend process is disposable. Pages query core models through inherited pipes, keep selection
by stable IDs and discard responses from a previous page generation. Updates follow core events.
No page may add a refresh timer or start an integration merely to display its state.

## Page

Give each page one clear purpose. Put its main content first, with a short title or column headings where
needed. Keep related controls together and use the same order and names for the same actions across pages.
Use the existing sidebar for navigation. Avoid adding another navigation system for a single feature. A
sidebar item, like a tab, is chosen when the mouse button goes down (the page is read and shown while the
click is still held); buttons that do something act on the click.
The fold button aligns with the page icons. In the folded sidebar, the fold button, moderation shield
and page icons share a centerline.

Use the shared theme (`frontend/src/theme.rs`: zinc, or the desktop's colours when Desktop colours is on) and the controls in `frontend/src/controls/`. Read colours from its helpers, never hard-code them, so a desktop palette, its accent and high contrast reach every screen. Use the muted
text colour for secondary text and `controls/health.rs` for connection state. Use Lucide icons from `assets/lucide.rs` and the
existing brand assets. Don't introduce
local colors, decorative symbols or custom widget styling for one screen.

### An item's own page

When an item has more to it than a dialog holds (an overlay: its preview, settings, tests, files and code),
opening its row (double-click, Enter, the Open button and its menu item) shows the item's page in place of
the list, under the same sidebar entry. A Back button above the title (and Escape, and the mouse's back
button) returns to the list. The title row keeps the item's buttons, which fold together to their icons,
named on hover, when the title and their words don't fit (`page::foldable`); the title truncates before
anything is cut off. Tabs under it switch what is shown,
and the core remembers the tab per item, so Back and a new window find it again. The core gives the page
as a model (the overlay's is `overlay` in the Overlays read, `controls/overlay.rs` draws it), so MCP reads
the same page.

Its tabs show rows (a file, a rule, a made-up event) with a picture or an icon, a line of detail and
their buttons; a row's lesser buttons are their icon only, named on hover (`iconOnly`), and every row has
a right-click menu with all its buttons. Settings and Alerts keep a draft. Show one footer with Edit JSON when available, the unsaved count, Revert and Save. Keep it outside the scrolling fields. Live controls apply at once.

An overlay keeps Test and its destination beside the preview on every tab. Test starts in the editor alone. Explain and confirm live editing before saving a draft and sending later edits and tests to all open pages of the overlay. Keep the destination visible. Place the preview beside the inspector at 960px of content width and above it below that. Start with Transparent and Fit. OBS snapshot is a still taken on request. Refresh snapshot takes another still. Reload reloads the preview page.

## Page frame, spacing and typography

One frame for every page. The numbers live as tokens in `frontend/src/theme.rs`; a screen uses the token,
never a literal. `dev/ui-spacing.py DIR` measures screenshots from `dev/ui-shot.py` against this table.

**Spacing scale** (4px grid, nothing else): `SPACE_XS` 4, `SPACE_SM` 8, `SPACE_MD` 12, `SPACE_LG` 16.
No 1, 2, 3, 5, 6, 10, 11 or 14px gaps between blocks. Icon-to-label gaps inside one control may be 4 or 8.

**Frame** (drawn once, in `app.rs`; pages never add their own outer padding): 16px left and right
(`PAGE_PAD_X`), 16px top (`PAGE_PAD_TOP`), 12px bottom (`PAGE_PAD_BOTTOM`). The scrollbar sits inside the
right padding, so the right gutter is 16px with or without a scrollbar.

**Anatomy**, top to bottom, the same order on every page:

| Part | Look | Gap after it |
|---|---|---|
| Header: icon and title (`controls/page.rs` `header`) | H1, 18/24 bold, strong colour, line under it; page-wide actions (Add, Pause all) at its right | 12 |
| Guide: what the page is for (`page::guide`) | 13/18, quiet; at most two lines | 12 |
| Toolbar: search, filter, "Show" tabs, top buttons | one row, 28px high, 8px between controls | 8 |
| Content: table, tree, cards, labelled rows, chat | fills the rest | 8 |
| Action row under the content (edit, delete, restore...) | one row, 28px high, 8px between buttons | 8 |
| Note under the content (a hint, a scope warning): `notice::note` | 12/16, quiet | none |

Chat is a full-bleed workspace: it has the frame's side and bottom padding but no header.

**Sections** inside a page: heading H2 (15/20 bold, optional icon), 8px under it to its content, and
`SECTION_GAP` (16) between one section and the next. A page with one list uses the page header and has no H2.
A section's own note or hint goes straight under its heading (12px caption, 4px gap), not at the bottom.
Cards in a grid have 12px between them, 16px inside.

**Typography**, five sizes only (`FONT_*`, `LINE_*`):

| Role | Size / line | Weight | Colour |
|---|---|---|---|
| Page title (H1) | 18 / 24 | bold | strong |
| Section title (H2), card title | 15 / 20 | bold | strong |
| Body: labels, cells, buttons, inputs, menu and sidebar items (a sidebar item is 24px high) | 13 / 18 | normal (bold for a name) | default |
| Caption: column heads, hints, notes, chips, status text | 12 / 16 | normal (column heads bold) | quiet |
| Micro: sidebar group labels, tiny badges | 11 / 14 | bold | quiet |

No half sizes (12.5, 13.4, 13.5, 11.5), and no `text_xs`/`text_sm`/`text_lg`. A card's large headline
number is the one other size (22 / 28 bold). Weights are normal and bold only.

**Rows and controls**: a table row is 28px, a header row 24px, a button 28px (26px in a dense row), an input
28px. Padding inside a row or cell is 12px left and right. Label then control rows (forms, settings) are 8px apart,
a labelled group is 16px from the next.
The bordered rows of the connection and settings lists (Servers, Stream Apps) are 28px high with 12px
at the sides, 8px between one row and the next, and buttons of `DENSE_CONTROL_HEIGHT` (26px) so they fit inside the border.

## Building blocks

The UI is modular: a look or behaviour used in more than one place lives in one shared block, and every
screen uses that block instead of styling a widget by hand: the controls in `frontend/src/controls/`
(rows, lists, trees, forms, prompts for dialogs and questions, notices, tabs, health, cards, gallery) and
the shared theme. To change how something looks everywhere, change its module. When a screen needs something
new that others could use, add it to the right module (or a new one) first, then use it.

| Need | Use | Never |
|---|---|---|
| A list of things to add, edit and delete | `list.rs` (`List`: selection, filter, buttons, right-click menu, form dialogs) | a table and buttons wired by hand |
| A table | `rows.rs` (`Rows`: virtualised, one action list for buttons and the right-click menu) | a table of its own |
| A tree (actions, groups, files) | `tree.rs` (`TreePane`: search, button bar, right-click menu, logos) | nested rows drawn by hand |
| A grid of equal buttons under a list or tree | `grid.rs` (`grid`: measures the words, wraps, folds; `List` and `TreePane` use it) | equal-width buttons sized by a guess |
| A page of settings or platforms | `sections.rs` (labelled rows, `"card": true` cards) from a core model | a page laid out by hand |
| A form | `form.rs` (schema fields, placeholders, Browse, secrets with an eye), validated by the core | fields placed by hand, checks in the window |
| Picking one item of a tree with its description | `picker.rs` (`Picker`) | a list with a separate description |
| Picking one item by its picture | `gallery.rs` (`Gallery`) | a dropdown of names |
| Things turned on and off by their picture on a page (face filters) | `tiles` in a section (`controls/tiles.rs`: real buttons with the picture over the name, `on` for the ones in use, a right-click menu) | cards or a grid drawn by hand |
| A dialog | `dialog.rs` (`shell`, `body`, `footer`: header, body, buttons in the footer) | a window of its own |
| A message or a question from the core | `prompt.rs` (`Prompt`), asked through `src/core/prompts.rs` | a dialog the window owns |
| Why something is empty or can't be done | `notice::info`; a validation error inside a form or dialog: `notice::error` | a coloured label |
| A page action that failed | `notice::raise` (a red notification: title, what happened, what to try) | a card on the page |
| A hint or a scope warning under a heading, a toolbar or a button row | `notice::note` (12/16, quiet); a page's own guide: `page::guide` | a text styled by hand |
| A small tag in a row (a lock, a retry time, the default star) | `pill` in `list.rs` (11/14, quiet, 4px padding) | a box drawn by hand |
| A page's "Show" selector, one bordered tray on every page | `tabs.rs` (`bar`) | buttons of its own |
| The inside of a button | `body.rs` (`with_body`: icon and label; without a label, a padding-free square; `filled` for a button that may be primary, whose icon then takes the button's text colour) | an icon and text placed by hand, or a quiet grey icon on a primary button (it vanishes) |
| Loading remote pictures in batches | `images.rs` (`Pictures`: bounded cache, queue or computed set, `"images"` requests) | a per-control image map and request loop |
| Drawing a control's buttons in a footer or header slot | `slot.rs` (`Slot`: weak owner view that repaints with its owner) | a custom button host view per control |
| A picture that changes by itself, many times a second (OBS's picture, sound levels, the ring of a working assistant) | `moving.rs` (`Sprite` for one we draw, `blank` and `paint` for one another program draws) | `with_animation`, or a `notify` for each step: both draw the window |
| A connection's state | `health.rs` (`appearance`) | a coloured label |
| A tooltip on a page's row, line or cell | `tip.rs` (`tip(text, on_page)`, with `on_page` read once per render): hidden when a dialog opened while it waited (a double-click that opens an editor) | `Tooltip::new(..).build` in a closure, which GPUI shows over the dialog |
| Something over or inside another thing that takes clicks (a hover bar, a button in a row), or a floating panel that closes on a press outside | `layer.rs` (`keeps_presses`, `dismiss_layer`), or `occlude` for what is always shown | a press that reaches two things, or an outside check by rectangle |

A section with `"card": true` uses the shared bordered frame, 16px padding and 12px between cards. Use a logo or Lucide icon, a heading and optional Health with the reason on hover. Summary cards keep their headline, chips, lines and footer buttons. Identity and service cards show a name or purpose, a short detail and their own actions below a divider. At 752px of available content width they use two equal columns. Below that they stack. Keep an odd last card one column wide. Cards of labelled rows use the wider layout. A dialog always has one column. Use plain labelled rows for settings.

Scrolling: the wheel scrolls what is under the pointer when it can scroll (a list, a text view), else the
page. Keep the thumb visible whenever content overflows, including horizontal mixer strips and zoomed canvases. A list that has nothing to scroll passes the wheel on. A page never has blank room to scroll into.

Click order: a press goes to the topmost thing under the pointer, and only to it. A button in a row acts
alone: the row isn't also picked, and a quick second press never also opens the row's editor. What floats
over something else takes its own presses: always shown (a pill over a list, a popup, a panel) it uses
`occlude`, so nothing under it is hovered or pressed; shown only on hover (a line's actions over the sender's
name) it uses `keeps_presses`, since `occlude` would hide it. A floating panel closes on a press outside
through `dismiss_layer`, never by its own rectangle: its menus can hang past its edge and still take their
clicks. A dropdown at the foot of a panel opens upward, inside it. The right button still reaches the row,
for its menu.

Dialogs: always inside the app's window, in its middle, over the window dimmed (no window of their own:
those land anywhere on Wayland and tiling desktops, and could be opened twice). Only one can be in front:
nothing behind it takes clicks, the wheel or keys until it closes. Every dialog has the same three parts,
from `controls/dialog.rs`:

- **Header** (`dialog::shell`): the title, 13px bold, with the close button (X, and Escape, cancel) at its
  right, and a line under it. `shell` also centres the dialog, sets its width and gives it its shadow.
- **Body** (`dialog::body`): the contents, inset from the edges (16px at the sides). It has only 4px of
  vertical padding because the toolkit already adds 8px above and below it, which makes 12px between the body
  and the lines of the header and footer. A long one scrolls; the header and footer stay put.
- **Footer** (`dialog::footer`): the buttons, under a line. The main ones (OK, Cancel, Delete) sit at the
  right, the main action last; one that stands apart (Edit JSON) sits at the left. A dialog that only shows
  something gets a Close button there (`dialog::close_footer`). Buttons never go in the body.

Every Cancel or Close button closes through `dialog::dismiss`, as the X and Escape do: the dialog's
`on_cancel` runs, so the page that opened it knows it closed and can open it again. Never call
`window.close_dialog` from a Cancel or Close button.

Enter does the dialog's main action, as clicking its last footer button would: a form saves (a multi-line
box keeps Enter for a new line), the channel finder takes the pick, a prompt answers. Enter on a focused
footer button presses that button. The dialog stays open until the core answers. `shell` makes Enter do
nothing on its own, so a dialog without a main action for Enter never closes unanswered.

A form or a prompt hands its buttons to the footer (`Form::buttons_view`, `Prompt::buttons_view`). The user
card is the one dialog with a header of its own: its banner (picture, name, account age, open and close).

Forms focus their primary text field, or their first empty visible text field. Commands and Reply lead
command creation. Related advanced fields use shared collapsible sections; nondefault permissions and
matching start expanded. Collapsing a section never discards its values. New timers and templates offer
Save draft and Create and enable explicitly, using core-provided validated field changes. Edit JSON
remains one button away and saves its explicit values. Long translated footer groups wrap together.

Motion: dialogs, menus and popovers move as the toolkit's components do (short, eased out, events still
handled), and nothing moves when Animations is off in Settings or with the memory saver (the window asks
the toolkit to reduce motion). Never add a timer of your own for it. A focus ring shows only
when the keyboard moved the focus, never after a click, and always fits inside its control. A menu marks
only the row under the mouse; off every row, none is marked.

Menus: a rounded panel with a quiet border, roomy rows, a Lucide icon per item when any has one (a tick for
toggles and a dropdown's current choice), dividing lines between groups, greyed items that can't be picked.
They take the mouse and the keyboard: arrows, Home, End, Enter, Space, Escape, and first letters. From the
keyboard they open on the focused control; a dropdown opens under its control (above it when there is no
room) and lines up with its right edge when it would leave the window.

### What moves by itself

GPUI draws the whole window for any change in it, which costs milliseconds of processor and of the graphics card.
So what changes many times a second isn't drawn by the window (`controls/moving.rs`, and `crates/streamerz-live`,
which GPUI's renderers ask how to show it):

- On Wayland its image is a surface of its own, and a new picture is one message to the desktop. The window draws
  nothing. One that covers all of its box (OBS's picture, the meters, the Ask AI ring) goes under the window, seen
  through a hole in it, so menus and dialogs stay over it. A see-through one (an animated emote, the overlay editor's
  preview) goes over the window, and the mouse goes through it. All the small ones share one surface, as each costs the
  desktop its own work. While a menu or a dialog covers it, or it is faded, grey or round, the window draws it instead.
- On X11 and Windows the image's texture changes in place, and the window presents the scene it already has: nothing
  is laid out, built or shaped again.

Rules: paint it once and change it with `Sprite::show`, `moving::play` (frames known beforehand) or
`moving::Newest` (pictures that come in). Make the next picture only once the last was `seen`: a hidden window sees
none, so it costs nothing there. Cover every pixel, or say `see_through`. With reduced motion it stands still. `STREAMERZ_NO_PLANES=1` turns the surfaces off, to compare.

What comes in a stream is drawn in groups, with `controls/reads.rs`: one read at a time, then a short rest (`WORDS`
for an answer being written, `LINES` for a chat). Draw only for what shows: lines a chat holds under the mouse are
counted once a second. The caret stops blinking 5 seconds after the last key.

A page nobody touches draws nothing at all. `dev/ui-smoke.py` counts the draws of every page (`frames` of the MCP `ui`
tool) and fails on one that goes on.

## Lists and actions

Use `Rows` (`controls/rows.rs`) for lists, with column titles when columns need names. Make each row easy to
scan: put its identifying value first and keep secondary details brief. Show what a row is, not only its
name: the core's model says how each cell draws, and the MCP and Stream Apps pages show the pattern:

| Cell | Holds | For |
|---|---|---|
| `true` or `false` | a switch | the row's on/off flag, turned in place (a click or Space); first column |
| `{"brand", "text"}` | a logo and a name | what the row is (an app's logo and its name) |
| `{"icon", "text"}` | a Lucide icon and text | what the row is, or a quiet detail (every 5 s, Moderators) |
| `{"health", "text"}` | a state in its colour and icon | a live state (Connected, Found, Not found) |
| `{"platforms": [...]}` | platform logos | the platforms something applies to |
| a string | text | anything else, ending in an ellipsis (whole on hover) when it doesn't fit |

A list of things that can be turned off gives each row a switch (and dims the row when off) instead of
writing "disabled" in a column. A list of connections shows each one's live state and connects or
disconnects the selected one, not only all of them. Give an empty list a useful hint that
explains what belongs there or how to add it. Use search when it helps users find items in a long list.

Put related actions together in the list's button rows (`controls/list.rs`), which fill the available width.
They are a grid (`controls/grid.rs`) that measures its longest label: when the page's columns can't hold it
whole, it takes fewer, evenly filled, on up to three lines (more if the page asks for more), and past that
folds to icons. A label is never cut. A grid folds as one: every button
shows its words, or every one only its icon, never a mix. Keep each button's label on the widget when
it shows only an icon, keep any explanation tooltip while folded, and dim both its text and icon when
unavailable. Related actions in the same grid need distinct icons when their meaning differs.
Every cell of a grid is as wide as the others, on every row.
A list with more actions than two rows hold (Overlays) splits them instead of stacking rows: what starts or
brings something in (New, Import, Examples) goes on the line above the list, at the right of the search,
with its words, as many as fit, the main one first (`"top": true`, `"headerTop": true` beside the page's
title when the search needs the line; `"iconOnly": true` for the ones every page has, such as Guide and Refresh;
`"primary": true` for the one main action), and what is done with the selected row is a strip on one
line under the list (`"strip": true`), with what deletes standing apart at the right. A strip names its
buttons from the first on, as many as fit, and shows the rest as icons, each named on hover and in the
right-click menu: put what is done most first. Merge buttons that are the same step for different rows into one.
An action on a selection must operate on that selection; make unavailable actions clearly unavailable.
Every actionable list or tree must offer the same actions in its right-click menu: `Rows` and `TreePane`
build it from the same action list as their buttons. The Menu key and Shift+F10 open the same menu from the
keyboard. Lists and trees show their selection the same way: a soft zinc fill, ringed while the list has
keyboard focus. Unavailable items use the theme's muted colour (`theme::quiet`), never a hard-coded grey.

Use `notice::empty` for a page with nothing to display. Center its Lucide icon, short title, one line of help
and wrapping actions together. Omit the title when the page already names the list or tree. Keep filtered
results and inline notices in place. Empty Chat keeps Options, moderator setup and global quick actions.
Show the view picker when there are channels, Message all when connected and Clear when there are lines.

A truly empty list or tree shows its explanation beside enabled creation actions, without table headers,
an empty frame or disabled selection buttons. A section with a plus in its heading (Stream Apps, Files,
Servers) shows Add with its words in the middle instead while it is empty. A page or section that needs a
login first says so and offers Accounts alone (`pages::accounts_button`), never a Refresh that can't work. A filtered-empty list retains its structure and Clear
search route. Actions hides the inactive editor until an action is selected. New, Templates and Import
remain visible in the empty state. Common operations retain words by wrapping before folding to icons.

Responsive columns may declare a priority (zero always stays visible). Secondary values that would be
unreadable move into persistent selected-row details, accessible from the keyboard as well as the mouse.
Compute layout on model or width changes. A Show selector uses the shared segmented tabs; long translated
groups wrap as units. Settings inlines the same Chat and notification controls used by their other entry
points, with related version and update controls together. Save is a compact manual retry while changes
save automatically; failures retain a visible error and retry path.
Settings search matches labels and explanations, including the formerly nested Chat and notification
controls. Filtering never changes their values.
Keep action names and icons consistent between the buttons and menu.

Show a switched off item (a trigger or sub-action) with dimmed text and the Lucide `power-off` icon, never
a text tag and never red (red is for errors). In `Rows` a row with `"enabled": false` draws that way; in a
tree set the `power-off` icon on the item. The icon's tooltip says "disabled".

Triggers and sub-actions wear an icon: the logo of their service, else a Lucide icon chosen by their title.
An action's row says what starts it and what it runs: its first trigger's logo or icon (a dashed circle when
nothing starts it), its name, its count of sub-actions in quiet text at the right, and on hover the triggers
that run it. A switched off action is dimmed with `power-off` at the right, like a trigger.

### Grouped tables

Rows and List share one table for flat and grouped views. A group takes one 28px row with a chevron, icon, bold name, count and available actions. Keep group controls out of item selection. Clicking the band folds it. Every action also appears in its menu. Show a switch for a uniform group and an explicit action for a mixed group. Explain what a bulk change affects.

The Actions tree draws its groups the same way, in the same order: chevron, the group's picture (else a folder), bold name, count, then pills such as Template, and the switch and the menu button at the right; its actions keep their switch at the left, as a table's rows do. A command or timer group named after an action group wears that group's picture and pills.

Hide the repeated Group column while grouped. Put Ungrouped last. Search opens matching groups temporarily and shows the match count. Keep folds and column order by stable ID in the core. Actions uses the same fold preferences in its tree. Overlay packs and action groups keep their own operations.

A leading switch stays at the left under a power icon named Enabled. Drag data headings to reorder columns. Show the insertion point. The header menu also moves columns and resets their order. Keep hidden columns in their saved slots and preserve sorting by key.

## Trees and pickers

A tree looks like shadcn's file tree: a chevron on groups (right when closed, down when open), no connector
lines, a rounded zinc selection, and an icon on every node. A group wears the logo of its platform or app
when `pick_icons::logo` has one (a node's `logo`, drawn in its own colours), else a Lucide icon chosen by name
in `automation/pick_icons.rs`; an item wears the Lucide icon its title's words name, else its group's. Clicking
a group opens or closes it. The trigger and sub-action picker (`controls/picker.rs`) is the model: search
with an icon, Expand all and Collapse all beside it (`Options::fold_buttons`), the tree on the left and the
selection's icon or logo, path (muted), description and, for a trigger, the values it gives the action on
the right (under the tree on a narrow window), with a hint there while nothing is picked. Cancel and OK are
the dialog's footer. A search box in a column keeps its own height; only beside a title does it take the
rest of the row.

## Action groups

Keep actions, group controls, triggers, and sub-actions together on the Actions page. The group tree
shows optional user-supplied images next to group names. Group actions are available from the button
grid and the tree's context menu. The grid folds to icons when space is limited, with the action name
available as a tooltip. Deleting a group confirms that actions become ungrouped and its settings, files and icon are removed.

An overlay is not a group: one with no actions appears only on the Overlays page. A group of actions with
the name of an overlay is connected to it, and both pages say so with a `link` icon (a chain): at the
right of the group's row in the tree (a row's `note`), and in the Overlays table's Connected actions
column with what the group holds. Deleting a connected group asks its own question (a row's `confirm`,
by button id, replaces the button's): it names the overlay and says it stays. The Overlays page has
Connect to actions (a form: a new group of the overlay's name, or one of the groups that have no
overlay) and Disconnect.

Group settings is one dialog: a table of settings (label, value, type) with the standard button grid
(Change value, Add, Edit and Delete setting, Files, Commands and timers). A value is typed by its
kind: a time takes `h:mm:ss`, an on or off setting asks for yes or no.

Keep the Actions tree and its trigger/sub-action editor visible together. Below 860px of content
width, stack the existing panes, with about one third of the height for the action tree. Use compact,
scrollable trigger rows to keep the sub-action editor usable. Preserve selection and filters on resize.

Templates follows Actions in Automation. Installed and Library use the shared list with segmented tabs,
header creation actions (`Import`, `Create template`), a full-width table above selected details, and
the same actions in the menu. Configure edits values. Edit template changes the definition. Show
requirements with Health and offer a direct setup action. Use a switch for runnable templates and retain
individual member choices. Keep page-only overlays out of the Actions tree. On narrow windows, Actions
header secondary buttons fold to icons with tooltips so the page title stays readable.

Show template actions reveals only hidden groups that allow inspection. Count groups. Inspect actions opens
and focuses one group. Preserve linked overlay indicators. Protected entries expose only allowed controls.
Uninstall names everything it removes and preserves shared items. Authoring uses Details, Settings, Preview
and Checks in one dialog. Preview has no side effects. Export uses saved defaults.

## Forms and dialogs

Use `dialog::shell`, `dialog::body`, `dialog::footer` and the form helpers in `controls/form.rs`.
Group fields by task, label them clearly and put common fields before advanced options. Use placeholders as
examples or hints, not as the only label. Keep the user's entries when validation fails and explain what
needs to be fixed. Cancel or closing a dialog must leave the original values unchanged.

For a check or a preview, use a report prompt. Start with a short summary, then group the results by
task. Each row has a Health state or a Lucide icon, a label and optional detail. Use checkboxes for steps
only the user can verify. Explain any blocked action in the report and keep it disabled in the footer.

For a selection prompt, show each item with its detail and keep the main action in the footer.
A checklist requires at least one enabled item. Explain unavailable items above the list. For online
backups, show plan usage and retention, with Download and Delete on each copy and in its context menu.
Confirm deletion with the date and size of the copy. A secret prompt starts empty, stays masked and
accepts its value only through the private renderer ticket. Public prompt reads omit the ticket and value.

For a form with many optional fields, use tabs to separate the main task, rules and replies. Keep the
buttons visible and let each tab scroll when needed. When a value accepts expressions, offer common
values in an editable choice so selecting a value is easy and expressions remain available. Preserve an
unchanged value and its stored type.

Keep a page for what is happening and what can be done to it; put a form (starting a poll, a
prediction) in a dialog its button opens, with the action's own name on its main button (Start poll, not
OK). Ask the least: one field per thing asked, its icon and hint saying what goes in it, and more fields
only as they're needed (a list of answers shows two, then one more as the last is filled). Show choices
with their logos or icons, and grey out with a reason what can't be picked now. A platform picker uses
the shared select. Put the platform logo to the left of the name in both the selected value and the menu.

For a shortcut, show one keyboard button with the current combination or Record shortcut. A click takes
the next key with its held modifiers, before dialog or app commands, and swallows its repeats until it is
let go. Escape, clicking away and losing focus cancel. Keep Clear and a searchable manual list beside it.
When a key cannot be identified, leave the previous value alone and explain how to pick it. A pair of
fields keeps its original edit indexes.

A value is set with the control made for it, never typed in a code: a colour is picked (the field's widget
`color`: a swatch that opens a palette and sliders for hue, saturation, lightness and opacity, with the
`#rrggbb` beside it; a swatch under the pointer is only a preview, shown beside the saved colour, and
only a click picks it, so closing the palette keeps the saved one), a number with two ends is dragged (`slider`, with `min`, `max` and `step`, its value
beside it). A long form is split by headings: a field's `section` draws a quiet heading with a rule above
it, for the fields from there on. What a field is for (`tip`) shows when the pointer rests on its label.
A font is picked from the ones installed (`font`: a list that narrows as its name is typed, starting with
the system's, each name drawn in its own font, the chosen one too). A field that only matters with another one's value is shown only then (`showIf`: the other
field's place and the value that calls for it), so a form shows what applies and nothing else.
A few on or off choices about one thing are a line of check boxes (`checks`, each with its logo: the
platforms), and their value is the list of the ticked ones. A file is picked from a list of the ones
there, with Other to type a path or an address and Browse beside it (`choices` with `other` and
`browse`). Rows of a few columns are typed a row a line, the cells between bars, with the columns named in
the empty box and on the label's tip; a mistake is said with its line and column.
A group's settings get these from what its maker declared (`color`, `slider`, `lines`, `font`, `file`,
`platforms`, `action`, `list`, `section`, `showIf`).
Values people often want are one click away under a box (`presets`: Today, In 15 minutes, `5m`), and a
value typed from now (`+15m`) goes back in the box as the day and time it became. A value made of a few
small ones (a place, a size, a text style, a sound) is one field of parts (`parts`): each part a control
with a quiet caption over it, on the lines its maker gave, its value the parts by key. A place on the page
is picked on a 3 by 3 grid (`anchor`), a range is a slider with two handles (`range`), a percent shows its
%, a gradient draws a bar with its colors, a size keeps its ratio while Keep ratio is ticked, and code is a
tall box in a fixed-width font (`code`). Many short check boxes (kinds of events, each with its icon) go in
as many columns as fit. A button in a form (`button`, with `press`) does one thing at once and says what it
did in a notification; Play of a sound sends the form's value as it is, not the saved one. A form on a
page (`tall`) takes the page's height instead of a dialog's.

A label that says what an empty value means (`Gift (blank: any gift)`, `Max coins (0: no limit)`) shows its
name only, with the meaning in the empty box (`Any gift`). A form's `notes` are quiet lines with an info icon
(`notice::info`): why a list is empty, what a trigger gives the action. A field that names something found on
a connection takes typed text too; its list shows only once something was found, and can be searched. A
thing people know by its picture (TikTok's gifts) is picked with `controls/gallery.rs`: the field shows the
chosen picture, name and a quiet detail (its price), and opens a searchable grid with "any" first, the
details on hover and a reload icon beside the search (its tip says what it does). Ids stay out of sight
(Edit JSON has them); the list loads by itself when the form opens without one, and its pictures are
asked for only as their rows scroll into view.

A form field can carry a `placeholder` (an example, shown in the empty box) and `browse` (`"file"` or
`"image"`): a Browse button beside the box opens the system's file dialog, and an image shows under the box
once the path is a file. A field that doesn't apply to what was picked is `hidden`.

Prefer forms and tables for ordinary editing. When raw data is useful, provide JSON one button away with
the existing editor. Ask for confirmation before an irreversible destructive action, with text that names
what will be affected. Use the existing date and time formatting helpers for displayed values.

Automation editors use the built-in Streamerz reference for summaries, field explanations and Help.
An event with no settings shows its behavior and available values, rather than opening JSON. Types
kept only for compatibility are preserved on import, explained in Help, and omitted from the ordinary
add picker. Help is also available from selected-item buttons and context menus.

Offer Insert value on expression-capable inputs. Name common values such as Sender name and Command
input; explain that some depend on the event or branch. Durations accept human units and retain the
wire format. An unchanged field retains its original type, missing key and unknown imported data.
Imported options that the engine ignores are available through JSON, not ordinary controls.

Detected selectors show names and save identities, distinguishing duplicates and preserving an
unavailable saved selection. Catalog loading, empty, failure and unavailable states are separate.
Refresh and result updates use connection/UI events, with no idle poll. Matching previews run no
actions; actual test execution is labeled separately. History reports observed failures and skipped
steps, and never treats completion alone as proof of remote delivery.

## Text and states

Write short, natural English and translate all UI text through `i18n::tr` and the locale files. Name the
object or action instead of relying on an icon or color alone. Show useful empty, loading, error and
connection states when they apply; an error should say what happened and, when possible, what to do next.
Keep disabled integrations inactive, as required by the project rules.

Keep filter fields and toolbar actions inside narrow pages. Let search take the remaining width;
stack navigation and actions when one row cannot fit. Nothing is ever cut off, in any language: a row of
buttons wraps to a second line instead of running past its dialog or card, a row's buttons go under its
text before squeezing the text, and a button with words is as wide as its label needs (`min_w`, never a
fixed `w`; only icon buttons are fixed). A label that can't grow truncates with an ellipsis and has a
tooltip. A chat with no configured channel offers
Accounts in its empty state. When chat history is off, disable sending controls with an explanation.
The Polls page shows what runs (a poll, a prediction) with what can be done to it, and a status line
saying which accounts are ready; New poll and New prediction open their forms in dialogs. It keeps
locked predictions available for resolution and distinguishes an unknown result from confirmed success
or failure. Stream names live platforms and shows their cards first. Use a shared empty block before setup.
Group disconnected platforms under one Accounts action and keep Open YouTube Studio available.
Read-only stream cards show Accounts and any usable external actions, including YouTube Studio.
Omit controls reserved for the owner. Keep the explanation even when the card shows Live.
Show stream titles as one paragraph. Label any suggested emoji from matching titles. The original
title stays unchanged in forms and requests.
Cards show the platform, Health state, title, category and tags, details, then wrapping actions aligned
at the bottom. Explain unavailable actions once in the card and on hover. A known live state stays visible
even for read-only accounts. Offer Edit stream and Run ad at the top when available, with targets picked with logo check boxes
that grey out with the reason on hover; a card's Edit opens a form with only the fields that platform takes.
An empty field keeps what is there. A chat view with no chat set up (Side by side too) shows the same note.
Both empty Chat layouts offer Accounts and, in the automation workspace, Quick Configure.

YouTube offers Create broadcast even when there is no upcoming stream. The form sets the title,
description, visibility, audience, optional local start time and whether to stop when the encoder stops.
The current or next broadcast can link a reusable stream key. Go live confirms the broadcast's title and
visibility and checks that YouTube is receiving video. Open YouTube Studio is available for other channels.

A stream ending and a chat disconnecting are separate states. A stream end gets a desktop notification
and leaves an available chat usable. For a disconnected chat, hide its messages and replace the composer
with a compact disconnected state and reconnect and hide actions; keep its history in memory. In a combined chat, keep other chats
usable and identify disconnected platforms in the notice.

The Chat toolbar's shield connects and disconnects optional moderator tabs. Its tooltip shows each feed's
status. Setup explains what the
extension reads and shows how to load it into Chrome or Edge and connect a signed-in moderator tab.
Twitch raid highlights belong on their exact message. YouTube held messages belong with the other
moderator cards at the top of chat, in the YouTube column or combined view. Approve uses the connected
tab. Ban asks for confirmation and uses the YouTube account connected in Streamerz.

A line's moderation is the same on its hover bar, its right-click menu and the user card, and only what
our role allows on that platform is offered. Each platform keeps its own words and icons: on TikTok a
timeout is Mute (a volume-x icon, TikTok's own durations, "Until the live ends" last) and a ban is Block;
the card lifts them with Unmute, and with Unban on Twitch and Kick, where Twitch also has Warn (asks for the
reason). Durations are a submenu with the
action's icon.

Quick actions appear in the Chat toolbar, user card, message or event when an enabled action opts
into that location. The message and event menus use the selected line for their arguments.

Chat emote suggestions reuse the composer popup and show a thumbnail beside each name. A colon
followed by at least two letters opens the popup. Tab completes a bare emote name and cycles through
matches. An emote's hover preview shows its name and source under the picture.

Active chat restrictions appear above the composer. Name the platform when more than one chat is shown,
and include the slow mode interval when it is known. Hide the indicator when the mode is off or its chat
is disconnected.

## Set it up for the user

Streamerz configures everything it can itself, so setting something up takes the fewest clicks: it finds
what's installed (browsers, apps), reads what's already set up, fills in what it knows, and moves on by
itself when a step is done. When the setting lives in another program (a browser's extensions, another
app's settings), it asks first: one button that says what it will do, and a note explaining all of it
(what it writes, where, what it opens). The steps only the user can take there are shown in order, and
each is ticked off as it happens. Never change another program's files or settings behind the user's back.

Quick Configure opens on the first interactive launch of a new profile. It stays available in App, Settings and empty
Chat. Keep Guided setup and Set up with AI visible above the scrolling steps. Expand one task at a time. Let people
skip steps and return without losing changes. Show what was found separately from what works. Review every external
change by destination before applying it. Check selected services on demand and on relevant events. Finishing setup
never requires a connection. The first step asks what the person uses: one switch per line, all off in a new profile.
What is off leaves every page and menu, and Settings > Modules turns it on again.

A connection that is trying again by itself says "Reconnecting" with the busy Health, the same in the status line, its
page and its heading. Only one that needs a person shows its reason. While another program blocks a change (OBS is open),
say so first and offer only Check again and Cancel, then ask about the change.

In the model, a step's heading and its lines are `"kind": "connection"` sections: the open step has `about` and its
lines (`"indent": true`, the buttons of the page that owns them, with their `domain`), and a footer line
(`"end": true`) with Skip step and Continue; a closed step shows only its state and Review. The page's own
`buttons` go in its header, the one with `"place": "toolbar"` beside the tabs, and `guide` above the tabs. A button
with `go` and `"act": true` tells the core, then leaves the page (`go: "back"` returns to the page before).

## Accounts and integrations

Accounts shows Twitch, YouTube, Kick, TikTok and Streamerz in the shared tabs. Keep each name and Health visible. Drop the leading logos together before wrapping tabs. Show one unlock notice above the tabs when saved logins are locked. Keep connection state, Connect or Disconnect, the labelled Autostart switch and Settings together. Put login actions on the identity they affect. Show the watched channel and the user's role together. Reading chat can work while signed out. TikTok pairs Channel to read with Browser account. Streamerz holds sign-in, backups and packs.

Integrations groups Music, Donations & alerts and Webhooks. All shows the groups in that order. Search narrows the current tab and keeps matching cards whole. Each service shows its purpose, current state and next action. Show the chosen sign-in method. Open first-time Streamlabs and StreamElements setup on the local token option while public sign-in is unavailable. Keep local app and token options visible in Settings. Show inbound URLs in Rows with one shared HTTP server state. Copy the complete URL for the chosen service. Ready means the local server is listening. Remote delivery needs a reachable address.

Wrap controls under their subject before clipping text. Keep switch and label together. Use the same buttons for context menus. Reads and filters never start a connection. Check both pages with long translated labels, missing credentials and active connections.

## Browser accounts

When an integration uses a browser extension as its account, show one Browser account block with the
shared Health state and Set up action. Do not also show independent account or bot logins. Distinguish
extension unavailable, page loading, login required and account ready. Disable sending while the account
is unavailable. Setup lists the Chromium and Firefox browsers found (and whether the extension is in them). Set up on a
Chromium one writes the extension, copies its folder and opens a setup tab in that browser's existing window
(closing itself once connected); on a Firefox one it downloads the signed add-on of the pinned version and
opens it beside the setup tab, so Firefox asks to add it. An extension refused for its version says which
side to update; the steps then tick themselves off, and Log in opens once the extension connects. It
offers Log in for the one explicit sign-in window; ordinary requests must not open helper tabs or windows.
A channel picker shows search failures plainly and still accepts a pasted handle or link.

Installation evidence and connection state are separate. List detected copies with their version,
profile, enabled/disabled state and whether a local copy uses another folder. Unreadable metadata means
verification is unavailable, not that the extension is absent. Distinguish an authenticated socket,
TikTok account loading, login needed, pairing refusal and protocol incompatibility. Show the running
extension's actual version independently of the bundled version. Explicit re-pairing overrides defaults
from an unpacked copy. Browser-scoped setup actions may sit beside the browser they affect; dialog-wide
Cancel, Close and commit actions stay in the footer. No setup or diagnostic read changes browser profiles.

## Stream Studio, floating Assistant bubble, Command Palette and Overlay Generator (1.16.0)

- **Command Palette (`Ctrl+K`)**: global modal over the root window bound through a lazy root `FocusHandle`.
  Searches pages, actions, connections, overlays and quick tools from `core::command_palette` and restores
  root focus on close.
- **Ask AI** is off by default. When enabled, the cached launcher in `controls/assistant/` follows core
  events even with the chat closed. While it works a ring turns around the button; a question, a result, a
  failure or a wait takes the sparkle's place with an icon and a border in its colour, never a dot over it.
  Clear the result when the chat is visible and active. Asked for while it is off, a dialog offers to turn it
  on right there and goes on with what was asked: never a notice that it is off. Drag the button at least 5 px to move it.
  At rest it is docked in the bottom bar (`ask-ai-room` keeps its place), so it never covers a page's buttons; dropped on the
  bar it docks again. Nothing else may float over a page at rest.
  Keep the floating chat clear of the button and status bar. Drag the free edges or far corner to resize,
  save on release and double-click a handle to reset. The Assistant tab in AI & MCP hides the launcher
  and fills the tab with the same chat. Show the switch there when off. Keep settings on Agents.
  Start with a greeting, up to three page suggestions and Open recipes. Keep history in the header.
  While a turn runs, the last line moves and says what the agent does now and for how long
  (`controls/assistant/live.rs`). Say when nothing was heard for 20 seconds, and that it may be stuck after 90.
  Never show wire data (`null`, JSON) in a card.
  The composer holds a page chip with Inspect in its menu, an optional recipe chip, the draft and one
  row for model, effort when available, permissions and Send or Stop. The models open above the message
  box: agents on a rail at the left, one agent's models with their exact versions, and the thinking levels of the
  model in use at the right (below when narrow). Group recipes by category. A slash in an empty draft opens recipes. Keep edit and delete actions in
  More and the right-click menu. Show the operation, effects, expandable fields and approval choices
  in place of the composer. Size the question to its contents, with long details scrolling above the
  buttons. Show each result once. Fold finished calls and follow a streaming answer only at the end.
  Words and calls stay in the order they happened. End a request with its card (`ending.rs`): each change opens its
  row and has its own Undo. A reader who scrolled up stays there, with a button to the latest. Popovers never
  cover the message box. From 860 px the workspace has a column of chats and text stays 780 px wide at most.
- **Tabs in groups** (`controls/tabs.rs`): with more than about eight sections, give each option a `group` and the
  model its `groups`. The groups (platforms) are the first bar and the chosen one's sections the second, with short
  names that don't repeat the group.
- **Empty lists** show their page's icon, the main action first, and no Refresh on a page that follows by itself
  (`notEmpty`). A column that no row uses is left out. Say spans as `20 min`, not `1200 s`.
- **OBS Stream Studio**: lives on the Stream page with a single compact 40 px top bar switching between
  `OBS Studio` and `Live Manager`. Each canvas on screen (main, and the Aitum Vertical canvas in `9:16` or
  `Dual`) is shown one of two ways, picked in the preview menu at the context bar's right (saved in
  `window.studioView`). Start with both available canvases side by side, sharing width in proportion
  to their aspect ratios. A scene name inspects that scene on its own canvas. The play button switches the output. Keep the active canvas for edits. At narrow widths shorten ratio labels
  and stack the mixer below the lists. Keep Add visible. Filters offers a preset even on a layer
  without filters, and warns that the change applies to the source in every scene.
  OBS's own picture is the default: shared by the Streamerz module, and never leaving the graphics card where it
  can (Linux), else screenshots at 5 a second. Nothing that can cost OBS more is ever chosen for the user.
  One line over the stage says when the module is missing or older than the page needs, with its button and an X
  that hides it for good. While pictures show, OBS's own count of late frames is read every 3 seconds
  (`core/obs_studio/strain.rs`): when OBS falls behind they slow down in steps, then pause on the last one, the
  same line says so, and they come back once OBS kept up.
  The drawn view draws each layer itself where OBS puts it (crop and
  bounds included): picture files on this computer (PNG, JPEG, GIF and WebP, animated ones played on the
  shared picture clock) decoded at the size they are drawn within 16 MB each, texts with their font, size,
  colours and alignment, colour sources as fills. Local videos, local HTML pages and Streamerz overlays can be drawn
  by one muted, hidden browser shared by the visible layers: off until picked in the menu, which says what it costs
  (other websites are another choice there).
  The layers it still can't draw (cameras, nested scenes) show one OBS still by default, and game,
  window and screen captures a placeholder card; the rate is set for all of them in the menu, or per
  layer from its More and right-click menus (One still, a rate, or Placeholder), and any layer can show a
  picture file chosen for the preview instead. The raw feed shows OBS's picture of the whole scene
  instead, at 1 to 30 a second and low, normal or high quality (640, 1280 or 1920 px).
  Each visible canvas gets its own Scenes and Sources lists with New scene and Add source underneath.
  Stack the pairs on smaller screens. Keep their selections independent. New scenes open for inspection.
  Adding a source changes the inspected scene immediately, including when that scene is live.
  Reuse existing inputs by identity. Label shared source changes before applying them.
  Enter opens properties or inspects the selected scene. F2 renames. Delete asks for confirmation.
  Keep the program, preview and last scene protected. Linked scenes on a vertical scene lets several
  main scenes select it when they go live. Show Save in OBS for links still held by Streamerz
  when the module can transfer them. Keep Plugin Doctor available offline. Offer the same
  module setup in Linked scenes and Source performance when needed. Review the destination
  and backups in the window. Distinguish installed files from a verified running module.
  Keep FPS and per-source measurements inside Source performance. Measure on demand.
  A Streamerz overlay layer has Settings, Controls and a Quick controls menu
  with its toggles and buttons. OBS's picture and the sound levels are painted in layers
  of their own, under and over the page (`stream/live.rs`), and the page is shown as last drawn meanwhile
  (`page_body` in `app.rs`, also behind an open Ask AI chat): anything new that moves by itself goes there,
  since a redraw inside the page draws all of it again. What moves is an image of `moving.rs` (see "What moves by
  itself"). One picture is asked per canvas or layer at a time, only while the stage is on screen. The
  layers sit on it as outlines: the hovered one thin, the selected one with its 8 handles (drag, resize,
  Alt-drag crop, magnetic snapping, zoom/fit, right-click menu). Until a picture comes (or when OBS can't
  give one, or a layer is rotated) a layer is drawn from the layout. Under the stage one
  context bar, as OBS has it: the selected layer's name, Transform, Refresh (browser sources), Play, Pause
  and Restart (media), Cutout, Filters, and for a Streamerz overlay its Settings and Controls (its own
  forms, in dialogs) and Edit overlay, and More; the preview menu, zoom, fit, snapping and
  refresh at its right, and Test on a Streamerz overlay layer (OBS reloads it first when no page of it is
  open). Arrow keys move the selected layer by 1 px (Shift: 10); presses made while one move is on its way
  are added up into the next. Below 1000 px it takes two rows (canvases and view first). Failed studio
  actions are red notifications, never a card above the stage. With the window in the background nothing
  from OBS is asked or drawn: the pictures go, the meters drop to zero and a quiet line says it's paused.
  The Audio Mixer subscribes to live stereo `InputVolumeMeters` only while Stream Studio is visible and focused, updating isolated per-fader VU entities at 20 Hz
  without redrawing the canvas. Layout breakpoints measure `self.fit` cleanly down to 620 px with zero
  horizontal overflow.
- **Overlay Generator and inline Code tab**: Overlays adds a 3-step generator (brand palette with 5-color
  preset thumbnails and WCAG 2.2 contrast readout, template picker, name/aspect ratio), Duplicate overlay, and
  a Code tab with compare-and-swap save and bounded undo/redo history (shared 4 MiB cap).

- **Transitions** (`controls/stream/transitions.rs`): a dialog from the top bar, and a Transition submenu on
  main scenes. New stinger shows its frames as soon as it opens and after each change of look.
- **Make OBS lighter** (`controls/stream/lighter.rs`): each row is ticked when it is worth it, with what it takes now
  and after under its name. What was made is a table below, each row with "Put it back". Looking starts by itself when
  the dialog opens, and the work goes on when it is closed.
- **The Stream page's top bar** has buttons for what is used during a stream. What is needed now and then
  (transitions, performance, lighter, plugins) is in the menu at its end, with words. A new tool goes there.
- **Add-ons** (`core/addons.rs`): every download in one sections page. A row says its state; one on its way has a
  bar and Cancel, one that failed says why and has Try again. Anything new that Streamerz downloads goes here.

## Face filters (1.17.0)

Automation has **Face filters**, a page of sections from `src/core/face_page.rs`. From the top: the preview, pinned, in
the same room whether it is on or off, so the looks below never move from under the pointer; which camera, when there
is more than one; what is on now, each with Adjust and Take off; the gallery, one section of tiles for each group, with
your own first (Make your own is beside the page's title); then the camera's settings and what they cost. While OBS,
the camera or the add-on is missing, that comes first and there is no preview. The tiles show a mannequin. The accent
border marks what is on stream.
A press previews the look privately. Only Use on stream (also in a look's right-click menu) puts it on the camera for
viewers. The preview is off by default. Stop preview, leaving the page or hiding the window releases the picture. Options
are a form of sliders with the usual value in the middle. Without the add-on, a press on a look offers to install it.

**Camera speed** says in a sentence how the camera does, and shows only the buttons that help: Check, Catch up when it is or
may be behind, Keep full speed when the driver slows it down in the dark. What changes the camera itself asks first.
**Advanced** is one row: what is chosen in a few words, and Adjust, which opens the form (longest delay, smoothing, loose
parts that swing, the microphone that waits, keep the camera quick by itself). The usual needs none of it.

**Make your own** (`src/core/face_editor.rs`, `frontend/src/controls/stream/maker.rs`) takes the whole page, with Back above
its title as in the overlay editor. A new look asks one thing: open a file, or start from a shape or any look. Then the
look is at the left, on a mannequin or on My camera, and its settings at the right, made from the look itself: place
and size first, its own settings (`variables`) next, each piece closed below. Dragging on the head moves it and the
sliders follow. A file is seated by itself, so the first thing a person sees is right and Save is the next press. Save
goes back to the gallery, Save and use on stream does both. Leaving with something unsaved asks. A `.streamerz` look asks first, saying what it
holds, and opens as one being made. Add, Another file and
Edit JSON are at the title. At a narrow size the head is above the settings, and a file can be dropped anywhere.

## The Log page

`frontend/src/controls/log.rs`. The pickers are at the top: the run (now or an earlier one), the part of the app and how
serious. Search marks what it found. The arrows go to the previous and next problem. Warnings and errors have a light
tint, days a heading, platforms their logo. A picked line shows Copy and Lines around it, also in its right-click menu.
New lines keep the page at the end only while it is there already. **Save to send** makes one file and opens its folder:
that is what a person is asked for, never "copy the log".

## Check before finishing

- Reuse the shared helpers before adding a new control or pattern. If a reusable helper is missing, extend
  the shared UI instead of copying a one-off style.
- Check the changed screen on the hidden display at narrow and wide sizes with the MCP `ui` tool. Inspect
  the screenshots for clipping, readable labels, alignment and usable actions; check relevant empty,
  populated, error and disabled states, including the right-click menu.
- Run input-driven checks serially on the shared hidden display so one test cannot send input to
  another instance. `python3 -P dev/ui-shot.py PAGE...` captures pages (always on :99, the window of the instance it started,
  at any `--size`, narrow ones too) and
  `DISPLAY=:99 python3 -P dev/ui-smoke.py` visits every page with isolated settings; its disconnected memory
  sample is separate from the live integration budget. The smoke fails when anything on a page or in the
  TikTok setup dialog is cut off sideways (the dev `overflow` command: a painted button, field or box only
  partly inside its clip, or a button too narrow for its words); run it in Portuguese too (`--locale pt_BR`), whose words are the longest.
- Show failures as a `StreamerzError` (`docs/ERRORS.md`): a title, what happened and what to try, never a
  bare string. What a page's action failed with is a red notification (`controls::notice::raise`); it never
  pushes the page down with a card. What a person typed is never "Unexpected error": a refused save says which field and
  what to enter (`"Address: Enter the address of a page, like https://example.com."`), and a form shows it at that field.
  A form or question about a floating window keeps a `form::Preview`, which moves that window out of its way.
  Only a form or dialog keeps its error inline (`notice::error`), next to
  what was typed.
- Exercise the main task, cancellation and validation by hand. Add a regression test for each bug fixed,
  or a smoke step when a unit test is not suitable. Run `dev/ui-smoke.py` before closing the version.
- Test a draft sample with a separate open page. Verify the destination, snapshot refresh and page reload independently. Check group search, mixed states, menus, column dragging in both directions and restored layout after reopening in English and Portuguese.
