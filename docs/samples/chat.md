# Sample: Chat

Bir AI chat arayüzü. Solda session listesi ve üstünde New chat button'ı; sağda user ve assistant message'larının olduğu thread; altta composer: text input, file picker, model dropdown'ı, effort slider'ı ve send button'ı. Message gönderilince assistant cevabı stream olarak gelir; cevap bitene kadar send button'ı stop button'ına dönüşür. Backend binding'lerinin tanımlı olduğu varsayılır.

Bu sample yeni bir component türü tanımlamaz; [button](button.md), [dropdown](dropdown.md) ve [context menu](context-menu.md) sample'larındaki template'leri yeniden kullanır. Chat'e özel bir capability gerekmedi. Ortaya çıkan üç eksik evrensel capability olarak ontology'ye eklendi (sondaki bölüm). Renkler `var(...)` ile gelir; değerleri button sample'ındaki gibi light ve dark mode'da tanımlıdır. Gösterim: [README](README.md).

## Contract

Design package'taki `contract.json`: tasarımın backend'den beklediği data ve action'lar.

```
data
   sessions        collection of { id, title, updatedAt }         # paginated, newest first
   messages        collection of { id, role, text, attachments, status, error }
                   parameters: { sessionId }
   models          collection of { value, label }

actions
   sendMessage     ({ sessionId?, text, attachmentIds, model, effort })
                   → stream of { sessionId, messageId, text }      # creates the session if none
   regenerate      ({ sessionId, messageId }) → stream of { messageId, text }
   uploadFile      (file) → { id, name, size, type, previewUrl }   # reports progress
   renameSession   ({ id, title })
   deleteSession   ({ id })

statuses
   data            loading | empty | error | ready
   action          pending | streaming | success | error | cancelled
   message         pending | streaming | done | stopped | error
```

Geliştiricinin `bindings.json`'u, örnek:

```json
{
  "api": "https://api.example.com",
  "data": {
    "sessions": { "get": "/sessions", "page": "cursor" },
    "messages": { "get": "/sessions/{sessionId}/messages" },
    "models":   { "get": "/models" }
  },
  "actions": {
    "sendMessage":   { "post": "/messages", "stream": "sse", "refreshes": ["sessions"] },
    "regenerate":    { "post": "/messages/{messageId}/regenerate", "stream": "sse" },
    "uploadFile":    { "post": "/files", "body": "multipart" },
    "renameSession": { "patch": "/sessions/{id}", "refreshes": ["sessions"] },
    "deleteSession": { "delete": "/sessions/{id}", "refreshes": ["sessions"] }
  }
}
```

## Tree

```
chat-app
│  geometry.size: { width: fill, height: fill }
│  layout.flow: horizontal
│  appearance.fill.color: var(color.background)
│  state.mode: responsive.preference.color-scheme
│  data.binding: sessions, models
│  data.binding: messages { sessionId: $sessionId }
│  state.local: $sessionId = none                    # the open session
│  state.local: $draft = { text: "", attachments: [] }
│  state.local: $model = models[0].value
│  state.local: $effort = "medium"                   # "low" | "medium" | "high"
│  state.local: $generation = none                   # handle of the running sendMessage
│  state.local: $sidebarOpen = true
│  state.local: $menu = none                         # the open context menu: { at, items, session }
│  state.local: $openPath = []                       # used by the menu template
│  state.local: $renamingId = none, $renameText = "", $copied = none
│  state.persistence: $model, $effort, $sidebarOpen
│  state.derived: $generating = $generation.status in ["pending", "streaming"]
│  state.derived: $canSend = (trim($draft.text) != "" or $draft.attachments is not empty)
│                            and every attachment in $draft.attachments has upload.status == "success"
│
├─ sidebar
│  │  geometry.size: { width: 260, height: fill }
│  │  layout.flow: vertical
│  │  layout.distribution: { gap: 8, padding: 12 }
│  │  appearance.fill.color: var(color.sidebar)
│  │  accessibility.role: navigation
│  │  responsive.viewport: width < 768 → geometry.position: { fixed, left: 0, top: 0, height: fill },
│  │                                     existence.visible: $sidebarOpen
│  │
│  ├─ new-chat: button { variant: secondary, content: icon-text, icon: plus, label: "New chat" }
│  │     geometry.size.width: fill
│  │
│  └─ session-list
│     │  layout.child.grow: 1
│     │  layout.flow: vertical
│     │  layout.distribution.gap: 16
│     │  scroll.scrollable: { axis: vertical }
│     │  scroll.virtualization: true
│     │  data.pagination: sessions                   # loads the next page near the end
│     │  manipulation.selection: { mode: single, value: $sessionId }
│     │  interaction.focus.focus-scope: { navigation: vertical-arrows }
│     │  accessibility.role: listbox
│     │
│     ├─ skeleton                                    # while sessions load
│     │     existence.mounted: sessions.status == "loading"
│     │     structure.each: [1, 2, 3, 4, 5, 6]
│     │     geometry.size: { width: fill, height: 32 }
│     │     appearance.fill.gradient: var(color.skeleton)
│     │     appearance.border.radius: 8
│     │     motion.animation: { gradient-offset: -100% → 100%, duration: 1.2s, repeat: infinite }
│     │
│     └─ group
│        │  structure.each: groupBy(sessions, relativeDay(updatedAt)) as group   # "Today", "Yesterday", …
│        │  layout.flow: vertical
│        │  layout.distribution.gap: 2
│        │
│        ├─ group-title
│        │     content.text: { value: group.key, size: 12, weight: 600 }
│        │     content.text.fill: var(color.text-muted)
│        │     layout.distribution.padding: { horizontal: 10 }
│        │
│        └─ session-item { session: s }
│              structure.each: group.items as s      # key: s.id
│
├─ main
│  │  layout.child.grow: 1
│  │  layout.flow: vertical
│  │  layout.distribution.alignment: center
│  │
│  ├─ header
│  │  │  geometry.size.width: fill
│  │  │  layout.flow: horizontal
│  │  │  layout.distribution: { gap: 8, padding: 12, alignment: center }
│  │  │
│  │  ├─ sidebar-toggle: button { variant: ghost, content: icon, icon: sidebar,
│  │  │                           label: "Toggle sidebar" }
│  │  │     existence.visible: responsive.viewport.width < 768
│  │  │
│  │  └─ title
│  │        content.text: { value: find(sessions, id == $sessionId).title ?? "New chat",
│  │                        size: 14, weight: 600, wrapping: none, overflow: ellipsis }
│  │
│  ├─ thread
│  │  │  layout.child.grow: 1
│  │  │  geometry.size.width: fill
│  │  │  scroll.scrollable: { axis: vertical }
│  │  │  scroll.virtualization: true
│  │  │  state.derived: $atBottom = self.scroll.offset.y >= self.scroll.extent.y - 24
│  │  │  accessibility.role: log
│  │  │  accessibility.live-region: polite
│  │  │
│  │  ├─ empty-state                                 # a new chat before the first message
│  │  │  │  existence.mounted: $sessionId == none or messages.status == "empty"
│  │  │  │  layout.flow: vertical
│  │  │  │  layout.distribution: { gap: 16, alignment: center, padding: { top: 120 } }
│  │  │  │
│  │  │  ├─ greeting
│  │  │  │     content.text: { value: "How can I help?", size: 28, weight: 600 }
│  │  │  │
│  │  │  └─ suggestion: button { variant: secondary, content: text, label: item }
│  │  │        structure.each: ["Summarize a document", "Write an email", "Explain some code"]
│  │  │
│  │  ├─ messages-loading                            # same skeleton pattern as the session list
│  │  │     existence.mounted: messages.status == "loading"
│  │  │
│  │  ├─ messages-error
│  │  │     existence.mounted: messages.status == "error"
│  │  │     content.text.value: "Messages could not be loaded."
│  │  │
│  │  ├─ column
│  │  │  │  geometry.size: { width: fill, max: { width: 768 } }
│  │  │  │  geometry.position.alignment: center
│  │  │  │  layout.flow: vertical
│  │  │  │  layout.distribution: { gap: 24, padding: { vertical: 24, horizontal: 16 } }
│  │  │  │
│  │  │  └─ message { message: m }
│  │  │        structure.each: messages as m        # key: m.id
│  │  │
│  │  └─ jump-to-bottom: button { variant: secondary, content: icon, icon: arrow-down,
│  │                              label: "Scroll to bottom" }
│  │        existence.visible: not $atBottom
│  │        geometry.position: { absolute, alignment: bottom-center, offset: 16 }
│  │
│  └─ composer
│     │  geometry.size: { width: fill, max: { width: 768 } }
│     │  layout.flow: vertical
│     │  layout.distribution: { gap: 8, padding: 12 }
│     │  appearance.fill.color: var(color.surface)
│     │  appearance.border: { width: 1, radius: 20,
│     │                       color: self.interaction.focus.focus-within ? var(color.focus)
│     │                                                                  : var(color.border),
│     │                       style: self.manipulation.drag-over ? dashed : solid }
│     │  appearance.effect.shadow: { y: 2, blur: 8, color: var(color.shadow) }
│     │  manipulation.droppable: { accepts: files }
│     │
│     ├─ draft-attachments
│     │  │  existence.mounted: $draft.attachments is not empty
│     │  │  layout.flow: wrap
│     │  │  layout.distribution.gap: 8
│     │  │
│     │  └─ attachment-chip { file: f, removable: true }
│     │        structure.each: $draft.attachments as f      # key: f.localId
│     │
│     ├─ text-input
│     │     input.type: multiline
│     │     input.value: $draft.text
│     │     input.placeholder: "Message"
│     │     interaction.focus.autofocus: true
│     │     geometry.size: { width: fill, height: fit, max: { height: 200 } }
│     │     scroll.scrollable: { axis: vertical }
│     │     content.text: { size: 15, line-height: 1.5 }
│     │     accessibility.label: "Message"
│     │
│     └─ controls
│        │  layout.flow: horizontal
│        │  layout.distribution: { gap: 8, alignment: center }
│        │
│        ├─ attach: button { variant: ghost, content: icon, icon: paperclip, label: "Attach files" }
│        ├─ model: dropdown { options: models, value: $model, placeholder: "Model" }
│        ├─ effort: slider { value: $effort, steps: ["low", "medium", "high"], label: "Effort" }
│        ├─ spacer
│        │     layout.child.grow: 1
│        └─ send: button { variant: primary, content: icon,
│                          icon: $generating ? stop : arrow-up,
│                          label: $generating ? "Stop" : "Send",
│                          enabled: $generating or $canSend }
│
├─ backdrop                                          # shared by the context menu
│     existence.mounted: $menu != none
│     geometry.position: { fixed, fill }
│     appearance.fill.color: transparent
│
└─ menu { items: $menu.items, level: 0 }             # the menu template from context-menu.md
      existence.mounted: $menu != none
      geometry.position: { fixed, anchor: { to: $menu.at, placement: right-bottom,
                           flip: true, shift: true } }
```

## Templates

Session listesindeki her satır:

```
template session-item
│  structure.parameters: { session: object }
│  identity.id: session.id
│  manipulation.selectable: true
│  interaction.focus.focusable: true
│  layout.flow: horizontal
│  layout.distribution: { gap: 4, padding: { horizontal: 10, vertical: 8 }, alignment: center }
│  appearance.border.radius: 8
│  appearance.fill.color: self.manipulation.selected ? var(color.item-selected)
│                         : self.interaction.pointer.hovered ? var(color.item-hover)
│                         : transparent
│  accessibility.role: option
│  accessibility.state: { selected: self.manipulation.selected }
│
├─ title
│     existence.mounted: $renamingId != session.id
│     layout.child.grow: 1
│     content.text: { value: session.title, size: 14, wrapping: none, overflow: ellipsis }
│     content.text.fill: var(color.text)
│
├─ title-input
│     existence.mounted: $renamingId == session.id
│     layout.child.grow: 1
│     input.value: $renameText
│     interaction.focus.autofocus: true
│
└─ more: button { variant: ghost, size: sm, content: icon, icon: more, label: "More" }
      existence.visible: @session-item.interaction.pointer.hovered
                         or @session-item.interaction.focus.focus-within
```

Thread'deki her message:

```
template message
│  structure.parameters: { message: object }
│  identity.id: message.id
│  layout.flow: vertical
│  layout.distribution: { gap: 8, alignment: message.role == "user" ? end : start }
│
├─ attachments
│  │  existence.mounted: message.attachments is not empty
│  │  layout.flow: wrap
│  │  layout.distribution.gap: 8
│  │
│  └─ attachment-chip { file: f }
│        structure.each: message.attachments as f
│
├─ bubble
│  │  layout.flow: vertical
│  │  layout.distribution: { gap: 12,
│  │                         padding: message.role == "user" ? { horizontal: 16, vertical: 10 } : 0 }
│  │  geometry.size.max.width: message.role == "user" ? 80% : fill
│  │  appearance.fill.color: message.role == "user" ? var(color.user-bubble) : transparent
│  │  appearance.border.radius: 18
│  │
│  ├─ thinking                                       # before the first chunk arrives
│  │     existence.mounted: message.status == "pending"
│  │     content.text: { value: "Thinking…", size: 15 }
│  │     content.text.fill: var(color.shimmer)      # a gradient
│  │     motion.animation: { gradient-offset: -100% → 100%, duration: 1.5s, repeat: infinite }
│  │
│  ├─ block { block: b }                             # the rendered markdown
│  │     structure.each: parse(message.text, "markdown") as b      # key: index
│  │
│  ├─ caret                                          # blinks at the end while streaming
│  │     existence.visible: message.status == "streaming"
│  │     geometry.size: { width: 8, height: 16 }
│  │     appearance.fill.color: var(color.text)
│  │     motion.animation: { opacity: 1 → 0, duration: 500ms, repeat: infinite, alternate: true }
│  │
│  ├─ stopped-note
│  │     existence.mounted: message.status == "stopped"
│  │     content.text: { value: "Stopped", size: 13 }
│  │     content.text.fill: var(color.text-muted)
│  │
│  └─ error
│     │  existence.mounted: message.status == "error"
│     │  layout.flow: horizontal
│     │  layout.distribution: { gap: 8, alignment: center }
│     │
│     ├─ error-text
│     │     content.text: { value: message.error, size: 14 }
│     │     content.text.fill: var(color.danger)
│     │
│     └─ retry: button { variant: secondary, size: sm, content: icon-text, icon: refresh,
│                        label: "Retry" }
│
└─ message-actions                                   # on hover or keyboard focus
   │  existence.visible: (@message.interaction.pointer.hovered
   │                      or @message.interaction.focus.focus-within)
   │                     and message.status in ["done", "stopped"]
   │  layout.flow: horizontal
   │  layout.distribution.gap: 2
   │
   ├─ copy: button { variant: ghost, size: sm, content: icon,
   │                 icon: $copied == message.id ? check : copy, label: "Copy" }
   │
   ├─ regenerate: button { variant: ghost, size: sm, content: icon, icon: refresh,
   │                       label: "Regenerate" }
   │     existence.mounted: message.role == "assistant"
   │
   └─ edit: button { variant: ghost, size: sm, content: icon, icon: pencil, label: "Edit" }
         existence.mounted: message.role == "user"
```

Markdown'ın her block'u. İç içe list'ler recursion ile çizilir; quote, table ve rule da aynı kalıpla eklenir:

```
template block
│  structure.parameters: { block: object }
│
├─ paragraph
│     existence.mounted: block.type == "paragraph"
│     content.text: { value: block.text, size: 15, line-height: 1.6, selection: true }
│     content.text.runs: block.runs                  # bold, italic, inline code and link ranges
│
├─ heading
│     existence.mounted: block.type == "heading"
│     content.text: { value: block.text, weight: 600,
│                     size: match(block.level) { 1: 22, 2: 19, _: 16 } }
│     content.text.runs: block.runs
│
├─ list
│  │  existence.mounted: block.type == "list"
│  │  layout.flow: vertical
│  │  layout.distribution: { gap: 4, padding: { left: 20 } }
│  │
│  └─ list-item
│     │  structure.each: block.items as li
│     │  layout.flow: horizontal
│     │  layout.distribution.gap: 8
│     │
│     ├─ marker
│     │     content.text.value: block.ordered ? (index + 1) + "." : "•"
│     │
│     └─ block { block: child }                      # structure.recursion
│           structure.each: li.blocks as child
│
└─ code
   │  existence.mounted: block.type == "code"
   │  layout.flow: vertical
   │  appearance.fill.color: var(color.code-background)
   │  appearance.border.radius: 8
   │  appearance.clipping: true
   │
   ├─ code-header
   │  │  layout.flow: horizontal
   │  │  layout.distribution: { padding: { horizontal: 12, vertical: 6 }, alignment: center }
   │  │
   │  ├─ language
   │  │     layout.child.grow: 1
   │  │     content.text: { value: block.language, size: 12 }
   │  │     content.text.fill: var(color.text-muted)
   │  │
   │  └─ copy-code: button { variant: ghost, size: sm, content: icon-text,
   │                         icon: $copied == block ? check : copy,
   │                         label: $copied == block ? "Copied" : "Copy" }
   │
   └─ code-body
         scroll.scrollable: { axis: horizontal }
         layout.distribution.padding: 12
         content.text: { value: block.text, font: mono, size: 13, wrapping: none, selection: true }
         content.text.runs: highlight(block.text, block.language)
```

Composer'daki ve message'lardaki her dosya:

```
template attachment-chip
│  structure.parameters: { file: object, removable: boolean = false }
│  layout.flow: horizontal
│  layout.distribution: { gap: 8, padding: 6, alignment: center }
│  geometry.size: { height: 44, max: { width: 220 } }
│  appearance.fill.color: var(color.surface)
│  appearance.border: { width: 1, color: var(color.border), radius: 10 }
│
├─ thumbnail
│     existence.mounted: startsWith(file.type, "image/")
│     content.image: { source: file.previewUrl, fit: cover }
│     geometry.size: { width: 32, height: 32 }
│     appearance.border.radius: 6
│     appearance.clipping: true
│
├─ file-icon
│     existence.mounted: not startsWith(file.type, "image/")
│     content.vector: file
│     geometry.size: { width: 20, height: 20 }
│
├─ info
│  │  layout.child.grow: 1
│  │  layout.flow: vertical
│  │
│  ├─ name
│  │     content.text: { value: file.name, size: 13, wrapping: none, overflow: ellipsis }
│  │
│  └─ progress                                        # while uploading
│        existence.visible: file.upload.status == "pending"
│        geometry.size: { width: file.upload.progress * 100%, height: 2 }
│        appearance.fill.color: var(color.primary)
│
└─ remove: button { variant: ghost, size: sm, content: icon, icon: close, label: "Remove" }
      existence.mounted: removable
```

Effort için adımlı slider:

```
template slider
│  structure.parameters: { value: binding, steps: collection, label: text }
│  state.binding: $value ↔ value
│  state.derived: $index = indexOf(steps, $value)
│  state.derived: $ratio = $index / (count(steps) - 1)
│  layout.flow: vertical
│  layout.distribution.gap: 4
│  geometry.size.width: 120
│  interaction.focus.focusable: true
│  accessibility.role: slider
│  accessibility.label: label
│  accessibility.value: { now: $index, min: 0, max: count(steps) - 1, text: $value }
│
├─ track
│  │  geometry.size: { width: fill, height: 4 }
│  │  appearance.fill.color: var(color.track)
│  │  appearance.border.radius: 2
│  │
│  ├─ filled
│  │     geometry.size: { width: $ratio * 100%, height: fill }
│  │     appearance.fill.color: var(color.primary)
│  │     appearance.border.radius: 2
│  │
│  └─ thumb
│        geometry.position: { absolute, y: -6,
│                             x: $ratio * @track.geometry.space.bounds(local).width - 8 }
│        geometry.size: { width: 16, height: 16 }
│        appearance.fill.color: #FFFFFF
│        appearance.border: { width: 1, color: var(color.border), radius: 8 }
│        appearance.effect.shadow: @slider.interaction.focus.focus-visible
│                                  ? { spread: 3, color: var(color.focus) }
│                                  : { y: 1, blur: 2, color: var(color.shadow) }
│        manipulation.draggable: { axis: x, bounds: @track }
│        motion.transition: { properties: [x], duration: 120ms }
│
└─ value-label
      content.text: { value: label + ": " + $value, size: 11 }
      content.text.fill: var(color.text-muted)
```

## Logic

```
# sessions
when new-chat: interaction.pointer.click | interaction.keyboard.shortcut cmd+shift+O
  → $sessionId = none
    $draft = { text: "", attachments: [] }
    actions.focus(@text-input)

when $sessionId changes                              # written by manipulation.selection
  → messages reloads for the new session; the previous request is cancelled
    if responsive.viewport.width < 768: $sidebarOpen = false

when session-item: interaction.pointer.context | more: interaction.pointer.click
  → $menu = { at: interaction.pointer.position(viewport), session: s,
              items: [{ id: "rename", label: "Rename" }, { id: "delete", label: "Delete" }] }

when menu row "rename": interaction.pointer.press
  → $renamingId = $menu.session.id
    $renameText = $menu.session.title
    $menu = none
when title-input: Enter
  → actions.invoke(renameSession, { id: $renamingId, title: $renameText })
    $renamingId = none
when title-input: Escape | focus lost
  → $renamingId = none

when menu row "delete": interaction.pointer.press
  → actions.invoke(deleteSession, { id: $menu.session.id })
    if $menu.session.id == $sessionId: $sessionId = none
    $menu = none

when backdrop: interaction.pointer.press | Escape
  → $menu = none

# attachments
when attach: interaction.pointer.click
  → system.file.open({ multiple: true }), then emit add-file for each file
when composer: drop with files in manipulation.payload
  → emit add-file for each file
when text-input: paste with files (system.clipboard)
  → emit add-file for each file

when add-file (custom event)
  → $draft.attachments.add({ localId: uid(), name, type, size, previewUrl: a local preview,
                             upload: actions.invoke(uploadFile, file) })

when attachment-chip remove: interaction.pointer.click
  → if f.upload.status == "pending": actions.cancel(f.upload)
    $draft.attachments.remove(f)

# send
when text-input: interaction.keyboard.key Enter
     if not interaction.keyboard.modifiers.shift and not interaction.keyboard.composition
  → emit submit                                      # Shift+Enter inserts a new line
when send: interaction.pointer.click if not $generating
  → emit submit

when submit (custom event) if $canSend and not $generating
  → messages.add({ id: uid(), role: "user", text: $draft.text,
                   attachments: $draft.attachments, status: "done" })        # optimistic
    $generation = actions.invoke(sendMessage, {
        sessionId: $sessionId, text: $draft.text,
        attachmentIds: ids of $draft.attachments, model: $model, effort: $effort })
    messages.add({ id: $generation.id, role: "assistant", text: "", status: "pending" })
    $draft = { text: "", attachments: [] }
    actions.scroll(@thread, end)

# stream
when $generation: network.stream chunk
  → if $sessionId == none: $sessionId = chunk.sessionId       # the first message created it
    the assistant message: id = chunk.messageId, text += chunk.text, status = "streaming"
when $generation: success
  → the assistant message: status = "done"
    $generation = none
when $generation: error
  → the assistant message: status = "error", error = the error text
    $generation = none

when messages change if @thread.$atBottom
  → actions.scroll(@thread, end)

# stop
when send: interaction.pointer.click if $generating
     | interaction.keyboard.shortcut Escape if $generating
  → actions.cancel($generation)                      # the shell aborts the HTTP stream
    the assistant message: status = "stopped"        # the text received so far stays
    $generation = none

# message actions
when copy: interaction.pointer.click
  → actions.copy(message.text)
    $copied = message.id
    logic.after 2s: $copied = none
when copy-code: interaction.pointer.click
  → actions.copy(block.text)
    $copied = block
    logic.after 2s: $copied = none
when regenerate | retry: interaction.pointer.click
  → $generation = actions.invoke(regenerate, { sessionId: $sessionId, messageId: message.id })
    the message: text = "", status = "pending"
when edit: interaction.pointer.click
  → $draft.text = message.text
    actions.focus(@text-input)
when suggestion: interaction.pointer.click
  → $draft.text = item
    actions.focus(@text-input)
when jump-to-bottom: interaction.pointer.click
  → actions.scroll(@thread, end, animated: true)
when sidebar-toggle: interaction.pointer.click
  → $sidebarOpen = not $sidebarOpen

# slider
when track: interaction.pointer.press | thumb: manipulation.dragging
  → $value = steps[round(interaction.pointer.position(local of @track).x
                         / @track width * (count(steps) - 1))]
when slider: ArrowLeft | ArrowRight  → $value = the previous | next step
when slider: Home | End              → $value = the first | last step
```

## Core ilkeleri

1. **Stream:** `sendMessage` bir stream döndürür; her chunk assistant message'ın `text`'ine eklenir. Core sadece son block'u yeniden parse eder ve sadece etkilenen paragrafın layout'unu yeniden hesaplar.
2. **Action handle:** `actions.invoke` bir handle döndürür ve handle'ın `status`'u okunabilir: pending → streaming → success, error ya da cancelled. `actions.cancel` shell'e bir request gönderir, shell HTTP stream'ini keser; o ana kadar gelen text kalır.
3. **Optimistic update:** User message, backend onaylamadan listede görünür. `state.synchronization` backend'den gelen gerçek kaydı aynı id ile eşleştirir.
4. **Reaktif data parametreleri:** `messages`, `$sessionId`'ye bağlıdır. `$sessionId` değişince yeniden yüklenir ve önceki request iptal edilir. Data source status'leri okunabilir: loading, empty, error, ready.
5. **Stick to bottom:** Kullanıcı en alttaysa yeni içerik geldikçe thread en alta kayar. Yukarı kaydırdıysa kaydırmaz ve jump-to-bottom görünür.
6. **Enter ve IME:** Enter submit'i tetikler, Shift+Enter yeni satır ekler. IME composition sürerken Enter gönderme yapmaz.
7. **Upload:** Her dosya seçilir seçilmez `uploadFile` ile yüklenmeye başlar ve progress'i okunabilir. Upload'ların hepsi bitmeden send etkinleşmez.
8. **Refresh:** Bir action başarılı olunca, binding file'da `refreshes` ile belirtilen data source'lar yenilenir; session title'ı böyle güncellenir.
9. **Virtualization:** Uzun thread'lerde sadece görünen message'lar layout'a ve çizime girer; yükseklikleri ölçülene kadar tahmini değer kullanılır.
10. **Headless test:** Submit → sahte chunk'lar verilir → message text'i doğru mu; stop → status stopped oldu mu ve button yeniden send'e döndü mü; session değişince messages yeniden yüklendi mi.

## Renderer ilkeleri

1. **Stream sırasında:** Sadece text'i büyüyen son satırlar yeniden çizilir.
2. **Text runs:** Bir paragraftaki tüm runs tek bir text layout'ta çizilir; bold, italic, code ve link aynı satır akışında kalır.
3. **Animasyonlar:** Shimmer ve caret sadece kendi alanlarını yeniden çizer.
4. **Thumbnail'lar:** Image'lar gösterilecekleri boyuta küçültülerek decode edilir ve cache'lenir.
5. **Composer shadow:** Shadow layer düzeyinde bir kez çizilir; text yazıldıkça yeniden hesaplanmaz.

## Ontology'ye katkısı

Yeni eklenenler:
- `content.text.runs`: Markdown'daki bold, italic, inline code ve link'ler ile code block'lardaki renklendirme.
- `actions.cancel`: Stop button'ı ve iptal edilen upload'lar.
- `interaction.focus.focus-within`: Message action'larına ve composer'a klavyeyle erişim.

Kullanılanlar: `structure` (template, each, recursion), button, dropdown ve menu template'leri, `manipulation.selection`, `manipulation.droppable`, `drag-over`, `payload`, `network.stream`, `network.upload`, `system.file`, `system.clipboard`, `data.pagination`, `state.synchronization`, `state.persistence`, `state.variables`, `state.mode`, `logic.after`, `logic.functions` (`parse`, `highlight`, `groupBy`, `relativeDay`), `accessibility.live-region`.

## Agent ile kurulum

Agent bu sample'ı [agent.md](../agent.md)'deki döngüyle kurar: her adımda Jev, engine'in sunduğu sonlu seçeneklerden birini seçer ve seçim bir editor komutu olur. Desen kodu yazılmaz; adımlar yukarıdaki gösterimden bağımsızdır.

### İstek

> Bir AI chat ekranı yap. Solda eski sohbetler ve bir New chat button'ı olsun, sağda mesajlar. Altta mesaj yazacağım, dosya ekleyebileceğim, model ve effort seçebileceğim bir alan olsun. Cevap yazıldıkça gelsin, istersem durdurabileyim. Sohbetleri yeniden adlandırıp silebileyim. Backend hazır.

### Bağlam

Jev'in her adımdaki state'i:

- **İstek:** kullanıcının cümlesi, her adımda aynen.
- **Belge:** o anki package, `data.schema` ile birlikte agent'ın anlayacağı yapıda. Başlangıçta contract, design variable'lar (`color.*`), ölçekler, icon asset'leri ve hazır `button`, `dropdown`, `menu` template'leri vardır; page boştur, screen yoktur.
- **Adımın bağlamı:** seçili thing, son komut ve checker'ın sonucu, sürmekte olan soru zinciri (örneğin seçilmiş alan `geometry` ve grup `size`).

Seçenekleri engine üretir: `data.schema` + o anki belge. Jev her Choice için seçimi, olasılıkları ve confidence'ı döner. Bundan çıkan kurallar:

- Jev listede olmayan bir şeyi seçemez. Tek seçenekli sorular Jev'e gitmez.
- Aynı adımın atomik soruları aynı state'e karşı paralel sorulur.
- `structure.instance`'ın seçenekleri var olan template'lerdir. Bu yüzden template'ler screen'den önce kurulur.
- Action'ların seçenekleri var olan state'ler ve thing'lerdir. Bu yüzden handler'lar en son kurulur.
- `add` yeni thing'i seçili yapar. Her komuttan sonra checker çalışır.

### Adımlar

**Tablonun okunuşu** (altı sample'da ortak):

- Bir satır bir ya da birkaç atomik sorudur: `→` sırayla, `∥` aynı istekte paralel sorulur; `×n` soru sayısıdır. Choice seçimi, olasılıkları ve confidence'ı döner; tabloda sadece seçim yazılır.
- Tek seçenekli soru Jev'e gitmez; engine seçeneği doğrudan uygular.
- **İşlem:** agent.md'deki beş seçenek: `add`, `select`, `set`, `remove`, `done`. Belge en az bir page ile açılır; page açan bir komut kullanılmaz.
- **Yerleştirme:** `page` (page'in boş alanı), `inside(x)`, `before(x)`, `after(x)`. `add` yeni thing'i seçili yapar; `set` seçili thing'e uygulanır. Aynı adı taşıyan thing'ler seçeneklerde parent'larıyla ayrılır: `world/node-view`.
- **Property:** alan → grup → leaf; grubu olmayan alanda alan → leaf. Komutun path'i her zaman bir leaf'tir. language.md'deki `geometry.size.min.height` gibi, `min` ve `max`'ın alanları da path olarak seçilir. Type'ı record olan bir leaf'in değeri tek bir record olarak kurulur. Instance'ta alan listesinde `arguments` da vardır; seçilince template'in parameter'ları sunulur.
- **Değer:** önce türü, sonra parçaları seçilir. agent.md madde 3'teki türler: `constant`, `design variable`, `state or parameter`, `runtime value`, `condition`, `match`, `action`. `*` işaretli türler o listede yoktur (bkz. Zorlanılan yerler): `operator`\*, `function`\*, `computed thing`\* (`@{…}`), `text template`\* (`"…{$x}…"`), `new list`\*, `new record`\*.
- **Değişken uzunluk:** declaration entry'leri, list item'ları, record alanları ve operand'lar tek tek eklenir; her öğeden önce `add …` / `finish` Choice'u sorulur. `match`'in konusu bir union ise engine her üye için bir kol açar. Declaration record'u (`state.local`, `state.derived`, `structure.parameters`) `finish`'te tek bir `set` ile yazılır; önceki entry'ler sonrakilerin ifadelerinde seçenek olur.
- **Metin:** text bir değerin seçenekleri `generate with text model` ve belgedeki mevcut metinlerdir. Metin belgede varsa (bir ad ya da label) Choice ile seçilir, text model çağrılmaz.
- **Komut sütunu:** değerler okunsun diye [language.md](../language.md) yazımıyla gösterilir. Agent bunları yazmaz; engine seçimlerden kurar. Renkler `var(…)` ile design variable, sayılar package'ın ölçek adımlarıdır. Her komuttan sonra checker çalışır.

Bu tabloya özel:
- Bölümler: #1–38 `chat-app` (tam detay), #39–67 template'ler, #68–83 screen, #84–101 handler'lar, #102–103 bitiş.
- Her komuttan önce `Hangi işlem?` Choice'u sorulur; #4'ten sonra tabloda yazılmadı.
- Her `add`'den sonra `set(identity.name, …)` gelir. Ad belgede varsa Choice ile seçilir (#46), yoksa text model üretir (#8). Gruplu satırlarda `add` ve `set(identity.name, …)` komutları her zaman yazılmadı; yerleştirme Seçilen sütunundadır.
- Gruplu satırlarda property ve değer soruları "zincir" diye kısaltıldı; her zincir #9–13 gibidir.
- Button instance'larının handler'ı, [button](button.md) template'indeki `action` parameter'ına verilen argument'tır (#86–89).
- Sayılar: sample ham sayı kullanır. Package'ın her birini ölçek adımı olarak tanımladığı varsayılır: spacing `0 2 4 6 8 10 12 16 20 24 120`, size `2 4 8 16 20 32 44 120 200 220 260 768`, radius `2 6 8 10 18 20`, font size `11 12 13 14 15 16 19 22 28`, font weight `400 500 600`, line-height `1.5 1.6`, duration `120ms 500ms 1.2s 1.5s 2s`, yüzde `-100% 80% 100%`; ayrıca border width `1`, shadow `1 2 3 8`, offset `-16 -6`, sayı `0`–`6`. Agent sayıyı bu adımlardan seçer (#42).

| # | Soru (tür) | Seçenekler | Seçilen | Komut |
|---|---|---|---|---|
| 1 | Package hazır mı? (Noul) | `The package defines every type, contract action, design variable, scale, asset and template this request needs.` | ≈ 1 | – |
| 2 | Hangi işlem? (Choice) | `add`, `select`, `set`, `remove`, `done` | `add` | – |
| 3 | Nereye? (Choice; tek seçenek, Jev'e gitmez) | `page` | `page` | `add(page)` |
| 4 | Hangi işlem? (Choice) | same five operations | `set` | – |
| 5 | Hangi alan? (Choice) | `identity`, `existence`, `geometry`, `layout`, `appearance`, … `structure` (23 domains) | `identity` | – |
| 6 | Hangi property? (Choice) | `id`, `name`, `role`, `tags`, `metadata` | `name` | – |
| 7 | Hangi değer? (Choice) | `generate with text model`, existing texts | `generate with text model` | – |
| 8 | Ad (text model) | – | `chat-app` | `set(identity.name, "chat-app")` |
| 9 | Hangi alan? (Choice) | 23 domains | `geometry` | – |
| 10 | Hangi grup? (Choice) | `position`, `size`, `transform`, `space` | `size` | – |
| 11 | Hangi property? (Choice) | `width`, `height`, `min`, `max`, `intrinsic`, `aspect-ratio` | `width` | – |
| 12 | Değerin türü? (Choice) | `constant`, `design variable`, `state or parameter`, `runtime value`, `condition`, `match`, `operator`\*, `function`\* | `constant` | – |
| 13 | Hangi değer? (Choice) | `fill`, `fit`, size scale steps | `fill` | `set(geometry.size.width, fill)` |
| 14 | #9–13 zinciri (Choice ×5) | same lists | `geometry` → `size` → `height` → `constant` → `fill` | `set(geometry.size.height, fill)` |
| 15 | Alan → property → tür → değer (Choice ×4) | values: `horizontal`, `vertical`, `wrap`, `grid`, `overlay`, `free` | `layout` → `flow` → `constant` → `horizontal` | `set(layout.flow, horizontal)` |
| 16 | Alan → grup → property → tür → değer (Choice ×5) | values: color variables `color.background`, `color.surface`, `color.sidebar`, … | `appearance` → `fill` → `color` → `design variable` → `color.background` | `set(appearance.fill.color, var(color.background))` |
| 17 | Alan → property → tür → capability (Choice ×6; thing `self` tek seçenek) | kinds: see #12; capabilities: ontology tree | `state` → `mode` → `runtime value` → `responsive` → `preference` → `color-scheme` | `set(state.mode, self.responsive.preference.color-scheme)` |
| 18 | Alan → property (Choice ×2) | `data` leaves: `value`, `object`, `collection`, `binding`, … | `data` → `binding` | – |
| 19 | Hangi contract data'ları? (Choice ×3, paralel; ad contract'tan; `messages()`'ın `sessionId`'si için henüz state yok) | `include`, `exclude` for `sessions()`, `messages()`, `models()` | `sessions()`, `models()` | `set(data.binding, { $sessions = sessions(), $models = models() })` |
| 20 | Alan → property (Choice ×2) | `state` leaves: `local`, `derived`, `binding`, `persistence`, … | `state` → `local` | – |
| 21 | Sonraki entry? → entry adı? (Choice ×2) | `add entry`, `finish`; `generate with text model`, existing texts (`sessionId`, `model`, `effort`, `title`, …) | `add entry` → `sessionId` | – |
| 22 | Type? (Choice) | `text`, `number`, `boolean`, `list`, `record`, types from `types.dsn` | `text` | – |
| 23 | İlk değerin türü? (Choice) | see #12 | `constant` | – |
| 24 | İlk değer? (Choice) | `none`, `""`, existing texts, `generate with text model` | `none` | – |
| 25 | #21–24 ×9, sonra Sonraki entry? → `finish` (Choice; yeni adlar text model; `$copied` burada değil, #41) | same lists; `$effort`: `low`, `medium`, `high` | `draft`, `model`, `effort`, `generation`, `sidebarOpen`, `menu`, `openPath`, `renamingId`, `renameText` | `set(state.local, { $sessionId: text = none, $draft = { text: "", attachments: [] }, $model = $models[0].value, $effort = medium, $generation = none, $sidebarOpen = true, $menu = none, $openPath = [], $renamingId = none, $renameText = "" })` |
| 26 | Alan → property → data → parameter → değer (Choice ×5) | contract data and its parameters; states | `data` → `binding` → `messages()` → `sessionId` → `$sessionId` | `set(data.binding, { $sessions = sessions(), $models = models(), $messages = messages(sessionId: $sessionId) })` |
| 27 | Alan → property (Choice ×2) | `state` leaves | `state` → `persistence` | – |
| 28 | Hangi state'ler kalıcı? (Choice ×10, paralel) | `include`, `exclude` for each state | `$model`, `$effort`, `$sidebarOpen` | `set(state.persistence, [$model, $effort, $sidebarOpen])` |
| 29 | Alan → property (Choice ×2) | `state` leaves | `state` → `derived` | – |
| 30 | Sonraki entry? (Choice) → entry adı (text model) | `add entry`, `finish` | `add entry` → `generating` | – |
| 31 | Değerin türü? (Choice) | see #12 | `operator`\* | – |
| 32 | Hangi operatör? (Choice) | `==`, `!=`, `<`, `<=`, `>`, `>=`, `and`, `or`, `not`, `in`, `??` | `in` | – |
| 33 | Sol tarafın türü? (Choice) | see #12 | `state or parameter` | – |
| 34 | Hangi değer? (Choice) | `$sessions`, `$models`, `$messages`, `$sessionId`, `$draft`, `$generation`, … | `$generation` | – |
| 35 | Hangi alan? (Choice) | action handle fields: `id`, `status` | `status` | – |
| 36 | Sağ tarafın türü? (Choice) | see #12 | `constant` | – |
| 37 | Hangi üyeler? (Choice ×5, paralel) | `include`, `exclude` for `pending`, `streaming`, `success`, `error`, `cancelled` | `pending`, `streaming` | – |
| 38 | #30–37 zinciri (text model + Choice ×~20), sonra Sonraki entry? → `finish` | same lists; `function`\* from `logic.functions` | `canSend` → `and` → `or` (`trim`, `!=`, `count`, `>`) → `every`; `finish` | `set(state.derived, { $generating = …, $canSend = (trim($draft.text) != "" or count($draft.attachments) > 0) and every($draft.attachments, item.upload.status == success) })` |
| 39 | Template aç ×5: yer, alan → property → değer (Choice), ad (text model) | `page`; `true`, `false` | `attachment-chip`, `block`, `message`, `session-item`, `slider` | for each: `add(page)`, `set(identity.name, "…")`, `set(structure.template, true)` |
| 40 | Parameter'lar: her entry'de Sonraki entry?, ad, type, default (Choice; yeni adlar text model) | `text`, `number`, `boolean`, `object`, `collection`, `binding`, `action`, unions | `file`, `removable`, `block`, `message`, `session`, `renaming`, `renameText`, `value`, `steps`, `label` | attachment-chip: `set(structure.parameters, { $file: object, $removable: boolean = false })` · block: `set(structure.parameters, { $block: object })` · message: `set(structure.parameters, { $message: object })` · session-item: `set(structure.parameters, { $session: object, $renaming: boolean = false, $renameText: binding })` · slider: `set(structure.parameters, { $value: binding, $steps: collection, $label: text })` |
| 41 | Local state ve custom event'ler (Choice; yeni adlar text model) | existing texts, `generate with text model` | `copied`, `remove`, `regenerate`, `edit`, `menu`, `rename`, `rename-cancel` | message, block: `set(state.local, { $copied: boolean = false })` · attachment-chip: `set(events.custom, [remove])` · message: `set(events.custom, [regenerate, edit])` · session-item: `set(events.custom, [menu, rename, rename-cancel])` |
| 42 | Hangi değer? (Choice; `select(attachment-chip)` ve `layout` → `distribution` → `gap` → `constant` zincirinden sonra) | spacing scale: `0`, `2`, `4`, `6`, `8`, `10`, `12`, `16`, `20`, `24`, `120` | `8` | `set(layout.distribution.gap, 8)` |
| 43 | attachment-chip: kalan 9 zincir (Choice) | scale steps, `color.*` variables | – | `set(layout.flow, horizontal)`, `set(layout.distribution.padding, 6)`, `set(layout.distribution.alignment, center)`, `set(geometry.size.height, 44)`, `set(geometry.size.max.width, 220)`, `set(appearance.fill.color, var(color.surface))`, `set(appearance.border.width, 1)`, `set(appearance.border.color, var(color.border))`, `set(appearance.border.radius, 10)` |
| 44 | Child ×5: yer, zincirler (Choice; `"image/"` text model) | `inside(attachment-chip)`, `inside(info)`, `after(…)`; `function`\*; icon assets | `thumbnail`, `file-icon`, `info`, `name`, `progress` | thumbnail: `set(existence.mounted, startsWith($file.type, "image/"))`, `set(content.image.source, $file.previewUrl)`, `set(content.image.fit, cover)`, `set(geometry.size.width, 32)`, `set(geometry.size.height, 32)`, `set(appearance.border.radius, 6)`, `set(appearance.clipping, true)` · file-icon: `set(existence.mounted, not startsWith($file.type, "image/"))`, `set(content.vector, file)`, `set(geometry.size.width, 20)`, `set(geometry.size.height, 20)` · info: `set(layout.child.grow, 1)`, `set(layout.flow, vertical)` · name: `set(content.text.value, $file.name)`, `set(content.text.size, 13)`, `set(content.text.wrapping, none)`, `set(content.text.overflow, ellipsis)` · progress: `set(existence.visible, $file.upload.status == pending)`, `set(geometry.size.width, $file.upload.progress * 100%)`, `set(geometry.size.height, 2)`, `set(appearance.fill.color, var(color.primary))` |
| 45 | Nereye? (Choice) | `inside(attachment-chip)`, `inside(info)`, `before(thumbnail)`, `after(info)`, … | `after(info)` | `add(after(info))` |
| 46 | Ad? (Choice; ad #41'de var, text model çağrılmaz) | `generate with text model`, existing texts | `remove` | `set(identity.name, "remove")` |
| 47 | Alan → property → değer (Choice ×3) | templates: `button`, `dropdown`, `menu`, `attachment-chip`, `block`, `message`, `session-item`, `slider` | `structure` → `instance` → `button` | `set(structure.instance, button)` |
| 48 | Hangi alan? (Choice) | `arguments`, 23 domains | `arguments` | – |
| 49 | Hangi argument? (Choice) | `label`, `icon`, `size`, `variant`, `content`, `loading`, `enabled`, `action` | `variant` | – |
| 50 | Hangi değer? (Choice) | `primary`, `secondary`, `ghost`, `danger` | `ghost` | `set(variant, ghost)` |
| 51 | #48–50 ×4 (Choice; label text model) | `sm`, `md`, `lg` · `text`, `icon-text`, `text-icon`, `icon` · vector assets | `sm`, `icon`, `close`, `"Remove"` | `set(size, sm)`, `set(content, icon)`, `set(icon, close)`, `set(label, "Remove")` |
| 52 | Zincir (Choice ×4) | parameters: `$file`, `$removable` | `existence` → `mounted` → `state or parameter` → `$removable` | `set(existence.mounted, $removable)` |
| 53 | block: child ×4; `mounted` koşulu `==` ile (Choice) | block types from `parse`: `paragraph`, `heading`, `list`, `code` | `paragraph`, `heading`, `list`, `code` | each: `add(inside(block))`, `set(existence.mounted, $block.type == …)` · paragraph: `set(content.text.value, $block.text)`, `set(content.text.size, 15)`, `set(content.text.line-height, 1.6)`, `set(content.text.selection, true)`, `set(content.text.runs, $block.runs)` · heading: `set(content.text.value, $block.text)`, `set(content.text.weight, 600)`, `set(content.text.runs, $block.runs)` · list: `set(layout.flow, vertical)`, `set(layout.distribution.gap, 4)`, `set(layout.distribution.padding, { left: 20 })` · code: `set(layout.flow, vertical)`, `set(appearance.fill.color, var(color.code-background))`, `set(appearance.border.radius, 8)`, `set(appearance.clipping, true)` |
| 54 | heading size: tür → konu → kollar (Choice ×~11) | `match`; subjects: `$block.level`, …; keys: number steps, `_`; values: font size scale | `match` → `$block.level` → `1`: `22`, `2`: `19`, `_`: `16` | `set(content.text.size, match $block.level { 1: 22, 2: 19, _: 16 })` |
| 55 | list-item → marker, block (Choice; alias'lar ve marker'ın iki text'i text model) | `condition`, `text template`\*; templates | `list-item`, `marker`, `block` | list-item: `add(inside(list))`, `set(structure.each, $block.items as $li)`, `set(layout.flow, horizontal)`, `set(layout.distribution.gap, 8)` · marker: `set(content.text.value, $block.ordered ? "{index + 1}." : "•")` · block: `set(structure.instance, block)`, `set(block, $child)`, `set(structure.each, $li.blocks as $child)` |
| 56 | code-header → language, copy-code; code-body (Choice; `"Copied"`, `"Copy"` text model) | button arguments; font variables | `code-header`, `language`, `copy-code`, `code-body` | code-header: `add(inside(code))`, `set(layout.flow, horizontal)`, `set(layout.distribution.padding, { horizontal: 12, vertical: 6 })`, `set(layout.distribution.alignment, center)` · language: `set(layout.child.grow, 1)`, `set(content.text.value, $block.language)`, `set(content.text.size, 12)`, `set(content.text.fill, var(color.text-muted))` · copy-code: `set(structure.instance, button)`, `set(variant, ghost)`, `set(size, sm)`, `set(content, icon-text)`, `set(icon, $copied ? check : copy)`, `set(label, $copied ? "Copied" : "Copy")` · code-body: `add(after(code-header))`, `set(scroll.scrollable, true)`, `set(scroll.axis, horizontal)`, `set(layout.distribution.padding, 12)`, `set(content.text.value, $block.text)`, `set(content.text.font, mono)`, `set(content.text.size, 13)`, `set(content.text.wrapping, none)`, `set(content.text.selection, true)`, `set(content.text.runs, highlight($block.text, $block.language))` |
| 57 | message root (Choice) | `role` values: `user`, `assistant`; alignments | – | `select(message)`, `set(identity.id, $message.id)`, `set(layout.flow, vertical)`, `set(layout.distribution.gap, 8)`, `set(layout.distribution.alignment, $message.role == user ? end : start)` |
| 58 | attachments → attachment-chip (Choice; alias text model) | templates | `attachments`, `attachment-chip` | attachments: `add(inside(message))`, `set(existence.mounted, count($message.attachments) > 0)`, `set(layout.flow, wrap)`, `set(layout.distribution.gap, 8)` · attachment-chip: `set(structure.instance, attachment-chip)`, `set(file, $f)`, `set(structure.each, $message.attachments as $f)` |
| 59 | bubble; üç koşul aynı `role` koşulunu kurar (Choice) | spacing, size, color variables | `bubble` | `add(after(attachments))`, `set(layout.flow, vertical)`, `set(layout.distribution.gap, 12)`, `set(layout.distribution.padding, $message.role == user ? { horizontal: 16, vertical: 10 } : 0)`, `set(geometry.size.max.width, $message.role == user ? 80% : fill)`, `set(appearance.fill.color, $message.role == user ? var(color.user-bubble) : var(color.transparent))`, `set(appearance.border.radius, 18)` |
| 60 | bubble child ×4 (Choice; `"Thinking…"`, `"Stopped"`, alias text model) | message status: `pending`, `streaming`, `done`, `stopped`, `error`; `parse` formats | `thinking`, `block`, `caret`, `stopped-note` | thinking: `set(existence.mounted, $message.status == pending)`, `set(content.text.value, "Thinking…")`, `set(content.text.size, 15)`, `set(content.text.fill, var(color.shimmer))`, `set(motion.animation, { gradient-offset: -100% → 100%, duration: 1.5s, repeat: infinite })` · block: `set(structure.instance, block)`, `set(block, $b)`, `set(structure.each, parse($message.text, markdown) as $b)` · caret: `set(existence.visible, $message.status == streaming)`, `set(geometry.size.width, 8)`, `set(geometry.size.height, 16)`, `set(appearance.fill.color, var(color.text))`, `set(motion.animation, { opacity: 1 → 0, duration: 500ms, repeat: infinite, alternate: true })` · stopped-note: `set(existence.mounted, $message.status == stopped)`, `set(content.text.value, "Stopped")`, `set(content.text.size, 13)`, `set(content.text.fill, var(color.text-muted))` |
| 61 | error → error-text, retry (Choice; `"Retry"` text model) | – | `error`, `error-text`, `retry` | error: `set(existence.mounted, $message.status == error)`, `set(layout.flow, horizontal)`, `set(layout.distribution.gap, 8)`, `set(layout.distribution.alignment, center)` · error-text: `set(content.text.value, $message.error)`, `set(content.text.size, 14)`, `set(content.text.fill, var(color.danger))` · retry: `set(structure.instance, button)`, `set(variant, secondary)`, `set(size, sm)`, `set(content, icon-text)`, `set(icon, refresh)`, `set(label, "Retry")` |
| 62 | message-actions → copy, regenerate, edit (Choice; `"Copy"` mevcut, `"Regenerate"`, `"Edit"` text model) | capabilities of `self`, `@message`; status values | `message-actions`, `copy`, `regenerate`, `edit` | message-actions: `add(after(bubble))`, `set(existence.visible, (@message.interaction.pointer.hovered or @message.interaction.focus.focus-within) and $message.status in [done, stopped])`, `set(layout.flow, horizontal)`, `set(layout.distribution.gap, 2)` · all three: `set(structure.instance, button)`, `set(variant, ghost)`, `set(size, sm)`, `set(content, icon)` · copy: `set(icon, $copied ? check : copy)`, `set(label, "Copy")` · regenerate: `set(icon, refresh)`, `set(label, "Regenerate")`, `set(existence.mounted, $message.role == assistant)` · edit: `set(icon, pencil)`, `set(label, "Edit")`, `set(existence.mounted, $message.role == user)` |
| 63 | session-item root: 10 zincir (Choice) | – | – | `select(session-item)`, `set(identity.id, $session.id)`, `set(manipulation.selectable, true)`, `set(interaction.focus.focusable, true)`, `set(layout.flow, horizontal)`, `set(layout.distribution.gap, 4)`, `set(layout.distribution.padding, { horizontal: 10, vertical: 8 })`, `set(layout.distribution.alignment, center)`, `set(appearance.border.radius, 8)`, `set(accessibility.role, option)`, `set(accessibility.state, { selected: self.manipulation.selected })` |
| 64 | fill color: iç içe koşul (Choice ×~15) | capabilities for conditions; color variables for branches | `condition` → `self.manipulation.selected` → `color.item-selected` → `condition` → `self.interaction.pointer.hovered` → `color.item-hover` → `color.transparent` | `set(appearance.fill.color, self.manipulation.selected ? var(color.item-selected) : self.interaction.pointer.hovered ? var(color.item-hover) : var(color.transparent))` |
| 65 | title, title-input, more (Choice; `"More"` text model) | parameters; capabilities of `@session-item` | `title`, `title-input`, `more` | title: `set(existence.mounted, not $renaming)`, `set(layout.child.grow, 1)`, `set(content.text.value, $session.title)`, `set(content.text.size, 14)`, `set(content.text.wrapping, none)`, `set(content.text.overflow, ellipsis)`, `set(content.text.fill, var(color.text))` · title-input: `set(existence.mounted, $renaming)`, `set(layout.child.grow, 1)`, `set(input.value, $renameText)`, `set(interaction.focus.autofocus, true)` · more: `set(structure.instance, button)`, `set(variant, ghost)`, `set(size, sm)`, `set(content, icon)`, `set(icon, more)`, `set(label, "More")`, `set(existence.visible, @session-item.interaction.pointer.hovered or @session-item.interaction.focus.focus-within)` |
| 66 | slider root (Choice; derived adları text model) | `function`\*: `indexOf`, `count`; `operator`\* | – | `select(slider)`, `set(state.binding, { $value ↔ value })`, `set(state.derived, { $index = indexOf($steps, $value), $ratio = $index / (count($steps) - 1) })`, `set(layout.flow, vertical)`, `set(layout.distribution.gap, 4)`, `set(geometry.size.width, 120)`, `set(interaction.focus.focusable, true)`, `set(accessibility.role, slider)`, `set(accessibility.label, $label)`, `set(accessibility.value, { now: $index, min: 0, max: count($steps) - 1, text: $value })` |
| 67 | track → filled, thumb; value-label (Choice; `text template`\*'in metni text model) | things: `@track`, `@slider`; capabilities; `color.thumb` | `track`, `filled`, `thumb`, `value-label` | track: `set(geometry.size.width, fill)`, `set(geometry.size.height, 4)`, `set(appearance.fill.color, var(color.track))`, `set(appearance.border.radius, 2)` · filled: `set(geometry.size.width, $ratio * 100%)`, `set(geometry.size.height, fill)`, `set(appearance.fill.color, var(color.primary))`, `set(appearance.border.radius, 2)` · thumb: `set(geometry.position.absolute, true)`, `set(geometry.position.y, -6)`, `set(geometry.position.x, $ratio * @track.geometry.space.bounds(local).width - 8)`, `set(geometry.size.width, 16)`, `set(geometry.size.height, 16)`, `set(appearance.fill.color, var(color.thumb))`, `set(appearance.border.width, 1)`, `set(appearance.border.color, var(color.border))`, `set(appearance.border.radius, 8)`, `set(appearance.effect.shadow, @slider.interaction.focus.focus-visible ? { spread: 3, color: var(color.focus) } : { y: 1, blur: 2, color: var(color.shadow) })`, `set(manipulation.draggable, { axis: x, bounds: @track })`, `set(motion.transition, { properties: [x], duration: 120ms })` · value-label: `add(after(track))`, `set(content.text.value, "{$label}: {$value}")`, `set(content.text.size, 11)`, `set(content.text.fill, var(color.text-muted))` |
| 68 | sidebar: 11 zincir (Choice; dar ekran koşulları `self.responsive.viewport.width` ile) | placements; scale steps; `color.*` | `inside(chat-app)` | `add(inside(chat-app))`, `set(geometry.size.width, 260)`, `set(geometry.size.height, fill)`, `set(layout.flow, vertical)`, `set(layout.distribution.gap, 8)`, `set(layout.distribution.padding, 12)`, `set(appearance.fill.color, var(color.sidebar))`, `set(accessibility.role, navigation)`, `set(geometry.position.fixed, self.responsive.viewport.width < 768)`, `set(geometry.position.x, 0)`, `set(geometry.position.y, 0)`, `set(existence.visible, self.responsive.viewport.width >= 768 or $sidebarOpen)` |
| 69 | new-chat instance (Choice; `"New chat"` text model) | templates; `button` arguments | `inside(sidebar)` | `add(inside(sidebar))`, `set(structure.instance, button)`, `set(variant, secondary)`, `set(content, icon-text)`, `set(icon, plus)`, `set(label, "New chat")`, `set(geometry.size.width, fill)` |
| 70 | session-list: 10 zincir (Choice) | – | `after(new-chat)` | `add(after(new-chat))`, `set(layout.child.grow, 1)`, `set(layout.flow, vertical)`, `set(layout.distribution.gap, 16)`, `set(scroll.scrollable, true)`, `set(scroll.axis, vertical)`, `set(scroll.virtualization, true)`, `set(data.pagination, $sessions)`, `set(manipulation.selection, { mode: single, value: $sessionId })`, `set(interaction.focus.focus-scope, { navigation: vertical-arrows })`, `set(accessibility.role, listbox)` |
| 71 | skeleton: 7 zincir (Choice) | data status: `loading`, `empty`, `error`, `ready` | `inside(session-list)` | `add(inside(session-list))`, `set(existence.mounted, $sessions.status == loading)`, `set(structure.each, [1, 2, 3, 4, 5, 6])`, `set(geometry.size.width, fill)`, `set(geometry.size.height, 32)`, `set(appearance.fill.gradient, var(color.skeleton))`, `set(appearance.border.radius, 8)`, `set(motion.animation, { gradient-offset: -100% → 100%, duration: 1.2s, repeat: infinite })` |
| 72 | group → group-title, session-item instance (Choice; alias'lar text model) | `function`\*: `groupBy`, `relativeDay`; `session-item` parameters | `after(skeleton)` | group: `add(after(skeleton))`, `set(structure.each, groupBy($sessions, relativeDay(item.updatedAt)) as $group)`, `set(layout.flow, vertical)`, `set(layout.distribution.gap, 2)` · group-title: `set(content.text.value, $group.key)`, `set(content.text.size, 12)`, `set(content.text.weight, 600)`, `set(content.text.fill, var(color.text-muted))`, `set(layout.distribution.padding, { horizontal: 10 })` · session-item: `set(structure.instance, session-item)`, `set(session, $s)`, `set(renaming, $renamingId == $s.id)`, `set(renameText, $renameText)`, `set(structure.each, $group.items as $s)` |
| 73 | main, header → sidebar-toggle, title (Choice; `"Toggle sidebar"` text model, `"New chat"` mevcut) | `function`\*: `find`; `operator`\* | `after(sidebar)` | main: `add(after(sidebar))`, `set(layout.child.grow, 1)`, `set(layout.flow, vertical)`, `set(layout.distribution.alignment, center)` · header: `set(geometry.size.width, fill)`, `set(layout.flow, horizontal)`, `set(layout.distribution.gap, 8)`, `set(layout.distribution.padding, 12)`, `set(layout.distribution.alignment, center)` · sidebar-toggle: `set(structure.instance, button)`, `set(variant, ghost)`, `set(content, icon)`, `set(icon, sidebar)`, `set(label, "Toggle sidebar")`, `set(existence.visible, self.responsive.viewport.width < 768)` · title: `set(content.text.value, find($sessions, item.id == $sessionId).title ?? "New chat")`, `set(content.text.size, 14)`, `set(content.text.weight, 600)`, `set(content.text.wrapping, none)`, `set(content.text.overflow, ellipsis)` |
| 74 | thread: 8 zincir (Choice; `atBottom` text model) | capabilities of `self`; `accessibility.live-region` values | `after(header)` | `add(after(header))`, `set(layout.child.grow, 1)`, `set(geometry.size.width, fill)`, `set(scroll.scrollable, true)`, `set(scroll.axis, vertical)`, `set(scroll.virtualization, true)`, `set(state.derived, { $atBottom = self.scroll.offset.y >= self.scroll.extent.y - 24 })`, `set(accessibility.role, log)`, `set(accessibility.live-region, polite)` |
| 75 | empty-state → greeting, suggestion (Choice; 4 metin text model) | status values; `button` arguments | `inside(thread)` | empty-state: `add(inside(thread))`, `set(existence.mounted, $sessionId == none or $messages.status == empty)`, `set(layout.flow, vertical)`, `set(layout.distribution.gap, 16)`, `set(layout.distribution.alignment, center)`, `set(layout.distribution.padding, { top: 120 })` · greeting: `set(content.text.value, "How can I help?")`, `set(content.text.size, 28)`, `set(content.text.weight, 600)` · suggestion: `set(structure.instance, button)`, `set(variant, secondary)`, `set(content, text)`, `set(label, item)`, `set(structure.each, ["Summarize a document", "Write an email", "Explain some code"])` |
| 76 | messages-loading, messages-error (Choice; skeleton için #71 tekrarlanır, kopyalama komutu yok; hata metni text model) | status values | `after(empty-state)` | messages-loading: `add(after(empty-state))`, `set(existence.mounted, $messages.status == loading)`, `add(inside(messages-loading))` + the 7 `set`s of #71 · messages-error: `set(existence.mounted, $messages.status == error)`, `set(content.text.value, "Messages could not be loaded.")` |
| 77 | column → message instance (Choice; alias text model) | templates | `after(messages-error)` | column: `set(geometry.size.width, fill)`, `set(geometry.size.max.width, 768)`, `set(geometry.position.alignment, center)`, `set(layout.flow, vertical)`, `set(layout.distribution.gap, 24)`, `set(layout.distribution.padding, { vertical: 24, horizontal: 16 })` · message: `add(inside(column))`, `set(structure.instance, message)`, `set(message, $m)`, `set(structure.each, $messages as $m)` |
| 78 | jump-to-bottom instance (Choice; `"Scroll to bottom"` text model) | `button` arguments | `after(column)` | `add(after(column))`, `set(structure.instance, button)`, `set(variant, secondary)`, `set(content, icon)`, `set(icon, arrow-down)`, `set(label, "Scroll to bottom")`, `set(existence.visible, not $atBottom)`, `set(geometry.position.absolute, true)`, `set(geometry.position.alignment, bottom-center)`, `set(geometry.transform.translate, { y: -16 })` |
| 79 | composer: 12 zincir (Choice) | capabilities of `self`; `dashed`, `solid` | `after(thread)` | `add(after(thread))`, `set(geometry.size.width, fill)`, `set(geometry.size.max.width, 768)`, `set(layout.flow, vertical)`, `set(layout.distribution.gap, 8)`, `set(layout.distribution.padding, 12)`, `set(appearance.fill.color, var(color.surface))`, `set(appearance.border.width, 1)`, `set(appearance.border.radius, 20)`, `set(appearance.border.color, self.interaction.focus.focus-within ? var(color.focus) : var(color.border))`, `set(appearance.border.style, self.manipulation.drag-over ? dashed : solid)`, `set(appearance.effect.shadow, { y: 2, blur: 8, color: var(color.shadow) })`, `set(manipulation.droppable, { accepts: files })` |
| 80 | draft-attachments → attachment-chip instance (Choice) | templates | `inside(composer)` | draft-attachments: `add(inside(composer))`, `set(existence.mounted, count($draft.attachments) > 0)`, `set(layout.flow, wrap)`, `set(layout.distribution.gap, 8)` · attachment-chip: `set(structure.instance, attachment-chip)`, `set(file, $f)`, `set(removable, true)`, `set(structure.each, $draft.attachments as $f)` |
| 81 | text-input: 12 zincir (Choice; `"Message"` placeholder'da text model, label'da mevcut) | `input.type` values | `after(draft-attachments)` | `add(after(draft-attachments))`, `set(input.type, multiline)`, `set(input.value, $draft.text)`, `set(input.placeholder, "Message")`, `set(interaction.focus.autofocus, true)`, `set(geometry.size.width, fill)`, `set(geometry.size.height, fit)`, `set(geometry.size.max.height, 200)`, `set(scroll.scrollable, true)`, `set(scroll.axis, vertical)`, `set(content.text.size, 15)`, `set(content.text.line-height, 1.5)`, `set(accessibility.label, "Message")` |
| 82 | controls → attach, model, effort, spacer, send (Choice; 5 metin text model) | templates: `button`, `dropdown`, `slider`; their arguments | `after(text-input)` | controls: `set(layout.flow, horizontal)`, `set(layout.distribution.gap, 8)`, `set(layout.distribution.alignment, center)` · attach: `set(structure.instance, button)`, `set(variant, ghost)`, `set(content, icon)`, `set(icon, paperclip)`, `set(label, "Attach files")` · model: `set(structure.instance, dropdown)`, `set(options, $models)`, `set(value, $model)`, `set(placeholder, "Model")` · effort: `set(structure.instance, slider)`, `set(value, $effort)`, `set(steps, [low, medium, high])`, `set(label, "Effort")` · spacer: `set(layout.child.grow, 1)` · send: `set(structure.instance, button)`, `set(variant, primary)`, `set(content, icon)`, `set(icon, $generating ? stop : arrow-up)`, `set(label, $generating ? "Stop" : "Send")`, `set(enabled, $generating or $canSend)` |
| 83 | backdrop, menu instance (Choice) | `menu` arguments; anchor placements | `after(main)` | backdrop: `add(after(main))`, `set(existence.mounted, $menu != none)`, `set(geometry.position.fixed, true)`, `set(geometry.size.fill, true)`, `set(appearance.fill.color, var(color.transparent))` · menu: `add(after(backdrop))`, `set(structure.instance, menu)`, `set(items, $menu.items)`, `set(level, 0)`, `set(existence.mounted, $menu != none)`, `set(geometry.position.fixed, true)`, `set(geometry.position.anchor, { to: $menu.at, placement: right-bottom, flip: true, shift: true })` |
| 84 | Hangi işlem? (Choice) | same five operations | `select` | – |
| 85 | Hangi thing? (Choice) | things in the document | `sidebar-toggle` | `select(sidebar-toggle)` |
| 86 | Hangi alan? → hangi argument? (Choice ×2) | `arguments`, 23 domains; `label`, `icon`, `size`, `variant`, `content`, `loading`, `enabled`, `action` | `arguments` → `action` | – |
| 87 | Değerin türü? (Choice) | `action`, `action list` | `action` | – |
| 88 | Hangi action? (Choice) | state: `set`, `let`, `toggle`, `increment`, `add`, `remove`, `undo`, `redo` · screen: `show`, `hide`, `focus`, `scroll`, `navigate`, `open`, `close`, `copy` · backend: `invoke`, `cancel`, `reload` · event: `emit`, `prevent`, `stop` · control: `if`, `match`, `each`, `after`, `every`, `debounce`, `throttle` | `toggle` | – |
| 89 | Hangi state? (Choice; tek boolean state, Jev'e gitmez) | `$sidebarOpen` | `$sidebarOpen` | `set(action, toggle $sidebarOpen)` |
| 90 | Template içi handler'lar ×10 (#85–89 zinciri) | `action` argument of `button`; keyboard and `logic.when` events; parameters; local states | `remove`, `retry`, `regenerate`, `edit`, `more`, `title-input` ×3, `copy`, `copy-code` | remove: `set(action, emit remove)` · retry, regenerate: `set(action, emit regenerate)` · edit: `set(action, emit edit)` · more: `set(action, emit menu)` · title-input: `set(interaction.keyboard.key("Enter"), emit rename)`, `set(interaction.keyboard.key("Escape"), emit rename-cancel)`, `set(logic.when(not self.interaction.focus.focused), emit rename-cancel)` · copy: `set(action, [copy $message.text, set $copied = true, after 2s do set $copied = false])` · copy-code: `set(action, [copy $block.text, set $copied = true, after 2s do set $copied = false])` |
| 91 | slider handler'ları ×6 (zincir; tuşlar engine'in tuş listesinden) | keys; `function`\*: `round`, `max`, `min`, `count` | `track`, `thumb`, `slider` | track: `set(interaction.pointer.press, set $value = $steps[round(self.interaction.pointer.position(local).x / self.geometry.space.bounds(local).width * (count($steps) - 1))])` · thumb: `set(interaction.pointer.move, if self.manipulation.dragging then set $value = $steps[round(@track.interaction.pointer.position(local).x / @track.geometry.space.bounds(local).width * (count($steps) - 1))])` · slider: `set(interaction.keyboard.key("ArrowLeft"), set $value = $steps[max($index - 1, 0)])`, `set(interaction.keyboard.key("ArrowRight"), set $value = $steps[min($index + 1, count($steps) - 1)])`, `set(interaction.keyboard.key("Home"), set $value = $steps[0])`, `set(interaction.keyboard.key("End"), set $value = $steps[count($steps) - 1])` |
| 92 | Yeni chat ×2 (zincir; modifier'lar Choice ×4, paralel) | keys; `include`, `exclude` for `cmd`, `shift`, `alt`, `ctrl` | `O` + `cmd`, `shift` | new-chat: `set(action, [set $sessionId = none, set $draft = { text: "", attachments: [] }, focus @text-input])` · chat-app: `set(interaction.keyboard.shortcut("cmd+shift+O"), [set $sessionId = none, set $draft = { text: "", attachments: [] }, focus @text-input])` |
| 93 | session-item instance ×5 (zincir; menu item alanları `menu` template'inden, id'ler ve label'lar text model) | `menu` item fields: `id`, `label`, `action`, …; contract actions | `group/session-item` | `select(group/session-item)` · `set(interaction.pointer.click, if self.responsive.viewport.width < 768 then set $sidebarOpen = false)` · `set(interaction.pointer.context, set $menu = { at: self.interaction.pointer.position(viewport), session: $s, items: [{ id: "rename", label: "Rename", action: [set $renamingId = $s.id, set $renameText = $s.title, set $menu = none] }, { id: "delete", label: "Delete", action: [invoke deleteSession(id: $s.id), if $s.id == $sessionId then set $sessionId = none, set $menu = none] }] })` · `set(events.on.menu, …)` with the same action · `set(events.on.rename, [invoke renameSession(id: $s.id, title: $renameText), set $renamingId = none])` · `set(events.on.rename-cancel, set $renamingId = none)` |
| 94 | Menu'yü kapatma ×2 (zincir) | – | `backdrop`, `chat-app` | backdrop: `set(interaction.pointer.press, set $menu = none)` · chat-app: `set(interaction.keyboard.key("Escape"), if $menu != none then set $menu = none else if $generating then [cancel $generation, set $reply.status = stopped, set $generation = none])` |
| 95 | Dosyalar ×5 (zincir; `add-file` text model) | contract actions; `system.file`; record fields | `attach`, `composer`, `text-input`, `draft-attachments/attachment-chip` | attach: `set(action, [open system.file { multiple: true }, emit add-file])` · composer: drop event → `emit add-file` · text-input: paste event → `emit add-file` · composer: `set(events.on.add-file, add { localId: uid(), name: file.name, type: file.type, size: file.size, previewUrl: file, upload: invoke uploadFile(file) } to $draft.attachments)` · draft-attachments/attachment-chip: `set(events.on.remove, [if $f.upload.status == pending then cancel $f.upload, remove $f from $draft.attachments])` |
| 96 | Gönderme ×3 (zincir; `submit`, `reply` text model) | contract action `sendMessage` and its parameters | `chat-app`, `text-input`, `send` | chat-app: `set(state.derived, { …, $reply = find($messages, item.id == $generation.id) })` · text-input: `set(interaction.keyboard.key("Enter"), if not self.interaction.keyboard.modifiers.shift and not self.interaction.keyboard.composition then emit submit)` · send: `set(action, if $generating then [cancel $generation, set $reply.status = stopped, set $generation = none] else emit submit)` · chat-app: `set(events.on.submit, if $canSend and not $generating then [add { id: uid(), role: user, text: $draft.text, attachments: $draft.attachments, status: done } to $messages, set $generation = invoke sendMessage(sessionId: $sessionId, text: $draft.text, attachmentIds: map($draft.attachments, item.upload.id), model: $model, effort: $effort), add { id: $generation.id, role: assistant, text: "", status: pending } to $messages, set $draft = { text: "", attachments: [] }, scroll @thread end])` |
| 97 | Stream ×4 (zincir) | handle statuses; `lifecycle` leaves | `chat-app`, `thread` | chat-app: chunk event of `$generation` → `[if $sessionId == none then set $sessionId = chunk.sessionId, set $reply.text = "{$reply.text}{chunk.text}", set $reply.status = streaming]` · `set(logic.when($generation.status == success), [set $reply.status = done, set $generation = none])` · `set(logic.when($generation.status == error), [set $reply.status = error, set $reply.error = $generation.error, set $generation = none])` · thread: `set(lifecycle.update, if $atBottom then scroll @thread end)` |
| 98 | message instance ×2 (zincir) | contract action `regenerate` | `column/message` | `select(column/message)` · `set(events.on.regenerate, [set $generation = invoke regenerate(sessionId: $sessionId, messageId: $m.id), set $m.text = "", set $m.status = pending])` · `set(events.on.edit, [set $draft.text = $m.text, focus @text-input])` |
| 99 | suggestion, jump-to-bottom (zincir) | – | `suggestion`, `jump-to-bottom` | suggestion: `set(action, [set $draft.text = item, focus @text-input])` · jump-to-bottom: `set(action, scroll @thread end)` |
| 100 | Session değişince messages (soru yok) | – | – | – (`$messages` is bound to `$sessionId` in #26; the core reloads it) |
| 101 | Session değişince dar ekranda sidebar kapanır | – | – | – (covered by `interaction.pointer.click` in #93) |
| 102 | Bitti mi? (Noul ×10 ∥ Score) | see Bitti kontrolü | all above the threshold | – |
| 103 | Hangi işlem? (Choice) | same five operations | `done` | – |

### Text model çağrıları

Text model sadece text değerleri için çağrılır, çünkü sonlu bir seçenek kümesi olmayan tek type text'tir. Symbol'ler, union'lar, variable'lar, ölçekler, icon'lar, state'ler ve thing'ler hep Choice ile seçilir. Aynı metin belgede zaten varsa (contract'taki bir ad, önceki bir ad ya da label) agent onu Choice ile seçer ve text model'i çağırmaz.

| Değer | Adet | Neden |
|---|---|---|
| Görünen metinler: `"New chat"`, `"Toggle sidebar"`, `"How can I help?"`, `"Summarize a document"`, `"Write an email"`, `"Explain some code"`, `"Messages could not be loaded."`, `"Scroll to bottom"`, `"Message"`, `"Attach files"`, `"Model"`, `"Effort"`, `"Stop"`, `"Send"`, `"Rename"`, `"Delete"`, `"Remove"`, `"Copy"`, `"Copied"`, `"Thinking…"`, `"Stopped"`, `"Retry"`, `"Regenerate"`, `"Edit"`, `"More"`, `"•"` | 26 | Label, placeholder ve mesajlar serbest metindir. |
| Interpolasyon metinleri: `"{index + 1}."`, `"{$label}: {$value}"` | 2 | Sabit kısım text model'den gelir, `{…}` yuvaları Choice ile kurulur. |
| Diğer text sabitleri: `"image/"`, menu item id'leri `"rename"`, `"delete"` | 3 | Contract'ta ya da bir union'da karşılıkları yok. |
| Thing adları: `chat-app`, `sidebar`, `session-list`, … | ~59 | 77 thing'in 18'i belgede zaten olan bir adı alır: `session-item`, `title`, `block`, `remove` gibi. |
| Diğer adlar: state (`draft`, `generation`, `reply`, …), parameter (`file`, `renaming`, …), custom event (`add-file`, `submit`, …), alias (`$s`, `$m`, …), record alanı (`at`, `localId`, `upload`) | ~34 | Tanımlanan her yeni ad bir text'tir. |
| **Toplam** | **~124** | |

Belgede zaten olduğu için text model'e gitmeyen metinler: title'daki `"New chat"`, text-input'un `accessibility.label`'ı `"Message"`, message'daki copy button'ının `"Copy"`'si ve boş text `""`. Çağrıların çoğu adlardan gelir; adların sayısı Jev'in hangi mevcut adı seçtiğine göre biraz değişir.

### Bitti kontrolü

Checker temizken, `done` seçilmeden önce (#102) şu sorular aynı state'e karşı paralel sorulur.

**Noul** (her biri 0..1 döner):

1. Solda session'ları listeleyen ve kaydırılan bir liste var.
2. Listenin üstünde yeni bir chat başlatan bir button var.
3. Session'lar yeniden adlandırılabiliyor ve silinebiliyor.
4. User ve assistant message'ları birbirinden ayrı görünüyor.
5. Assistant cevabı stream geldikçe message'ın text'i büyüyor.
6. Generation sürerken send button'ı stop'a dönüşüyor ve generation'ı durduruyor.
7. Composer'da dosya eklenebiliyor ve yüklenen dosyalar görünüyor.
8. Composer'da model ve effort seçilebiliyor.
9. Session listesinin ve thread'in loading, empty ve error durumları var.
10. Dar ekranda sidebar açılıp kapanabiliyor.

**Score** rubric'i:

| Kriter | Yüksek puan |
|---|---|
| İstek | İstenen her parça var, fazlası yok. |
| Durumlar | loading, empty, error, pending, streaming ve stopped ayrı ayrı tasarlanmış. |
| Erişilebilirlik | Etkileşimli her thing'in role'ü ve label'ı var; her şey klavyeyle kullanılabiliyor. |
| Tutarlılık | Renkler variable'lardan, sayılar ölçeklerden geliyor; aynı iş aynı template ile yapılıyor. |

Karar: Noul'ların hepsi yüksekse (örneğin ≥ 0.9) ve Score eşiğin üstündeyse agent `done` seçer. Değilse en düşük Noul'un ifadesi bir sonraki `Hangi işlem?` sorusunun state'ine eklenir. Eşikler bir tasarım kararıdır; buradakiler örnektir.

### Zorlanılan yerler

1. **Template kapsamı.** language.md'ye göre template dışarıdaki `$` değerlerini göremez; engine de bunları template içinde seçenek olarak sunmaz. Sample'ın template'leri root'taki `$renamingId`, `$renameText`, `$copied` ve `$menu`'yü okuyor; context-menu.md'deki `menu` de `$openPath`'i. Agent bunları parameter (`renaming`, `renameText`), custom event (`menu`, `rename`, `rename-cancel`, `regenerate`, `edit`, `remove`) ve template'e local `$copied` ile kurar (#40, #41, #90). `$openPath` root'a eklenir ama `menu` template'i onu okuyamaz; o template'in düzeltilmesi gerekir.
2. **Doğrudan event'i olmayan tetikler.** `$sessionId`'nin ve `$messages`'ın değişmesi, focus kaybı, `$generation`'ın chunk'ı, drop ve paste. Agent sırasıyla session-item'ın `interaction.pointer.click`'ini, thread'in `lifecycle.update`'ini, `logic.when(…)`'i kullanır; chunk, drop ve paste için engine'in birer event seçeneği sunduğu varsayıldı. Custom event'in payload taşıması (`add-file`'ın dosyası) da language.md'de tanımlı değil.
3. **Eksik ifade türleri.** agent.md madde 3'teki türler bu sample'a yetmez. Eksikler: `operator`\* (`==`, `and`, `in`, `??`, `*`), `function`\* (`trim`, `count`, `find`, `groupBy`, `parse`, `highlight`, `startsWith`, `indexOf`, `round`, `uid`, `map`), list ve record kurma (`new list`\*, `new record`\*) ve text interpolasyonu (`text template`\*). `every`, `find`, `groupBy` ve `map` item başına bir ifade alıyor; language.md bunu tanımlamıyor. Sample'daki text `+`'sı language.md kural 7 gereği interpolasyonla kuruldu.
4. **Ham değerler.** Sample sayıları ham yazıyor. Her sayının package'ta bir ölçek adımı olduğu varsayıldı (Adımlar'ın başı). Bu, agent.md'deki "Token'ı olmayan değerler" açık noktasına bağlıdır. Thumb'ın `#FFFFFF`'i bir variable değil; renk seçenekleri variable'lardan geldiği için `color.thumb` varsayıldı. Aynı sebeple `transparent` için `color.transparent` varsayıldı.
5. **Ontology'de olmayanlar.** `$atBottom` için gereken `self.scroll.extent` (içerik boyu) ontology'de yok, engine bunu sunmaz. `motion.animation`'daki `gradient-offset` bir ontology path'i değil. Dosya seçiciyi açan action language.md'nin listesinde yok; `open system.file` varsayıldı.
6. **Contract type'ları.** Contract'ta `role` ve `effort`'un type'ı yok. Sonlu seçim için `user | assistant` ve `low | medium | high` union'ları varsayıldı. Yoksa bu değerler text model'den gelir ve backend'le uyuşmayabilir.
7. **Type'lar ve package dosyaları.** Contract, variable'lar, ölçekler, icon'lar ve `button`, `dropdown`, `menu` template'leri hazır varsayıldı (#1). agent.md'nin komutları thing'ler içindir; contract, variables ve types dosyalarını düzenleyen bir komut yok. Template'in `templates/`'a yazılmasının `structure.template: true`'dan çıktığı varsayıldı.
8. **Adlar.** language.md'de thing'in adı `thing <ad>` satırındadır; burada `identity.name` ile verildiği varsayıldı. Yeni adlar (thing, state, parameter, custom event, alias, record alanı) sonlu bir kümeden gelmez; text model'den geldiği varsayıldı. agent.md text model'i sadece text değerleri için anıyor; burada çağrıların çoğu ad.
9. **Kopyalama.** Bir değeri ya da subtree'yi kopyalayan komut yok. messages-loading'in skeleton'ı adım adım yeniden kurulur (#76).
10. **Sıra.** Template'ler instance'lardan, state'ler handler'lardan önce kurulmalı; engine henüz olmayan şeyi seçenek olarak sunmaz. Jev her adımda sadece bir sonraki işlemi seçerken bu sıranın bulunması, agent.md'deki "Büyük isteklerin planlanması" açık noktasına bağlıdır.
11. **Leaf olmayan değerler ve record alanları.** Sample `geometry.position`'ı record olarak yazıyor. Komutun path'i her zaman bir leaf olduğu için agent onu leaf'lere böldü (#67, #68, #78, #83). Sidebar'ın dar ekrandaki `{ fixed, left: 0, top: 0, height: fill }`'i koşullu `geometry.position.fixed` ile `x` ve `y` oldu. jump-to-bottom'ın `offset: 16`'sının position grubunda leaf'i yok; `geometry.transform.translate` ile kuruldu. `anchor`, `padding`, `shadow`, `selection`, `focus-scope`, `droppable` ve `motion.animation`'ın alanlarının `data.schema`'da tanımlı olduğu varsayıldı.
12. **`binding` type'ı ve `state.binding`.** `value: binding` ve `$value ↔ value` language.md'de tanımlı değil. Slider'da bir state'i `binding` type'lı parameter'a bağlayan bir entry olarak kuruldu (#40, #66).
13. **Data'daki action ve kayıt güncelleme.** Menu item'ları çalışacak action listesini data olarak taşıyor (#93); `menu` template'i onu `invoke $item.action` ile çağırır, oysa engine'in `invoke` seçenekleri contract üyeleri (context-menu.md'deki gibi). Sample assistant message'ın alanlarını yerinde değiştiriyor: agent `$reply`'ı derived state olarak kurdu ve alanlarına `set` verdi (#94, #96–97), `$m.text`'e de yazdı (#98). Derived bir değere ya da `each` item'ına yazmak language.md'de tanımlı değil; `data.path` ile yazmanın typed seçenekleri de yok.
