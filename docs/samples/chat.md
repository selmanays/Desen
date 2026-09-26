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
