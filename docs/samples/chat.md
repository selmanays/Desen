# Sample: Chat

Bir AI chat arayüzü. Solda session listesi ve üstünde New chat button'ı; sağda user ve assistant message'larının olduğu thread; altta composer: text input, file picker, model dropdown'ı, effort slider'ı ve send button'ı. Message gönderilince assistant cevabı stream olarak gelir; cevap bitene kadar send button'ı stop button'ına dönüşür. Backend binding'lerinin tanımlı olduğu varsayılır.

Bu sample yeni bir component türü tanımlamaz; [button](button.md), [dropdown](dropdown.md) ve [context menu](context-menu.md) sample'larındaki template'leri değiştirmeden yeniden kullanır. Chat'e özel bir capability gerekmedi. Ortaya çıkan üç eksik evrensel capability olarak ontology'ye eklendi (sondaki bölüm). Renkler `var(…)` ile gelir; değerleri button sample'ındaki gibi light ve dark mode'da tanımlıdır.

Kod Desen language 1'dir ve canonical formatter'ın yazdığı biçimdedir ([language.md](../language.md), [language/](../language/01-syntax.md)). Package'ın dosyaları:

| Dosya | İçerik |
|---|---|
| `contract.dsn` | tasarımın backend'den beklediği data ve action'lar |
| `types.dsn` | chat'in type'ları; dropdown'ın `Option`'ı ve context menu'nün `MenuItem`'ı |
| `variables/color.dsn` | button'ın 16 rengi, dropdown ve menu'nün ek renkleri ve chat'in renkleri; `scheme` axis'inde `light` ve `dark` |
| `variables/gradient.dsn` | skeleton ve "Thinking…" shimmer'larının gradient'leri |
| `pages/chat-app.dsn` | entry screen: sidebar, thread, composer, context menu ve backend'le bütün konuşma |
| `templates/session-item.dsn`, `message.dsn`, `block.dsn`, `attachment-chip.dsn`, `slider.dsn` | chat'in template'leri |
| `templates/button.dsn`, `dropdown.dsn`, `menu.dsn` | [button](button.md), [dropdown](dropdown.md) ve [context menu](context-menu.md) sample'larının dosyaları, değişmeden; burada tekrarlanmaz |
| `samples/<üye>.dsn` | her contract üyesi için editor'ün canvas'ında ve preview'ında backend'in yerine geçen cevap |
| `package.dsn` | manifest |

Gösterilmeyen vector asset'leri: `arrow-down`, `arrow-up`, `check`, `close`, `copy`, `document`, `more`, `paperclip`, `pencil`, `plus`, `refresh`, `sidebar`, `stop`; ayrıca button'ın `spinner`'ı, dropdown'ın `chevron-down`'ı ve menu'nün `chevron-right`'ı. Dosya icon'unun adı `document`'tır, çünkü `file` bir built-in type adıdır ve asset adı olamaz.

Kullanılan template interface'leri:
- `button`: `label`, `icon`, `size` (`sm | md | lg`), `variant` (`primary | secondary | ghost | danger`), `content` (`label | icon-label | label-icon | icon`), `loading`, `enabled`; event'i `press`. Instance ne olacağına `events.on.press` ile karar verir.
- `dropdown`: `options` (`list<Option>`), `value` (`bind text?`), `placeholder`.
- `menu`: `items` (`list<MenuItem>`), `level`, `openPath` (`bind list<text>`); event'leri `choose { id }` ve `dismiss`.

## `contract.dsn`

```
type Attachment key id
  id: text
  name: text
  size: number
  type: text
  previewUrl: text?

type Chunk
  sessionId: text?
  messageId: text
  text: text

type Message key id
  id: text
  role: user | assistant
  text: text
  attachments: list<Attachment>
  status: pending | streaming | done | stopped | error
  error: text?

type Model key value
  value: text
  label: text

type Session key id
  id: text
  title: text
  updatedAt: time

data messages(sessionId: text): list<Message>

data models(): list<Model>

// newest first
data sessions(): list<Session>
  paginated: true

action deleteSession(id: text): none

action regenerate(sessionId: text, messageId: text): stream<Chunk>

action renameSession(id: text, title: text): none

// creates the session when sessionId is none
action sendMessage(
  sessionId: text?,
  text: text,
  attachmentIds: list<text>,
  model: text?,
  effort: low | medium | high,
): stream<Chunk>

action uploadFile(file: file): Attachment
  progress: true
```

Geliştiricinin `bindings.json`'u package'ın dışında, kendi reposundadır. Örnek:

```json
{
  "desen": 1,
  "package": "acme/chat",
  "api": "https://api.example.com",
  "data": {
    "messages": { "get": "/sessions/{sessionId}/messages" },
    "models": { "get": "/models" },
    "sessions": { "get": "/sessions", "page": { "kind": "cursor", "param": "cursor", "items": "/items", "next": "/next" } }
  },
  "actions": {
    "deleteSession": { "delete": "/sessions/{id}", "refreshes": ["sessions"] },
    "regenerate": { "post": "/messages/{messageId}/regenerate", "stream": "sse" },
    "renameSession": { "patch": "/sessions/{id}", "refreshes": ["sessions"] },
    "sendMessage": { "post": "/messages", "stream": "sse", "refreshes": ["sessions"] },
    "uploadFile": { "post": "/files", "body": "multipart" }
  }
}
```

## `types.dsn`

```
// what an attachment chip shows; a draft file and an uploaded attachment both fit it
type ChipFile
  name: text
  type: text
  previewUrl: (image | text)?
  upload: handle<Attachment>?

type Draft
  text: text
  attachments: list<DraftFile>

type DraftFile key localId
  localId: text
  name: text
  type: text
  previewUrl: image?
  upload: handle<Attachment>

// from the context menu sample
type MenuItem key id
  id: text
  type: separator?
  label: text?
  icon: vector?
  shortcut: text?
  enabled: boolean?
  children: list<MenuItem>?

// from the dropdown sample
type Option key value
  value: text
  label: text
  enabled: boolean?

type SessionMenu
  at: desen::Point?
  session: Session
```

`Draft` composer'ın yazılmakta olan message'ıdır; her `DraftFile` kendi upload handle'ını taşır. `SessionMenu` açık context menu'nün noktası ve session'ıdır.

## `variables/color.dsn`

```
variables color: color
  mode scheme: light | dark
  // the button sample's colors
  primary
    light: #0D99FF
    dark: #0C8CE9
  primary-hover
    light: #0B87E0
    dark: #0A7AD0
  primary-pressed
    light: #0A75C2
    dark: #0968B3
  on-primary: #FFFFFF
  surface
    light: #FFFFFF
    dark: #2C2C2C
  surface-hover
    light: #F5F5F5
    dark: #383838
  surface-pressed
    light: #EBEBEB
    dark: #444444
  border
    light: #D9D9D9
    dark: #4A4A4A
  text
    light: #111111
    dark: #F5F5F5
  ghost-hover
    light: #0000000D
    dark: #FFFFFF14
  ghost-pressed
    light: #0000001A
    dark: #FFFFFF26
  danger
    light: #F24822
    dark: #E5451F
  danger-hover
    light: #DC3E1C
    dark: #CF3D1B
  danger-pressed
    light: #C43516
    dark: #B83617
  on-danger: #FFFFFF
  focus: var(color.primary)
  // added for the dropdown and menu templates
  accent: var(color.primary)
  border-subtle
    light: #E5E5E5
    dark: #3A3A3A
  text-muted
    light: #6B6B6B
    dark: #A3A3A3
  text-disabled
    light: #B3B3B3
    dark: #6B6B6B
  highlight
    light: #F0F7FF
    dark: #1F3347
  shadow
    light: #00000026
    dark: #00000066
  // chat's own colors
  background
    light: #FFFFFF
    dark: #1E1E1E
  sidebar
    light: #F9F9F9
    dark: #181818
  item-hover
    light: #0000000A
    dark: #FFFFFF0F
  item-selected
    light: #00000014
    dark: #FFFFFF1A
  user-bubble
    light: #F0F0F0
    dark: #333333
  code-background
    light: #F6F8FA
    dark: #161616
  code-keyword
    light: #CF222E
    dark: #FF7B72
  code-string
    light: #0A3069
    dark: #A5D6FF
  track
    light: #E5E5E5
    dark: #3D3D3D
  thumb: #FFFFFF
```

## `variables/gradient.dsn`

```
variables gradient: desen::Gradient
  mode scheme: light | dark
  // a shimmer moves offset from -1 to 1
  skeleton
    light: {
      kind: linear,
      angle: 90deg,
      offset: -1,
      stops: [{ at: 0, color: #F0F0F0 }, { at: 0.5, color: #E3E3E3 }, { at: 1, color: #F0F0F0 }],
    }
    dark: {
      kind: linear,
      angle: 90deg,
      offset: -1,
      stops: [{ at: 0, color: #2A2A2A }, { at: 0.5, color: #363636 }, { at: 1, color: #2A2A2A }],
    }
  skeleton-end
    light: {
      kind: linear,
      angle: 90deg,
      offset: 1,
      stops: [{ at: 0, color: #F0F0F0 }, { at: 0.5, color: #E3E3E3 }, { at: 1, color: #F0F0F0 }],
    }
    dark: {
      kind: linear,
      angle: 90deg,
      offset: 1,
      stops: [{ at: 0, color: #2A2A2A }, { at: 0.5, color: #363636 }, { at: 1, color: #2A2A2A }],
    }
  shimmer
    light: {
      kind: linear,
      angle: 90deg,
      offset: -1,
      stops: [{ at: 0, color: #6B6B6B }, { at: 0.5, color: #D9D9D9 }, { at: 1, color: #6B6B6B }],
    }
    dark: {
      kind: linear,
      angle: 90deg,
      offset: -1,
      stops: [{ at: 0, color: #A3A3A3 }, { at: 0.5, color: #4A4A4A }, { at: 1, color: #A3A3A3 }],
    }
  shimmer-end
    light: {
      kind: linear,
      angle: 90deg,
      offset: 1,
      stops: [{ at: 0, color: #6B6B6B }, { at: 0.5, color: #D9D9D9 }, { at: 1, color: #6B6B6B }],
    }
    dark: {
      kind: linear,
      angle: 90deg,
      offset: 1,
      stops: [{ at: 0, color: #A3A3A3 }, { at: 0.5, color: #4A4A4A }, { at: 1, color: #A3A3A3 }],
    }
```

Shimmer bir thing'in gradient'ini `motion.animation.to` ile `-end` token'ına götürür. İki token'ın `kind`'ı ve stop sayısı aynı olduğu için gradient alan alan ara değerlenir; hareket eden sadece `offset`'tir.

## `pages/chat-app.dsn`

```
page chat-app

thing chat-app
  geometry.size.width: fill
  geometry.size.height: fill
  layout.flow: horizontal
  appearance.fill.color: var(color.background)
  interaction.keyboard.key("Escape", press): if $menu != none then set $menu = none else if $generating then cancel $generation
  interaction.keyboard.shortcut("mod+shift+o"): [
    set $sessionId = none,
    set $draft = { text: "", attachments: [] },
    focus @text-input,
  ]
  state.local: {
    $sessionId: text?,
    $draft: Draft = { text: "", attachments: [] },
    $model: text?,
    $effort: low | medium | high = medium,
    $generation: handle<stream<Chunk>>?,
    $replyId: text?,
    $sidebarOpen = true,
    $menu: SessionMenu?,
    $openPath: list<text> = [],
    $renamingId: text?,
    $renameText = "",
  }
  state.derived: { $generating = $generation.status in [pending, streaming], $uploaded = compact(map($draft.attachments, $x1 -> $x1.upload.result)), $canSend = (trim($draft.text) != "" or count($draft.attachments) > 0) and all($draft.attachments, $x1 -> $x1.upload.status == success) }
  state.persistence: { $model key "model", $effort key "effort", $sidebarOpen key "sidebar-open" }
  state.mode: { scheme: self.responsive.preference.color-scheme }
  // the first model is the default until the user picks one
  logic.when($model == none and $models.status == ready): set $model = first($models.value).value
  logic.when($sessionId, changes): if self.responsive.viewport.width < 768 then set $sidebarOpen = false
  // every file starts uploading as soon as it is added
  events.on.add-file: [
    let $upload = invoke uploadFile(file: event.file),
    add {
      localId: uid(),
      name: event.file.name,
      type: event.file.type,
      previewUrl: event.file.image,
      upload: $upload,
    } to $draft.attachments,
  ]
  // optimistic: both messages appear before the backend answers
  events.on.submit: if $canSend and not $generating then [
    let $reply = uid(),
    add {
      id: uid(),
      role: user,
      text: $draft.text,
      attachments: $uploaded,
      status: done,
    } to $messages.value,
    add {
      id: $reply,
      role: assistant,
      text: "",
      attachments: [],
      status: pending,
    } to $messages.value,
    set $replyId = $reply,
    set $generation = invoke sendMessage(sessionId: $sessionId, text: $draft.text, attachmentIds: map($uploaded, $x1 -> $x1.id), model: $model, effort: $effort),
    set $draft = { text: "", attachments: [] },
    scroll @thread to end,
  ]
  events.custom: [submit, add-file: { file: file }]
  data.binding: { $sessions = sessions(), $models = models(), $messages = messages(sessionId: $sessionId) }
  // the stream has ended, failed or been stopped; the text received so far stays
  network.response($generation): [
    set $messages.value[id: $replyId].status = match event.status { success: done, error: error, cancelled: stopped },
    set $messages.value[id: $replyId].error = event.error.message,
    set $generation = none,
  ]
  network.stream($generation): [
    if $sessionId == none then set $sessionId = event.sessionId,
    if event.messageId != $replyId then [
      set $messages.value[id: $replyId].id = event.messageId,
      set $replyId = event.messageId,
    ],
    add event.text to $messages.value[id: $replyId].text,
    set $messages.value[id: $replyId].status = streaming,
  ]
  structure.screen: true

  thing sidebar
    existence.visible: self.responsive.viewport.width >= 768 or $sidebarOpen
    geometry.position: self.responsive.viewport.width < 768 ? fixed : relative
    geometry.size.width: 260
    geometry.size.height: fill
    layout.flow: vertical
    layout.distribution.gap: 8
    layout.distribution.padding: 12
    appearance.fill.color: var(color.sidebar)
    accessibility.role: navigation

    thing new-chat
      content: icon-label
      icon: plus
      label: "New chat"
      variant: secondary
      geometry.size.width: fill
      events.on.press: [
        set $sessionId = none,
        set $draft = { text: "", attachments: [] },
        focus @text-input,
      ]
      structure.instance: button

    thing session-list
      layout.flow: vertical
      layout.distribution.gap: 16
      layout.child.grow: 1
      interaction.focus.focus-scope.navigation: vertical-arrows
      manipulation.selection.mode: single
      manipulation.selection.value: $sessionId
      scroll.scrollable: true
      scroll.axis: vertical
      data.pagination.source: $sessions
      accessibility.role: listbox

      thing skeleton // while sessions load
        existence.mounted: $sessions.status == loading
        geometry.size.width: fill
        geometry.size.height: 32
        appearance.fill.gradient: var(gradient.skeleton)
        appearance.border.radius: 8
        motion.animation.to: { appearance.fill.gradient: var(gradient.skeleton-end) }
        motion.animation.duration: 1200ms
        motion.animation.repeat: infinite
        structure.each: [
          1,
          2,
          3,
          4,
          5,
          6,
        ]

      thing group // "Today", "Yesterday", …
        layout.flow: vertical
        layout.distribution.gap: 2
        structure.each: group-by($sessions.value, $x1 -> relative-day($x1.updatedAt, now(1min))) as $group key $group.key

        thing group-title
          layout.distribution.padding.horizontal: 10
          content.text.value: $group.key
          content.text.weight: 600
          content.text.size: 12
          content.text.fill: var(color.text-muted)

        thing session-item
          renameText: $renameText
          renaming: $renamingId == $s.id
          session: $s
          events.on.menu: [
            set $openPath = [],
            set $menu = { at: event.at, session: $s },
          ]
          events.on.rename: [
            if trim($renameText) != "" then invoke renameSession(id: $s.id, title: trim($renameText)),
            set $renamingId = none,
          ]
          events.on.rename-cancel: set $renamingId = none
          structure.instance: session-item
          structure.each: $group.items as $s

  thing main
    layout.flow: vertical
    layout.distribution.alignment: center
    layout.child.grow: 1

    thing header
      geometry.size.width: fill
      layout.flow: horizontal
      layout.distribution.gap: 8
      layout.distribution.padding: 12
      layout.distribution.alignment: center

      thing sidebar-toggle
        content: icon
        icon: sidebar
        label: "Toggle sidebar"
        variant: ghost
        existence.visible: self.responsive.viewport.width < 768
        events.on.press: toggle $sidebarOpen
        structure.instance: button

      thing title
        content.text.value: find($sessions.value, $x1 -> $x1.id == $sessionId).title ?? "New chat"
        content.text.weight: 600
        content.text.size: 14
        content.text.wrapping: off
        content.text.overflow: ellipsis

    thing thread
      geometry.size.width: fill
      layout.child.grow: 1
      scroll.scrollable: true
      scroll.axis: vertical
      state.derived: { $offset = self.scroll.offset, $extent = self.scroll.extent, $atBottom = $offset != none and $extent != none and $offset.y >= $extent.y - 24 }
      // stick to the bottom only when the reader is already there
      logic.when($messages.value, changes): if $atBottom then scroll self to end
      accessibility.role: log
      accessibility.live-region: polite

      thing empty-state // a new chat before the first message
        existence.mounted: $messages.status == empty
        layout.flow: vertical
        layout.distribution.gap: 16
        layout.distribution.padding.top: 120
        layout.distribution.alignment: center

        thing greeting
          content.text.value: "How can I help?"
          content.text.weight: 600
          content.text.size: 28

        thing suggestion
          content: label
          label: $item
          variant: secondary
          events.on.press: [
            set $draft.text = $item,
            focus @text-input,
          ]
          structure.instance: button
          structure.each: ["Summarize a document", "Write an email", "Explain some code"]

      thing messages-loading
        existence.mounted: $messages.status == loading

        thing skeleton
          geometry.size.width: fill
          geometry.size.height: 32
          appearance.fill.gradient: var(gradient.skeleton)
          appearance.border.radius: 8
          motion.animation.to: { appearance.fill.gradient: var(gradient.skeleton-end) }
          motion.animation.duration: 1200ms
          motion.animation.repeat: infinite
          structure.each: [
            1,
            2,
            3,
            4,
            5,
            6,
          ]

      thing messages-error
        existence.mounted: $messages.status == error
        content.text.value: "Messages could not be loaded."

      thing column
        geometry.position.alignment: center
        geometry.size.width: fill
        geometry.size.max.width: 768
        layout.flow: vertical
        layout.distribution.gap: 24
        layout.distribution.padding.horizontal: 16
        layout.distribution.padding.vertical: 24

        thing message
          message: $m
          events.on.edit: [
            set $draft.text = $m.text,
            focus @text-input,
          ]
          events.on.regenerate: if $sessionId != none and not $generating then [
            set $replyId = $m.id,
            set $messages.value[id: $m.id].text = "",
            set $messages.value[id: $m.id].status = pending,
            set $messages.value[id: $m.id].error = none,
            set $generation = invoke regenerate(sessionId: $sessionId, messageId: $m.id),
          ]
          structure.instance: message
          structure.each: $messages.value as $m

      // absolute inside a scroller: placed against the viewport, never scrolled
      thing jump-to-bottom
        content: icon
        icon: arrow-down
        label: "Scroll to bottom"
        variant: secondary
        existence.visible: not $atBottom
        geometry.position: absolute
        geometry.position.y: -16
        geometry.position.alignment: bottom
        events.on.press: scroll @thread to end animated
        structure.instance: button

    thing composer
      geometry.size.width: fill
      geometry.size.max.width: 768
      layout.flow: vertical
      layout.distribution.gap: 8
      layout.distribution.padding: 12
      appearance.fill.color: var(color.surface)
      appearance.border.width: 1
      appearance.border.color: self.interaction.focus.focus-within == true ? var(color.focus) : var(color.border)
      appearance.border.style: self.manipulation.drag-over == true ? dashed : solid
      appearance.border.radius: 20
      appearance.effect.shadow: [{ y: 2, blur: 8, color: var(color.shadow) }]
      manipulation.droppable: [files]
      manipulation.droppable.drop: each event.files as $file do emit add-file { file: $file }

      thing draft-attachments
        existence.mounted: count($draft.attachments) > 0
        layout.flow: wrap
        layout.distribution.gap: 8

        thing attachment-chip
          file: $f
          removable: true
          // a pending upload is cancelled; a finished one ignores cancel
          events.on.remove: [
            cancel $f.upload,
            remove $f from $draft.attachments,
          ]
          structure.instance: attachment-chip
          structure.each: $draft.attachments as $f

      thing text-input
        geometry.size.width: fill
        geometry.size.height: fit
        geometry.size.max.height: 200
        content.text.size: 15
        content.text.line-height: 1.5
        // Enter sends; Shift+Enter keeps the built-in new line; IME keystrokes never arrive here
        interaction.keyboard.key("Enter", press): if not event.modifiers.shift then [
          prevent,
          emit submit,
        ]
        interaction.focus.autofocus: true
        // the pasted text is inserted by the input itself; files are only reported
        manipulation.clipboard.paste: each event.files as $file do emit add-file { file: $file }
        input.value: $draft.text
        input.type: multiline
        input.placeholder: "Message"
        accessibility.label: "Message"

      thing controls
        layout.flow: horizontal
        layout.distribution.gap: 8
        layout.distribution.alignment: center

        thing attach
          content: icon
          icon: paperclip
          label: "Attach files"
          variant: ghost
          state.local: { $picking: handle<list<file>>? }
          events.on.press: set $picking = invoke system.file.open(multiple: true)
          network.response($picking): [
            each event.result as $file do emit add-file { file: $file },
            set $picking = none,
          ]
          structure.instance: button

        thing model
          options: $models.value
          placeholder: "Model"
          value: $model
          structure.instance: dropdown

        thing effort
          label: "Effort"
          steps: [low, medium, high]
          value: $effort
          structure.instance: slider

        thing spacer
          layout.child.grow: 1

        // stop cancels the stream; network.response marks the reply as stopped
        thing send
          content: icon
          enabled: $generating or $canSend
          icon: $generating ? stop : arrow-up
          label: $generating ? "Stop" : "Send"
          variant: primary
          events.on.press: if $generating then cancel $generation else emit submit
          structure.instance: button

  // catches presses outside the context menu; hit-testing ignores paint, so it needs no fill
  thing backdrop
    existence.mounted: $menu != none
    geometry.position: fixed
    geometry.size: fill
    interaction.pointer.press(primary): set $menu = none
    logic.when(not self.system.window.focused): set $menu = none

  thing menu
    items: [{ id: "rename", label: "Rename" }, { id: "delete", label: "Delete" }]
    openPath: $openPath
    existence.mounted: $menu != none
    geometry.position: fixed
    geometry.position.anchor.to: $menu.at
    geometry.position.anchor.placement: end-top
    geometry.position.anchor.flip: true
    geometry.position.anchor.shift: true
    events.on.choose: [
      if $menu != none and event.id == "rename" then [
        set $renamingId = $menu.session.id,
        set $renameText = $menu.session.title,
      ],
      if $menu != none and event.id == "delete" then [
        invoke deleteSession(id: $menu.session.id),
        if $menu.session.id == $sessionId then set $sessionId = none,
      ],
      set $menu = none,
    ]
    events.on.dismiss: set $menu = none
    structure.instance: menu
```

- **Session:** `$sessionId` açık session'dır; session-list'in `manipulation.selection.value` satırı onu iki yönlü yazar. `$messages` ona bağlıdır. `$sessionId` `none` iken argument kapılıdır: source `empty` kalır ve request gönderilmez.
- **Gönderme:** Enter ya da send button'ı `submit` emit eder. `events.on.submit` iki message'ı optimistic olarak `$messages.value`'ya ekler ve `sendMessage`'ı çağırır.
- **Stream:** `network.stream($generation)` her chunk'ı `$replyId`'nin message'ına ekler. İlk chunk session'ı ve sunucunun message id'sini getirir. `network.response($generation)` sonucu message'ın status'üne çevirir: `done`, `error` ya da stop'tan sonra `stopped`.
- **Dosyalar:** Picker, drop ve paste aynı `add-file` event'ini emit eder; her dosya eklenir eklenmez yüklenmeye başlar.
- **Context menu:** Bir session-item `menu` emit eder; `$menu` noktayı ve session'ı tutar. `menu` template'i seçilen row'u `choose` ile bildirir; screen rename'i başlatır ya da `deleteSession`'ı çağırır.

## `templates/session-item.dsn`

Session listesindeki her satır. Rename sırasında title'ın yerine bir `line` input'u gelir.

```
thing session-item
  identity.id: $session.id
  layout.flow: horizontal
  layout.distribution.gap: 4
  layout.distribution.padding.horizontal: 10
  layout.distribution.padding.vertical: 8
  layout.distribution.alignment: center
  appearance.fill.color: self.manipulation.selected == true ? var(color.item-selected) : self.interaction.pointer.hovered == true ? var(color.item-hover) : none
  appearance.border.radius: 8
  // while renaming, a right click in the input keeps the native edit menu
  interaction.pointer.context: if not $renaming then emit menu { at: event.position(viewport) }
  interaction.focus.focusable: true
  manipulation.selectable: true
  events.custom: [menu: { at: desen::Point? }, rename, rename-cancel]
  accessibility.role: option
  structure.template: true
  structure.parameters: { $session: { id: text, title: text }, $renaming: boolean = false, $renameText: bind text }
  structure.example: { session: { id: "s1", title: "Quarterly report outline" } }

  thing title
    existence.mounted: not $renaming
    layout.child.grow: 1
    content.text.value: $session.title
    content.text.size: 14
    content.text.fill: var(color.text)
    content.text.wrapping: off
    content.text.overflow: ellipsis

  // Enter and leaving the input both commit (input.commit); Escape cancels
  thing title-input
    existence.mounted: $renaming
    layout.child.grow: 1
    interaction.keyboard.key("Escape", press): [
      stop,
      emit rename-cancel,
    ]
    interaction.focus.autofocus: true
    input.value: $renameText
    input.type: line
    input.commit: emit rename

  thing more
    content: icon
    icon: more
    label: "More"
    size: sm
    variant: ghost
    existence.visible: @session-item.interaction.pointer.hovered == true or @session-item.interaction.focus.focus-within == true
    events.on.press: [
      let $b = self.geometry.space.bounds(viewport),
      if $b != none then emit menu { at: point($b.x, $b.y + $b.height) },
    ]
    structure.instance: button
```

## `templates/message.dsn`

Thread'deki her message.

```
thing message
  identity.id: $message.id
  layout.flow: vertical
  layout.distribution.gap: 8
  layout.distribution.alignment: $message.role == user ? end : start
  state.local: { $copied = false }
  events.custom: [regenerate, edit]
  structure.template: true
  structure.parameters: { $message: Message }
  structure.example: {
    message: {
      id: "m2",
      role: assistant,
      text: "Save this as **main.rs** and run `rustc main.rs`.",
      attachments: [],
      status: done,
    },
  }

  thing attachments
    existence.mounted: count($message.attachments) > 0
    layout.flow: wrap
    layout.distribution.gap: 8

    thing attachment-chip
      file: $f
      structure.instance: attachment-chip
      structure.each: $message.attachments as $f

  thing bubble
    geometry.size.max.width: $message.role == user ? 80% : none
    layout.flow: vertical
    layout.distribution.gap: 12
    layout.distribution.padding.horizontal: $message.role == user ? 16 : none
    layout.distribution.padding.vertical: $message.role == user ? 10 : none
    appearance.fill.color: $message.role == user ? var(color.user-bubble) : none
    appearance.border.radius: 18

    thing thinking // before the first chunk arrives
      existence.mounted: $message.status == pending
      content.text.value: "Thinking…"
      content.text.size: 15
      content.text.fill: var(gradient.shimmer)
      motion.animation.to: { content.text.fill: var(gradient.shimmer-end) }
      motion.animation.duration: 1500ms
      motion.animation.repeat: infinite

    thing block // the rendered markdown
      block: $b
      structure.instance: block
      structure.each: parse($message.text, markdown) as $b, $i key $i

    thing caret // blinks at the end while streaming
      existence.visible: $message.status == streaming
      geometry.size.width: 8
      geometry.size.height: 16
      appearance.fill.color: var(color.text)
      motion.animation.to: { existence.opacity: 0 }
      motion.animation.duration: 500ms
      motion.animation.repeat: infinite
      motion.animation.alternate: true

    thing stopped-note
      existence.mounted: $message.status == stopped
      content.text.value: "Stopped"
      content.text.size: 13
      content.text.fill: var(color.text-muted)

    thing error
      existence.mounted: $message.status == error
      layout.flow: horizontal
      layout.distribution.gap: 8
      layout.distribution.alignment: center

      thing error-text
        content.text.value: $message.error ?? ""
        content.text.size: 14
        content.text.fill: var(color.danger)

      thing retry
        content: icon-label
        icon: refresh
        label: "Retry"
        size: sm
        variant: secondary
        events.on.press: emit regenerate
        structure.instance: button

  thing message-actions // on hover or keyboard focus
    existence.visible: (@message.interaction.pointer.hovered == true or @message.interaction.focus.focus-within == true) and $message.status in [done, stopped]
    layout.flow: horizontal
    layout.distribution.gap: 2

    thing copy
      content: icon
      icon: $copied ? check : copy
      label: "Copy"
      size: sm
      variant: ghost
      events.on.press: [
        copy $message.text,
        set $copied = true,
        after 2s do set $copied = false,
      ]
      structure.instance: button

    thing regenerate
      content: icon
      icon: refresh
      label: "Regenerate"
      size: sm
      variant: ghost
      existence.mounted: $message.role == assistant
      events.on.press: emit regenerate
      structure.instance: button

    thing edit
      content: icon
      icon: pencil
      label: "Edit"
      size: sm
      variant: ghost
      existence.mounted: $message.role == user
      events.on.press: emit edit
      structure.instance: button
```

## `templates/block.dsn`

Markdown'ın her block'u. İç içe list'ler recursion ile çizilir.

```
// one markdown block; quote, table and rule are added the same way
thing block
  state.local: { $copied = false }
  structure.template: true
  structure.parameters: { $block: desen::Block }
  structure.example: {
    block: { type: code, text: "fn main() \{\}", runs: [], language: "rust" },
  }

  thing paragraph
    existence.mounted: $block.type == paragraph
    content.text.value: $block.text
    content.text.runs: $block.runs // bold, italic, inline code and link ranges
    content.text.run-styles: { code: { background: var(color.code-background) }, link: { fill: var(color.primary) } }
    content.text.size: 15
    content.text.line-height: 1.6
    content.text.selection: true

  thing heading
    existence.mounted: $block.type == heading
    content.text.value: $block.text
    content.text.runs: $block.runs
    content.text.weight: 600
    content.text.size: match $block.level { 1: 22, 2: 19, _: 16 }

  thing list
    existence.mounted: $block.type == item-list
    layout.flow: vertical
    layout.distribution.gap: 4
    layout.distribution.padding.start: 20

    thing list-item
      layout.flow: horizontal
      layout.distribution.gap: 8
      structure.each: $block.items as $li, $n key $n

      thing marker
        content.text.value: $block.ordered == true ? "{($block.start ?? 1) + $n}." : "•"

      // structure.recursion: nested lists render through the same template
      thing block
        block: $child
        structure.instance: block
        structure.each: $li.blocks as $child, $k key $k

  thing code
    existence.mounted: $block.type == code
    layout.flow: vertical
    appearance.fill.color: var(color.code-background)
    appearance.border.radius: 8
    appearance.clipping: true

    thing code-header
      layout.flow: horizontal
      layout.distribution.padding.horizontal: 12
      layout.distribution.padding.vertical: 6
      layout.distribution.alignment: center

      thing language
        layout.child.grow: 1
        content.text.value: $block.language ?? ""
        content.text.size: 12
        content.text.fill: var(color.text-muted)

      thing copy-code
        content: icon-label
        icon: $copied ? check : copy
        label: $copied ? "Copied" : "Copy"
        size: sm
        variant: ghost
        events.on.press: [
          copy $block.text,
          set $copied = true,
          after 2s do set $copied = false,
        ]
        structure.instance: button

    thing code-body
      layout.distribution.padding: 12
      content.text.value: $block.text
      content.text.runs: highlight($block.text, $block.language ?? "")
      content.text.run-styles: { keyword: { fill: var(color.code-keyword) }, string: { fill: var(color.code-string) }, comment: { fill: var(color.text-muted), italic: true } }
      content.text.font: mono
      content.text.size: 13
      content.text.wrapping: off
      content.text.selection: true
      scroll.scrollable: true
      scroll.axis: horizontal
```

## `templates/attachment-chip.dsn`

Composer'daki ve message'lardaki her dosya.

```
thing attachment-chip
  geometry.size.height: 44
  geometry.size.max.width: 220
  layout.flow: horizontal
  layout.distribution.gap: 8
  layout.distribution.padding: 6
  layout.distribution.alignment: center
  appearance.fill.color: var(color.surface)
  appearance.border.width: 1
  appearance.border.color: var(color.border)
  appearance.border.radius: 10
  events.custom: [remove]
  structure.template: true
  structure.parameters: { $file: ChipFile, $removable: boolean = false }
  structure.example: { file: { name: "diagram.png", type: "image/png" } }

  thing thumbnail
    existence.mounted: starts-with($file.type, "image/")
    geometry.size.width: 32
    geometry.size.height: 32
    appearance.border.radius: 6
    appearance.clipping: true
    content.image.source: $file.previewUrl
    content.image.fit: cover

  thing file-icon
    existence.mounted: not starts-with($file.type, "image/")
    geometry.size.width: 20
    geometry.size.height: 20
    content.vector: document

  thing info
    layout.flow: vertical
    layout.child.grow: 1

    thing name
      content.text.value: $file.name
      content.text.size: 13
      content.text.wrapping: off
      content.text.overflow: ellipsis

    thing progress // while uploading
      existence.visible: $file.upload.status == pending
      geometry.size.width: ($file.upload.progress ?? 0) * 100%
      geometry.size.height: 2
      appearance.fill.color: var(color.primary)

  thing remove
    content: icon
    icon: close
    label: "Remove"
    size: sm
    variant: ghost
    existence.mounted: $removable
    events.on.press: emit remove
    structure.instance: button
```

## `templates/slider.dsn`

Effort için adımlı slider.

```
// a stepped slider; effort uses it with three steps
thing slider
  geometry.size.width: 120
  layout.flow: vertical
  layout.distribution.gap: 4
  interaction.keyboard.key("ArrowLeft", press): [
    prevent,
    set $value = $steps[max($step - 1, 0)] ?? $value,
  ]
  interaction.keyboard.key("ArrowRight", press): [
    prevent,
    set $value = $steps[min($step + 1, $last)] ?? $value,
  ]
  interaction.keyboard.key("End", press): [
    prevent,
    set $value = last($steps) ?? $value,
  ]
  interaction.keyboard.key("Home", press): [
    prevent,
    set $value = first($steps) ?? $value,
  ]
  interaction.focus.focusable: true
  state.derived: {
    $step = index-of($steps, $value) ?? 0,
    $last = count($steps) - 1,
    $ratio = $step / $last,
    $trackBounds = @track.geometry.space.bounds(local),
    $pointer = @track.interaction.pointer.position(local),
  }
  accessibility.role: slider
  accessibility.label: $label
  accessibility.value.now: $step
  accessibility.value.min: 0
  accessibility.value.max: $last
  accessibility.value.text: "{$value}"
  structure.template: true
  structure.parameters: { $value: bind symbol, $steps: list<symbol>, $label: text }
  structure.example: { label: "Effort", steps: [low, medium, high], value: medium }

  thing track
    geometry.size.width: fill
    geometry.size.height: 4
    appearance.fill.color: var(color.track)
    appearance.border.radius: 2
    interaction.pointer.press(primary): if $trackBounds != none and $trackBounds.width > 0 and $pointer != none then set $value = $steps[clamp(round($pointer.x / $trackBounds.width * $last), 0, $last)] ?? $value

    thing filled
      geometry.size.width: $ratio * 100%
      geometry.size.height: fill
      appearance.fill.color: var(color.primary)
      appearance.border.radius: 2

    // the gesture only reports; the thumb follows $value, so it snaps to the steps
    thing thumb
      geometry.position: absolute
      geometry.position.x: $trackBounds != none ? $ratio * $trackBounds.width - 8 : none
      geometry.position.y: -6
      geometry.size.width: 16
      geometry.size.height: 16
      appearance.fill.color: var(color.thumb)
      appearance.border.width: 1
      appearance.border.color: var(color.border)
      appearance.border.radius: 8
      appearance.effect.shadow: @slider.interaction.focus.focus-visible == true ? [{ spread: 3, color: var(color.focus) }] : [{ y: 1, blur: 2, color: var(color.shadow) }]
      manipulation.movable: horizontal
      manipulation.movable.bounds: @track
      manipulation.movable.move: if $trackBounds != none and $trackBounds.width > 0 and $pointer != none then set $value = $steps[clamp(round($pointer.x / $trackBounds.width * $last), 0, $last)] ?? $value
      motion.transition.properties: [geometry.position.x]
      motion.transition.duration: 120ms

  thing value-label
    content.text.value: "{$label}: {$value}"
    content.text.size: 11
    content.text.fill: var(color.text-muted)
```

## Sample'lar

Editor'ün canvas'ı ve preview'ı contract üyelerine bu dosyalarla cevap verir; yayınlanan app'te cevaplar `bindings.json`'daki binding'lerden gelir.

### `samples/sessions.dsn`

```
sample sessions
  value: [{ id: "s1", title: "Quarterly report outline", updatedAt: now() }, { id: "s2", title: "Trip to Kyoto", updatedAt: now() - 1h }, { id: "s3", title: "Rust lifetimes", updatedAt: now() - 24h }, { id: "s4", title: "Birthday gift ideas", updatedAt: now() - 168h }]
  delay: 400ms
```

### `samples/messages.dsn`

````
sample messages
  value: match $arguments.sessionId {
    "s3": [
      {
        id: "m1",
        role: user,
        text: "Can you show me a Rust hello world?",
        attachments: [],
        status: done,
      },
      {
        id: "m2",
        role: assistant,
        text: "Save this as **main.rs**:\n\n```rust\nfn main() \{\n    println!(\"Hello, world!\");\n\}\n```\n\nThen run `rustc main.rs`.",
        attachments: [],
        status: done,
      },
      {
        id: "m3",
        role: user,
        text: "What does this diagram show?",
        attachments: [
          {
            id: "a1",
            name: "diagram.png",
            size: 48213,
            type: "image/png",
            previewUrl: "https://files.example.com/a1.png",
          },
        ],
        status: done,
      },
      {
        id: "m4",
        role: assistant,
        text: "It shows a request",
        attachments: [],
        status: stopped,
      },
    ],
    _: [],
  }
  delay: 300ms
````

### `samples/models.dsn`

```
sample models
  value: [{ value: "large", label: "Large" }, { value: "fast", label: "Fast" }]
  delay: 200ms
```

### `samples/sendMessage.dsn`

```
sample sendMessage
  chunks: [{ sessionId: "s9", messageId: "m9", text: "Here is" }, { sessionId: "s9", messageId: "m9", text: " a short" }, { sessionId: "s9", messageId: "m9", text: " answer." }]
  interval: 60ms
  delay: 400ms
  error: { kind: network, message: "The connection was lost." }
```

### `samples/regenerate.dsn`

```
sample regenerate
  chunks: [{ messageId: $arguments.messageId, text: "It shows a request" }, { messageId: $arguments.messageId, text: " going from the client" }, { messageId: $arguments.messageId, text: " to the server and back." }]
  interval: 60ms
  delay: 400ms
```

### `samples/uploadFile.dsn`

```
sample uploadFile
  result: { id: uid(), name: $arguments.file.name, size: $arguments.file.size, type: $arguments.file.type }
  delay: 1500ms
  error: { kind: network, message: "The upload failed." }
```

### `samples/renameSession.dsn`

```
sample renameSession
  delay: 200ms
```

### `samples/deleteSession.dsn`

```
sample deleteSession
  delay: 200ms
```

Result'ı `none` olan iki action'ın sample'ı sadece gecikmeyi verir: `delay` sonra başarılı olurlar.

## `package.dsn`

```
desen 1

package acme/chat
  version: "0.0.0"
  engine: "1.0"
  entry: chat-app
```

## Core ilkeleri

1. **Stream:** `sendMessage` bir `stream<Chunk>` döndürür; `network.stream($generation)` her chunk'ı assistant message'ın `text`'ine ekler. Core sadece son block'u yeniden parse eder ve sadece etkilenen paragrafın layout'unu yeniden hesaplar.
2. **Action handle:** `invoke` bir handle döndürür ve handle'ın `status`'ü okunabilir: pending → streaming → success, error ya da cancelled. `cancel` shell'e bir request gönderir, shell HTTP stream'ini keser; o ana kadar gelen text kalır ve `network.response` message'ı `stopped` yapar.
3. **Optimistic update:** User ve assistant message'ları backend onaylamadan `$messages.value`'ya eklenir. Bu yazmalar source'un overlay'ine gider (`state.synchronization`). İlk chunk client'ın id'sini sunucunun id'siyle değiştirir; gerçek kayıt yüklendiğinde aynı id ile eşleşir.
4. **Reaktif data parametreleri:** `messages`, `$sessionId`'ye bağlıdır. `$sessionId` değişince yeniden yüklenir ve önceki request iptal edilir. İlk chunk session'ı yaratınca overlay'deki message'lar yeni session'a taşınır. Data source status'leri okunabilir: loading, empty, error, ready.
5. **Stick to bottom:** Kullanıcı en alttaysa yeni içerik geldikçe thread en alta kayar. Yukarı kaydırdıysa kaydırmaz ve jump-to-bottom görünür.
6. **Enter ve IME:** Enter submit'i tetikler; `prevent` multiline input'un yeni satırını iptal eder, Shift+Enter yeni satır ekler. IME composition'ının tükettiği tuşlar handler'lara hiç gelmez. Rename input'u `line`'dır: Enter ve input'tan ayrılmak evrensel commit'tir (`input.commit`), Escape vazgeçer.
7. **Upload:** Her dosya eklenir eklenmez `uploadFile` ile yüklenmeye başlar ve progress'i okunabilir. Upload'ların hepsi bitmeden send etkinleşmez.
8. **Refresh:** Bir action'ın handle'ı bitince binding file'da `refreshes` ile belirtilen data source'lar yenilenir; session title'ı böyle güncellenir.
9. **Virtualization:** Uzun thread'lerde sadece görünen message'lar layout'a ve çizime girer; yükseklikleri ölçülene kadar tahmini değer kullanılır.
10. **Headless test:** Submit → sahte chunk'lar verilir → message text'i doğru mu; stop → status stopped oldu mu ve button yeniden send'e döndü mü; session değişince messages yeniden yüklendi mi.

## Renderer ilkeleri

1. **Stream sırasında:** Sadece text'i büyüyen son satırlar yeniden çizilir.
2. **Text runs:** Bir paragraftaki tüm runs tek bir text layout'ta çizilir; bold, italic, code ve link aynı satır akışında kalır.
3. **Animasyonlar:** Shimmer ve caret sadece kendi alanlarını yeniden çizer.
4. **Thumbnail'lar:** Image'lar gösterilecekleri boyuta küçültülerek decode edilir ve cache'lenir.
5. **Composer shadow:** Shadow layer düzeyinde bir kez çizilir; text yazıldıkça yeniden hesaplanmaz.

## Ontology'ye katkısı

Bu sample'ın ontology'ye kattıkları:
- `content.text.runs`: Markdown'daki bold, italic, inline code ve link'ler ile code block'lardaki renklendirme.
- `actions.cancel`: Stop button'ı ve iptal edilen upload'lar.
- `interaction.focus.focus-within`: Message action'larına ve composer'a klavyeyle erişim.

Kullanılanlar: `structure` (`template`, `parameters`, `example`, `instance`, `each`, `recursion`), button, dropdown ve menu template'leri, `manipulation.selection`, `manipulation.droppable` (`drop`), `manipulation.drag-over`, `manipulation.clipboard.paste`, `manipulation.movable`, `input.commit`, `network.stream`, `network.response`, `system.file.open`, `system.window.focused`, `data.pagination`, `state.synchronization`, `state.persistence`, `state.variables`, `state.mode`, `logic.when`, `logic.after`, `logic.functions` (`parse`, `highlight`, `group-by`, `relative-day`, `find`, `all`), `content.text.run-styles`, `scroll.extent`, `accessibility.live-region`.

## Agent ile kurulum

Agent bu sample'ı [agent.md](../agent.md)'deki döngüyle kurar: her adımda Jev, engine'in sunduğu sonlu seçeneklerden birini seçer ve seçim bir editor komutu olur. Desen kodu yazılmaz; adımların sonucu yukarıdaki dosyalardır.

### İstek

> Bir AI chat ekranı yap. Solda eski sohbetler ve bir New chat button'ı olsun, sağda mesajlar. Altta mesaj yazacağım, dosya ekleyebileceğim, model ve effort seçebileceğim bir alan olsun. Cevap yazıldıkça gelsin, istersem durdurabileyim. Sohbetleri yeniden adlandırıp silebileyim. Backend hazır.

### Bağlam

Jev'in her adımdaki state'i:

- **İstek:** kullanıcının cümlesi, her adımda aynen.
- **Belge:** o anki package, `data.schema` ile birlikte agent'ın anlayacağı yapıda. Başlangıçta contract ve sample'ları, `types.dsn`, design variable'lar (`color.*`, `gradient.*`), icon asset'leri ve hazır `button`, `dropdown`, `menu` template'leri vardır; screen yoktur.
- **Adımın bağlamı:** seçili thing, son komut ve checker'ın sonucu, sürmekte olan soru zinciri (örneğin seçilmiş alan `geometry` ve grup `size`).
- **Ölçekler:** Sample ham sayılar kullanır; package'ta number ya da length token'ı yoktur. Token'sız bir package'a sunulacak değerler açık bir soru olduğundan ([schema/00](../language/schema/00-model.md) §15.4), engine'in şu adımları sunduğu varsayılır: spacing `0 2 4 6 8 10 12 16 20 24 120`, size `2 4 8 16 20 32 44 120 200 220 260 768`, radius `2 6 8 10 18 20`, font size `11 12 13 14 15 16 19 22 28`, font weight `400 500 600`, line-height `1.5 1.6`, duration `120ms 500ms 1200ms 1500ms 2s 1min`, yüzde `80% 100%`; ayrıca border width `1`, shadow `1 2 3 8`, offset `-16 -6`, sayı `0`–`6`. Her sayı bu adımlardan Choice ile seçilir ve literal olarak yazılır (#42).

Seçenekleri engine üretir: `data.schema` + o anki belge. Jev her Choice için seçimi, olasılıkları ve confidence'ı döner. Bundan çıkan kurallar:

- Jev listede olmayan bir şeyi seçemez. Tek seçenekli sorular Jev'e gitmez.
- Aynı adımın atomik soruları aynı state'e karşı paralel sorulur.
- `structure.instance`'ın seçenekleri var olan template'lerdir. Bu yüzden template'ler screen'den önce kurulur.
- Action'ların seçenekleri var olan state'ler ve thing'lerdir. Bu yüzden handler'lar en son kurulur.
- `add` yeni thing'i seçili yapar. Her komuttan sonra checker çalışır.

### Adımlar

Page kuran satırlar sırasıyla boş page yaratma, sıradan üst düzey thing ekleme, adlandırma ve rol verme komutlarını birlikte gösterir. Bunlar ayrı komutlardır; screen’in entry seçimi de ayrıdır.

**Tablonun okunuşu** (altı sample'da ortak):

- **Sorular.** Bir satır bir ya da birkaç atomik sorudur: `→` sırayla, `∥` aynı istekte paralel sorulur; `×n` soru sayısıdır. Üç soru türü vardır ([agent.md](../agent.md)):
  - **Choice:** engine'in sunduğu sonlu kümeden bir seçenek. Seçimi, olasılıkları ve confidence'ı döner; tabloda sadece seçim yazılır.
  - **Noul:** tek bir önermenin doğru olma olasılığı, 0..1; tabloda `≈ 1` gibi yazılır.
  - **Score:** bir rubric'e göre puan.

  "Package hazır mı?" gibi evet/hayır soruları Noul'dur. Bitti kontrolünde Noul önermeleri ve Score rubric'i aynı istekte paralel sorulur (`Noul ×n ∥ Score`); checker temizse ve hepsi eşiğin üstündeyse agent `done` seçer. Tek seçenekli bir soru Jev'e gitmez; engine o seçeneği doğrudan uygular. Text model çağrısı bir Jev sorusu değildir, ayrı bir sağlayıcıdır; tabloda "(text model)" diye yazılır.
- **İşlem.** Her komuttan önce "Hangi işlem?" Choice'u sorulur. Seçenekleri [08](../language/08-document-editor.md) §8.3'ün komutları (`open`, `select`, `add`, `place`, `set-entry`, `set`, `remove`, `duplicate`, `move`, `delete`, `create`, `add-asset`, `rename`, `fix`, `undo`, `redo`) ve agent protokolünün `done` seçimidir; `done` bir editor komutu değildir. Sadece o an en az bir global geçerli seçeneği olan komutlar sunulur; tabloda `…` geri kalanları gösterir. Tablolar bu soruyu çoğu satırda yazmaz; nerede kısaltıldığını "Bu tabloya özel" söyler.
- **Seçim ve page'ler.** `set` ve `remove` düzenlenen node S'ye uygulanır: seçili canvas node'unu tanımlayan belge thing'i, ya da seçili belge thing'inin kendisi ([08](../language/08-document-editor.md) §8.2 madde 4). Template içi bir node’u düzenlemek bağımsız template dosyasını değiştirir. Seçim yokken hiçbir `set` ya da `remove` sunulmaz. `select`'in seçenekleri açık page'in canvas node'ları, canvas node'u olmayan thing'leri (belge thing'i olarak; örneğin kaynağı editor'de boş bir `structure.each`'in ya da mount edilmemiş bir thing'in altındakiler), declaration node'ları ve `none`'dır. Bir thing'i seçmek ilk canvas node'unu, yoksa belge thing'ini seçmektir; seçili canvas node'u bir komuttan sonra kaybolursa thing'i böyle yeniden seçilir ([08](../language/08-document-editor.md) §8.2 madde 3, 5). `open(page)` bağımsız bir page’i açar ve seçimi kaldırır. `create(page, …)` boş page yaratır ve açar. `add(area(page))` sıradan bir üst düzey thing yaratır ve seçer; screen rolü sonra `structure.screen` ile verilir. `create(template, …)` ayrı bir tekrar kullanılabilir template tanımı yaratır ve açar. Entry ayrı `set-entry` komutudur.
- **Yerleştirme.** `add` ve `move`'un placement seçenekleri: `area(page)` (açık page’in yeni bağımsız üst düzey thing’i), düzenlenen dosyadaki her thing x için `inside(x)` (x'in son child'ı), her thing için kendi kardeşleri arasında `before(x)` ve `after(x)`. `add` satırsız bir thing doğurur ve onu seçer: ilk canvas node'unu, yoksa belge thing'ini. Tablolar thing'leri kısa adıyla, ad tek değilse parent'larıyla yazar (`world/node-view`); komutlar hedeflerini identity'leriyle adlandırır ([08](../language/08-document-editor.md) §6.1).
- **Property.** `set`'in hedefi iki gruptan seçilir; ilk kademe ikisini birlikte sunar ([schema/00](../language/schema/00-model.md) §15.7):
  - **`existing lines`** (var olan satırlar): thing'in argument'ları, satırları ve declaration entry'leri. `set` birini yeniden yazar; `remove` sadece bu gruptan seçer. Bir satır ancak şimdiki değerinden farklı, geçerli bir değer alabiliyorsa sunulur: belgeyi değiştirmeyen bir komut hiçbir zaman seçenek değildir.
  - **Yeni satırlar:** ontology ağacında kademe kademe, alan → grup(lar) → entry; grubu olmayan alanda alan → entry. Instance'ta alan listesinde `arguments` da vardır; seçilince template'in henüz verilmemiş parameter'ları sunulur.

  Tablolar `existing lines`'ı sadece seçildiği yerde yazar. Sunulan entry'ler bir satırda durabilenlerdir: leaf, shorthand'li ya da composite group, alias, mode group, handler, declaration ve `structure.each`. Shorthand'i olmayan bir group'a record yazılmaz (D2101); leaf'leri ayrı ayrı `set` edilir. Thing'de zaten olan bir key yeni satırlarda, satırı hata doğuracak bir entry hiç sunulmaz; sunulacak entry'si kalmayan bir alan ya da grup (`actions`, `responsive`, `geometry.space`) da sunulmaz. İki istisna key'i varken de sunulur: keyed bir path yeni bir key ekler ve key kısmı ayrıca seçilir, `set(interaction.keyboard.key("Enter", press), …)` ([schema/00](../language/schema/00-model.md) §15.6); var olan bir declaration yeni bir entry ekler. Bir declaration entry'si de hedeftir: `S@state.local:$x`, kısa yazımıyla `set(state.local:$x, { $x = 0 })`; `state.derived`, `state.persistence`, `state.history`, `structure.parameters`, `data.binding` ve `events.custom` (`S@events.custom:press`) aynı biçimdedir.
- **Instance.** `set(structure.instance, T)` required parameter'ları olan bir T için de sunulur. Komut S'de argument'ı olmayan her required parameter'ın argument'ını da yazar: değeri T'nin `structure.example`'ındaki alanı, alan yoksa type'ının zero value'sudur ([05](../language/05-expressions-types-functions.md) §2.3). S T'nin kendi açılımındaysa (recursion) example kullanılmaz, değer zero value'dur ([08](../language/08-document-editor.md) §8.3 madde 8). Geçerlilik bu argument'larla birlikte komutun bütün sonucuna göre değerlendirilir. Agent argument'ları sonra `existing lines`'tan seçip `set(label, …)` gibi komutlarla değiştirir.
- **Değer.** Önce tür, sonra parçaları seçilir ([agent.md](../agent.md) madde 3, [08](../language/08-document-editor.md) §8.6). Türler, sunuluş sırasıyla: `constant` (facet'in sabitleri: symbol üyeleri, boolean'lar, adımlar, asset'ler, mevcut metinler), `design variable` (type'ı uyan token, `var(c.e)`), `state or parameter`, `runtime value` (capability okumaları), `thing reference`, `operator`, `function`, `condition` (`? :`), `match` (konulu ya da konusuz), `text template` (`"{$count} items"`), `new list`, `new record`, sadece action slot'larında `action`, ve `none`. Engine bir türü hızlı bir tür ve yapı denetiminden geçiyorsa sunar; bütün devamlar aranmaz. Parçalar aynı kurallarla, kendi beklenen type'larıyla sorulur: operatörün iki tarafı, function'ın argument'ları, koşul ve iki dalı, `match`'in konusu ve kolları, list ve record'un elemanları.
  - **Kapsam.** Bir hole'un seçenekleri site'ında görünen adlardır: thing'in ve ancestor'larının `structure.each` alias'ları ve declaration'ları (`existence.mounted` de alias'ları ve ancestor'ların declaration'larını görür, thing'in kendi state'lerini görmez), içinde bulunulan `let`'ler, alias'lar ve lambda parametreleri, handler'larda `event`'in alanları ([05](../language/05-expressions-types-functions.md) §6.1).
  - **`none`** "atanmamış" demektir. Beklenen type optional olduğunda ya da leaf atanmamış kalabildiğinde sunulur: koşulun dalları, `match` kolları, optional alanlar ve argument'lar, örneğin `self.responsive.pointer == coarse ? 44 : none`. Bir satırın bütün değeri olarak sunulmaz; satırı temizlemek `remove`'dur.
  - **Sabit konumlar.** Parameter default'ları, `structure.example` ve variables değerleri sadece sabit kuran türleri alır: literal'ler, token'lar, list ve record kurma, argument'ları sabit olan saf function çağrıları (`time("2026-01-01T00:00:00Z")`).
  - **Type'lar.** Entry type'ları ve `create`'in type'ı type kurucusundan seçilir: built-in'ler, package ve dependency type'ları, symbol union'ları, record, `list`, `map`, optional. Handle ve source type'ları tek seçenektir: "M contract action'ının result'unun handle'ı", "S system request'inin result'unun handle'ı", timer için `handle<none>`, "M data üyesinin source'u" ([08](../language/08-document-editor.md) §8.5). Bir custom event'in payload'ı `no payload`, package'ın bir record type'ı ya da alan alan kurulan `new record` type'ıdır.
  - **Lambda.** Parametreleri seçenek değildir: editor onları `$x<n>` ve `($x<n>, $i<n>)` diye, `$item`, `$index` ve görünen adlarla çakışmadan adlandırır. Gövde, beklenen type'ı lambda'nın result type'ı olan sıradan bir hole'dur ([08](../language/08-document-editor.md) §8.6 madde 10).
  - **Record alanları.** Type'ı bilinen bir record'un alanları o type'tan seçilir. Type'ı olmayan bir record'da alan adı bir ad sorusudur: aynı değerde önce kurulan record'ların (önceki kollar, dallar, item'lar) henüz yazılmamış alanları, engine'in adı `field-<n>` ve `generate with text model` ([08](../language/08-document-editor.md) §8.6 madde 11).
  - **Sayılar ve renkler.** Type'ı uyan her token bir seçenektir; bir number ya da length collection'ının entry'leri o ölçeğin adımlarıdır. Engine'in ayrılmış ölçek kataloğu yoktur. Package'ta token yokken sunulacak değerler açık sorudur; her sample kullandığı değerleri Bağlam'da verir.
- **Değişken uzunluk.** List item'ları, record alanları, declaration entry'leri, `match` kolları ve action listesi item'ları tek tek kurulur; her öğeden önce `add …` / `finish` Choice'u sorulur (`add item`, `add field`, `add entry`, `add arm`). Tablolar aynı döngüyü bir `and`/`or` zincirinin operand'ları ve bir tuple `match`'in konuları için de gösterir. `finish` sadece değer hatasız tamamlanabiliyorsa sunulur: required alanlar dolu, guard `match`'in son kolu `_`, konulu `match`'in kolları konunun type'ını kapsıyor. Bir kolun deseni bir ya da birkaç üyedir (`nw | w | sw`). Symbol'lerden oluşan bir list literal'inin alias'ı üyelerin union'ıdır: `structure.each: [sm, md, lg]` için üç kollu bir `match $item` `_` istemez. Bir declaration bütün olarak (`set(state.local, { … })`, entry'ler döngüyle) ya da entry entry (`set(state.local:$x, …)`) yazılır; yazılan entry'ler sonraki komutların seçeneklerinde görünür.
- **Adlar ve text model.** Yeni bir thing, state, parameter, custom event, `let`, alias, collection entry'si, symbol, record alanı ya da persistence key'i adını engine'den hemen alır, model çağrısı olmadan: `thing-<n>`, `$state<n>`, `$param<n>`, `event-<n>`, `entry-<n>`, `symbol-<n>`, `field-<n>`, state'in adı ([08](../language/08-document-editor.md) §8.7). n, adın kapsamında (üst düzey thing’ler için page’de, child ve `$` adları için bağımsız tanım alt ağacında) boş olan en küçük sayıdır; önceki `thing-1` yeniden adlandırıldıysa sonraki `add` yine `thing-1` doğurur. Agent anlamlı bir ad isterse text model'i çağırmaya karar verebilir ([agent.md](../agent.md) madde 5): bir ad sorusunun seçenekleri engine'in adı ve `generate with text model`'dir, başka değil. Bir thing'in anlamlı adını `rename(thing-1, …)` verir; bir değerin içindeki yeni adlar değer kurulurken seçilir. `rename`'de engine'in adı sadece şimdiki addan farklıysa sunulur: `thing-1`'in ad sorusunun tek seçeneği `generate with text model`'dir ve Jev'e gitmez, `button` instance'ı olan bir `thing-1`'inkinde `button-1` de vardır. Örtük `$item`'ı yeniden adlandırmak `as`'ı yazar ([08](../language/08-document-editor.md) §8.10 madde 5). Text model'in asıl işi görünen metinlerdir: text bir değerin seçenekleri `generate with text model`, package'ta zaten geçen text'ler ve text token'larıdır. Metin belgede varsa Choice ile seçilir ve text model çağrılmaz. `text template`'in sabit parçaları text'tir; `{…}` yuvaları ifade olarak kurulur.
- **Komut sütunu.** Değerler okunsun diye [language.md](../language.md) yazımıyla, tek satır olarak gösterilir; agent metin yazmaz, engine değeri seçimlerden kurar. Kısa yazım S'ye göredir: `set(p, v)`, `set(S@p, v)`'dir. Dosyalarda aynı değer biçimine göre kırılır: en çok 4 elemanlı, kırılan elemanı olmayan ve derinliği en çok 2 olan list, record, declaration ve `match` tek satırdır; 2 ya da daha çok action'lı bir list her zaman kırılır ([08](../language/08-document-editor.md) §4.5).
- **Geçerlilik.** Her komuttan sonra checker çalışır. Sunulan her seçenek global geçerlidir: uygulandığında belgeye yeni bir hata eklemez; uyarılar engellemez ([08](../language/08-document-editor.md) §8.4). Birden çok node yazan bir komut (iskeletler, `set(structure.instance, T)`'nin argument'ları, bir rename'in referansları) bütün sonucuyla değerlendirilir. Agent hole'lu bir değer yazmaz; değeri bütün parçaları dolunca tek bir `set` ile yazar. Bu yüzden geçersiz bir package üretemez ve olmayan bir property uyduramaz.

Bu tabloya özel:
- Bölümler: #1–38 `chat-app` (tam detay), #39–67 template'ler, #68–83 screen, #84–101 handler'lar, #102–103 bitiş.
- "Hangi işlem?" Choice'u #8'den sonra, #84 dışında, tabloda yazılmadı; seçim `set`'tir ya da hücrede yazılıdır (`create`, `open`, `select`, `add`, `rename`, `duplicate`, `move`, `remove`).
- **Adlar:** Bir ad sorusunun seçenekleri engine'in adı (`page-1`, `template-1`, `$state1`, `$derived1`, `$source1`, `$param1`, `$let1`, `event-1`; `structure.each` için `as`'sız yazım ya da `$item<n>`, action `each` için `$item<n>`) ve `generate with text model`'dir. Bu sample her ada anlamlı bir ad verdiği için seçim hep `generate with text model`'dir. Tabloda bu Choice #4, #21 ve #39'da yazılı; başka yerlerde sadece text model'in ürettiği ad yazıldı. `rename`'de engine'in adı sadece şimdiki addan farklıysa sunulur: `rename(thing-1, …)`'nın ad sorusu tek seçeneklidir ve Jev'e gitmez (#46); önce instance yapılmış bir thing'de `button-1` gibi template'in adı da sunulur ([08](../language/08-document-editor.md) §8.7 madde 2). Bir adın belgede başka bir şeyin adı olarak geçmesi onu seçenek yapmaz: `remove` thing'inin adı #41'deki custom event'ten değil text model'den gelir (#46).
- **add + ad:** `add(…)` satırsız bir `thing-1` doğurur ve onu seçer; `rename(thing-1, …)` ona anlamlı adı verir. Önceki `thing-1` yeniden adlandırıldığı için her `add` yine `thing-1` doğurur. Gruplu satırlarda `add` ve `rename` komutları her zaman yazılmadı; yerleştirme Seçilen sütunundadır.
- **Page'ler:** `create(page, …)` boş page’i açar; root ayrıca eklenir ve rolü yazılır (#5, #39). Açık olmayan bir template'in satırlarından önce `open(<template>)` ve `select(<template>)` gelir. Editor'de mount edilmeyen bir thing'in child'larının canvas node'u yoktur: `messages-loading` mount edilmediği için #76'daki skeleton kopyası belge thing'i olarak seçilir ([08](../language/08-document-editor.md) §8.2 madde 3).
- **Instance'lar:** `set(structure.instance, T)` T'nin argument'ı olmayan required parameter'larının argument'larını da yazar ([08](../language/08-document-editor.md) §8.3 madde 8). Değerleri template'in `structure.example`'ındandır: `button`'a `label: "Button"`, `dropdown`'a `options` ve `placeholder`, `menu`'ye `items`, `attachment-chip`'e `file`, `block`'a `block`, `message`'a `message`, `session-item`'a `session`, `slider`'a `steps` ve `label`. Required `bind` parameter'larının argument'ları, session-item'ın `renameText`'i ve slider'ın `value`'su, lvalue'dur; komutla birlikte değer kurmayla seçilirler (#72, #82). Komut sütunu bu argument'ları sadece #47, #72 ve #82'de yazar; sonraki `set(label, …)` gibi komutlar onları `existing lines`'tan seçip değiştirir (#48–51). Değeri zaten istenen değer olan bir argument için komut yoktur: effort'un `steps` ve `label`'ı (#82).
- **Alias'lar:** Bir `structure.each` alias'ını okuyan argument, alias tanımlanmadan seçenek olmaz; bu yüzden `structure.each` satırı o argument'lardan önce yazılır (#55, #58, #60, #72, #75, #77, #80). Lambda parametrelerini editor adlandırır; ad bir seçenek değildir ve text model çağrılmaz: `$x1 -> …` (#38, #72, #73, #96).
- Gruplu satırlarda property ve değer soruları "zincir" diye kısaltıldı; her zincir #9–13 gibidir.
- Button instance'ları [button](button.md) template'inin emit ettiği `press` event'ini `events.on.press` satırıyla işler (#86–89).

| # | Soru (tür) | Seçenekler | Seçilen | Komut |
|---|---|---|---|---|
| 1 | Package hazır mı? (Noul) | `The package defines every type, contract action, design variable, asset and template this request needs.` | ≈ 1 | – |
| 2 | Hangi işlem? (Choice) | 08'in komutları ve `done` | `create` | – |
| 3 | Hangi kind? (Choice) | `page`, `type`, `contract-type`, `data-member`, `action-member`, `collection` | `screen` | – |
| 4 | Ad nereden? (Choice) | `page-1` (engine), `generate with text model` | `generate with text model` | – |
| 5 | Ad (text model) | – | `chat-app` | `create(page, chat-app, none)`, `add(area(chat-app))`, `rename(thing-1, chat-app)`, `set(structure.screen, true)`, `set-entry(chat-app)` |
| 6 | – (`create` yeni page'i açar; `open` gerekmez) | – | – | – |
| 7 | Hangi işlem? → hangi node? (Choice ×2) | 08'in komutları ve `done`; `chat-app` (canvas), contract'ın ve `types.dsn`'in type'ları, contract üyeleri, collection'lar, sample'lar, manifest, `none` | `select` → `chat-app` | `select(chat-app)` |
| 8 | Hangi işlem? (Choice) | 08'in komutları ve `done` | `set` | – |
| 9 | Hangi alan? (Choice) | domains with an offerable entry; never `actions` or `responsive` | `geometry` | – |
| 10 | Hangi grup? (Choice; `space`'in yazılabilir entry'si yok) | `position`, `size`, `transform` | `size` | – |
| 11 | Hangi property? (Choice) | `size` (shorthand: `width`, `height`), `width`, `height`, `min`, `max`, `aspect-ratio` | `width` | – |
| 12 | Değerin türü? (Choice) | `constant`, `design variable`, `state or parameter`, `runtime value`, `condition`, `match`, `operator`, `function` | `constant` | – |
| 13 | Hangi değer? (Choice) | `fill`, `fit`, size steps | `fill` | `set(geometry.size.width, fill)` |
| 14 | #9–13 zinciri (Choice ×5) | same lists | `geometry` → `size` → `height` → `constant` → `fill` | `set(geometry.size.height, fill)` |
| 15 | Alan → property → tür → değer (Choice ×4) | values: `horizontal`, `vertical`, `wrap`, `grid`, `overlay`, `free` | `layout` → `flow` → `constant` → `horizontal` | `set(layout.flow, horizontal)` |
| 16 | Alan → grup → property → tür → değer (Choice ×5) | values: color variables `color.background`, `color.surface`, `color.sidebar`, … | `appearance` → `fill` → `color` → `design variable` → `color.background` | `set(appearance.fill.color, var(color.background))` |
| 17 | Alan → property → axis → tür → capability (Choice ×7; thing `self` tek seçenek) | axes: `scheme`; kinds: see #12; capabilities: ontology tree | `state` → `mode` → `scheme` → `runtime value` → `responsive` → `preference` → `color-scheme` | `set(state.mode, { scheme: self.responsive.preference.color-scheme })` |
| 18 | Alan → property (Choice ×2) | `data` entries: `binding`, `pagination` | `data` → `binding` | – |
| 19 | Hangi contract data'ları? (Choice ×3, paralel; entry adları text model; `messages()`'ın `sessionId`'si için henüz state yok) | `include`, `exclude` for `sessions()`, `messages()`, `models()` | `sessions()`, `models()` | `set(data.binding, { $sessions = sessions(), $models = models() })` |
| 20 | Alan → property (Choice ×2) | `state` entries: `local`, `derived`, `persistence`, `history`, `mode` | `state` → `local` | – |
| 21 | Sonraki entry? → ad nereden? (Choice ×2) → ad (text model) | `add entry`, `finish`; `$state1` (engine), `generate with text model` | `add entry` → `generate with text model` → `sessionId` | – |
| 22 | Type? → optional mı? (Choice ×2) | `text`, `number`, `boolean`, `list`, `record`, types from `types.dsn` and the contract; `optional`, `required` | `text` → `optional` | – |
| 23 | Default? (Choice) | `no default` (optional type), see #12 | `no default` | – |
| 24 | – (default'suz optional bir entry `none` ile başlar; `= none` yazılmaz, D0120) | – | – | – |
| 25 | #21–24 ×10, sonra Sonraki entry? → `finish` (Choice; yeni adlar text model; `$copied` burada değil, #41) | same lists; `$effort`: `low`, `medium`, `high` | `draft`, `model`, `effort`, `generation`, `replyId`, `sidebarOpen`, `menu`, `openPath`, `renamingId`, `renameText` | `set(state.local, { $sessionId: text?, $draft: Draft = { text: "", attachments: [] }, $model: text?, $effort: low \| medium \| high = medium, $generation: handle<stream<Chunk>>?, $replyId: text?, $sidebarOpen = true, $menu: SessionMenu?, $openPath: list<text> = [], $renamingId: text?, $renameText = "" })` |
| 26 | Alan → property → data → parameter → değer (Choice ×5) | contract data and its parameters; states | `data` → `binding` → `messages()` → `sessionId` → `$sessionId` | `set(data.binding, { $sessions = sessions(), $models = models(), $messages = messages(sessionId: $sessionId) })` |
| 27 | Alan → property (Choice ×2) | `state` leaves | `state` → `persistence` | – |
| 28 | Hangi state'ler kalıcı? (Choice ×11, paralel; key metinleri text model) | `include`, `exclude` for each state | `$model`, `$effort`, `$sidebarOpen` | `set(state.persistence, { $model key "model", $effort key "effort", $sidebarOpen key "sidebar-open" })` |
| 29 | Alan → property (Choice ×2) | `state` leaves | `state` → `derived` | – |
| 30 | Sonraki entry? (Choice) → entry adı (text model) | `add entry`, `finish` | `add entry` → `generating` | – |
| 31 | Değerin türü? (Choice) | see #12 | `operator` | – |
| 32 | Hangi operatör? (Choice) | `==`, `!=`, `<`, `<=`, `>`, `>=`, `and`, `or`, `not`, `in`, `??` | `in` | – |
| 33 | Sol tarafın türü? (Choice) | see #12 | `state or parameter` | – |
| 34 | Hangi değer? (Choice) | `$sessions`, `$models`, `$messages`, `$sessionId`, `$draft`, `$generation`, … | `$generation` | – |
| 35 | Hangi alan? (Choice) | action handle fields: `id`, `status`, `progress`, `last`, `error` | `status` | – |
| 36 | Sağ tarafın türü? (Choice) | see #12 | `constant` | – |
| 37 | Hangi üyeler? (Choice ×5, paralel) | `include`, `exclude` for `pending`, `streaming`, `success`, `error`, `cancelled` | `pending`, `streaming` | – |
| 38 | #30–37 zinciri ×2 (text model + Choice ×~25), sonra Sonraki entry? → `finish` | same lists; `function` from `logic.functions`; lambda kurucusu (parametresini editor adlandırır) | `uploaded` → `compact` → `map` · `canSend` → `and` → `or` (`trim`, `!=`, `count`, `>`) → `all`; `finish` | `set(state.derived, { $generating = …, $uploaded = compact(map($draft.attachments, $x1 -> $x1.upload.result)), $canSend = (trim($draft.text) != "" or count($draft.attachments) > 0) and all($draft.attachments, $x1 -> $x1.upload.status == success) })` |
| 39 | Template aç ×5: işlem, kind, ad nereden (Choice), ad (text model) | `create`; `template`; `template-1` (engine), `generate with text model` | `attachment-chip`, `block`, `message`, `session-item`, `slider` | her biri için `create(template, …, none)`; bağımsız tanım açılır, root seçilerek düzenlenir |
| 40 | Parameter'lar ve örnekler: her template'te `open(…)`, `select(…)`, sonra her entry'de Sonraki entry?, ad, type, default (Choice; yeni adlar ve örnek metinler text model) | built-in type'lar, package, contract ve `desen::` type'ları, record, `list`, `map`, optional, `bind`, unions | `file`, `removable`, `block`, `message`, `session`, `renaming`, `renameText`, `value`, `steps`, `label` | attachment-chip: `set(structure.parameters, { $file: ChipFile, $removable: boolean = false })`, `set(structure.example, { file: { name: "diagram.png", type: "image/png" } })` · block: `set(structure.parameters, { $block: desen::Block })`, `set(structure.example, { block: { type: code, text: "fn main() \{\}", runs: [], language: "rust" } })` · message: `set(structure.parameters, { $message: Message })`, `set(structure.example, { message: { id: "m2", role: assistant, text: "…", attachments: [], status: done } })` · session-item: `set(structure.parameters, { $session: { id: text, title: text }, $renaming: boolean = false, $renameText: bind text })`, `set(structure.example, { session: { id: "s1", title: "Quarterly report outline" } })` · slider: `set(structure.parameters, { $value: bind symbol, $steps: list<symbol>, $label: text })`, `set(structure.example, { label: "Effort", steps: [low, medium, high], value: medium })` |
| 41 | Local state ve custom event'ler (Choice; yeni adlar text model) | `$state1`, `event-1` (engine), `generate with text model`; payload: `no payload`, package record types, `new record` | `copied`, `remove`, `regenerate`, `edit`, `menu`, `rename`, `rename-cancel` | message, block: `set(state.local, { $copied = false })` · attachment-chip: `set(events.custom, [remove])` · message: `set(events.custom, [regenerate, edit])` · session-item: `set(events.custom, [menu: { at: desen::Point? }, rename, rename-cancel])` |
| 42 | Hangi değer? (Choice; `open(attachment-chip)`, `select(attachment-chip)` ve `layout` → `distribution` → `gap` → `constant` zincirinden sonra) | spacing steps: `0`, `2`, `4`, `6`, `8`, `10`, `12`, `16`, `20`, `24`, `120` | `8` | `set(layout.distribution.gap, 8)` |
| 43 | attachment-chip: kalan 9 zincir (Choice) | steps, `color.*` variables | – | `set(layout.flow, horizontal)`, `set(layout.distribution.padding, 6)`, `set(layout.distribution.alignment, center)`, `set(geometry.size.height, 44)`, `set(geometry.size.max.width, 220)`, `set(appearance.fill.color, var(color.surface))`, `set(appearance.border.width, 1)`, `set(appearance.border.color, var(color.border))`, `set(appearance.border.radius, 10)` |
| 44 | Child ×5: yer, zincirler (Choice; `"image/"` text model) | `inside(attachment-chip)`, `inside(info)`, `after(…)`; `function`; vector assets | `thumbnail`, `file-icon`, `info`, `name`, `progress` | thumbnail: `set(existence.mounted, starts-with($file.type, "image/"))`, `set(content.image.source, $file.previewUrl)`, `set(content.image.fit, cover)`, `set(geometry.size.width, 32)`, `set(geometry.size.height, 32)`, `set(appearance.border.radius, 6)`, `set(appearance.clipping, true)` · file-icon: `set(existence.mounted, not starts-with($file.type, "image/"))`, `set(content.vector, document)`, `set(geometry.size.width, 20)`, `set(geometry.size.height, 20)` · info: `set(layout.child.grow, 1)`, `set(layout.flow, vertical)` · name: `set(content.text.value, $file.name)`, `set(content.text.size, 13)`, `set(content.text.wrapping, off)`, `set(content.text.overflow, ellipsis)` · progress: `set(existence.visible, $file.upload.status == pending)`, `set(geometry.size.width, ($file.upload.progress ?? 0) * 100%)`, `set(geometry.size.height, 2)`, `set(appearance.fill.color, var(color.primary))` |
| 45 | Nereye? (Choice) | `inside(attachment-chip)`, `inside(info)`, `before(thumbnail)`, `after(info)`, … | `after(info)` | `add(after(info))` |
| 46 | Ad (text model; tek seçenek, Jev'e gitmez: engine'in adı `thing-1` şimdiki addır ve sunulmaz, #41'deki `remove` event'i de bir seçenek değildir) | `generate with text model` | `remove` | `rename(thing-1, remove)` |
| 47 | Alan → property → değer (Choice ×3) | templates: `button`, `dropdown`, `menu`, `attachment-chip`, `block`, `message`, `session-item`, `slider` | `structure` → `instance` → `button` | `set(structure.instance, button)`; komut `label: "Button"` argument'ını da yazar |
| 48 | Hangi alan? (Choice) | `existing lines`, `arguments`, domains | `arguments` | – |
| 49 | Hangi argument? (Choice; var olan `label` `existing lines`'tadır) | `icon`, `size`, `variant`, `content`, `loading`, `enabled` | `variant` | – |
| 50 | Hangi değer? (Choice) | `primary`, `secondary`, `ghost`, `danger` | `ghost` | `set(variant, ghost)` |
| 51 | #48–50 ×4; `label` için `existing lines` → `label` (Choice; label text model) | `sm`, `md`, `lg` · `label`, `icon-label`, `label-icon`, `icon` · vector assets | `sm`, `icon`, `close`, `"Remove"` | `set(size, sm)`, `set(content, icon)`, `set(icon, close)`, `set(label, "Remove")` |
| 52 | Zincir (Choice ×4) | parameters: `$file`, `$removable` | `existence` → `mounted` → `state or parameter` → `$removable` | `set(existence.mounted, $removable)` |
| 53 | block: `open(block)`, child ×4; `mounted` koşulu `==` ile (Choice) | block types from `parse`: `paragraph`, `heading`, `item-list`, `code`, `quote`, `rule`, `table` | `paragraph`, `heading`, `list`, `code` | each: `add(inside(block))`, `set(existence.mounted, $block.type == …)` · paragraph: `set(content.text.value, $block.text)`, `set(content.text.size, 15)`, `set(content.text.line-height, 1.6)`, `set(content.text.selection, true)`, `set(content.text.runs, $block.runs)`, `set(content.text.run-styles, { code: { background: var(color.code-background) }, link: { fill: var(color.primary) } })` · heading: `set(content.text.value, $block.text)`, `set(content.text.weight, 600)`, `set(content.text.runs, $block.runs)` · list: `set(layout.flow, vertical)`, `set(layout.distribution.gap, 4)`, `set(layout.distribution.padding.start, 20)` · code: `set(layout.flow, vertical)`, `set(appearance.fill.color, var(color.code-background))`, `set(appearance.border.radius, 8)`, `set(appearance.clipping, true)` |
| 54 | heading size: tür → konu → kollar (Choice ×~11) | `match`; subjects: `$block.level`, …; keys: number steps, `_`; values: font size scale | `match` → `$block.level` → `1`: `22`, `2`: `19`, `_`: `16` | `set(content.text.size, match $block.level { 1: 22, 2: 19, _: 16 })` |
| 55 | list-item → marker, block (Choice; alias'lar ve marker'ın iki text'i text model) | `condition`, `text template`; templates; key için index alias'ı | `list-item`, `marker`, `block` | list-item: `add(inside(list))`, `set(structure.each, $block.items as $li, $n key $n)`, `set(layout.flow, horizontal)`, `set(layout.distribution.gap, 8)` · marker: `set(content.text.value, $block.ordered == true ? "{($block.start ?? 1) + $n}." : "•")` · block: `set(structure.each, $li.blocks as $child, $k key $k)`, `set(structure.instance, block)`, `set(block, $child)` |
| 56 | code-header → language, copy-code; code-body (Choice; `"Copied"`, `"Copy"` text model) | button arguments; font assets; highlight kind'ları | `code-header`, `language`, `copy-code`, `code-body` | code-header: `add(inside(code))`, `set(layout.flow, horizontal)`, `set(layout.distribution.padding.horizontal, 12)`, `set(layout.distribution.padding.vertical, 6)`, `set(layout.distribution.alignment, center)` · language: `set(layout.child.grow, 1)`, `set(content.text.value, $block.language ?? "")`, `set(content.text.size, 12)`, `set(content.text.fill, var(color.text-muted))` · copy-code: `set(structure.instance, button)`, `set(variant, ghost)`, `set(size, sm)`, `set(content, icon-label)`, `set(icon, $copied ? check : copy)`, `set(label, $copied ? "Copied" : "Copy")` · code-body: `add(after(code-header))`, `set(scroll.scrollable, true)`, `set(scroll.axis, horizontal)`, `set(layout.distribution.padding, 12)`, `set(content.text.value, $block.text)`, `set(content.text.font, mono)`, `set(content.text.size, 13)`, `set(content.text.wrapping, off)`, `set(content.text.selection, true)`, `set(content.text.runs, highlight($block.text, $block.language ?? ""))`, `set(content.text.run-styles, { keyword: { fill: var(color.code-keyword) }, string: { fill: var(color.code-string) }, comment: { fill: var(color.text-muted), italic: true } })` |
| 57 | message root (Choice) | `role` values: `user`, `assistant`; alignments | – | `open(message)`, `select(message)`, `set(identity.id, $message.id)`, `set(layout.flow, vertical)`, `set(layout.distribution.gap, 8)`, `set(layout.distribution.alignment, $message.role == user ? end : start)` |
| 58 | attachments → attachment-chip (Choice; alias text model) | templates | `attachments`, `attachment-chip` | attachments: `add(inside(message))`, `set(existence.mounted, count($message.attachments) > 0)`, `set(layout.flow, wrap)`, `set(layout.distribution.gap, 8)` · attachment-chip: `set(structure.each, $message.attachments as $f)`, `set(structure.instance, attachment-chip)`, `set(file, $f)` |
| 59 | bubble; dört koşul aynı `role` koşulunu kurar (Choice) | spacing, size, color variables; `none` | `bubble` | `add(after(attachments))`, `set(layout.flow, vertical)`, `set(layout.distribution.gap, 12)`, `set(layout.distribution.padding.horizontal, $message.role == user ? 16 : none)`, `set(layout.distribution.padding.vertical, $message.role == user ? 10 : none)`, `set(geometry.size.max.width, $message.role == user ? 80% : none)`, `set(appearance.fill.color, $message.role == user ? var(color.user-bubble) : none)`, `set(appearance.border.radius, 18)` |
| 60 | bubble child ×4 (Choice; `"Thinking…"`, `"Stopped"`, alias text model) | message status: `pending`, `streaming`, `done`, `stopped`, `error`; `parse` formats; `gradient.*` variables; path map key'leri | `thinking`, `block`, `caret`, `stopped-note` | thinking: `set(existence.mounted, $message.status == pending)`, `set(content.text.value, "Thinking…")`, `set(content.text.size, 15)`, `set(content.text.fill, var(gradient.shimmer))`, `set(motion.animation.to, { content.text.fill: var(gradient.shimmer-end) })`, `set(motion.animation.duration, 1500ms)`, `set(motion.animation.repeat, infinite)` · block: `set(structure.each, parse($message.text, markdown) as $b, $i key $i)`, `set(structure.instance, block)`, `set(block, $b)` · caret: `set(existence.visible, $message.status == streaming)`, `set(geometry.size.width, 8)`, `set(geometry.size.height, 16)`, `set(appearance.fill.color, var(color.text))`, `set(motion.animation.to, { existence.opacity: 0 })`, `set(motion.animation.duration, 500ms)`, `set(motion.animation.repeat, infinite)`, `set(motion.animation.alternate, true)` · stopped-note: `set(existence.mounted, $message.status == stopped)`, `set(content.text.value, "Stopped")`, `set(content.text.size, 13)`, `set(content.text.fill, var(color.text-muted))` |
| 61 | error → error-text, retry (Choice; `"Retry"` text model) | – | `error`, `error-text`, `retry` | error: `set(existence.mounted, $message.status == error)`, `set(layout.flow, horizontal)`, `set(layout.distribution.gap, 8)`, `set(layout.distribution.alignment, center)` · error-text: `set(content.text.value, $message.error ?? "")`, `set(content.text.size, 14)`, `set(content.text.fill, var(color.danger))` · retry: `set(structure.instance, button)`, `set(variant, secondary)`, `set(size, sm)`, `set(content, icon-label)`, `set(icon, refresh)`, `set(label, "Retry")` |
| 62 | message-actions → copy, regenerate, edit (Choice; `"Copy"` mevcut, `"Regenerate"`, `"Edit"` text model) | capabilities of `self`, `@message`; status values | `message-actions`, `copy`, `regenerate`, `edit` | message-actions: `add(after(bubble))`, `set(existence.visible, (@message.interaction.pointer.hovered == true or @message.interaction.focus.focus-within == true) and $message.status in [done, stopped])`, `set(layout.flow, horizontal)`, `set(layout.distribution.gap, 2)` · all three: `set(structure.instance, button)`, `set(variant, ghost)`, `set(size, sm)`, `set(content, icon)` · copy: `set(icon, $copied ? check : copy)`, `set(label, "Copy")` · regenerate: `set(icon, refresh)`, `set(label, "Regenerate")`, `set(existence.mounted, $message.role == assistant)` · edit: `set(icon, pencil)`, `set(label, "Edit")`, `set(existence.mounted, $message.role == user)` |
| 63 | session-item root: 10 zincir (Choice) | – | – | `open(session-item)`, `select(session-item)`, `set(identity.id, $session.id)`, `set(manipulation.selectable, true)`, `set(interaction.focus.focusable, true)`, `set(layout.flow, horizontal)`, `set(layout.distribution.gap, 4)`, `set(layout.distribution.padding.horizontal, 10)`, `set(layout.distribution.padding.vertical, 8)`, `set(layout.distribution.alignment, center)`, `set(appearance.border.radius, 8)`, `set(accessibility.role, option)` |
| 64 | fill color: iç içe koşul (Choice ×~15) | capabilities for conditions; color variables and `none` for branches | `condition` → `self.manipulation.selected == true` → `color.item-selected` → `condition` → `self.interaction.pointer.hovered == true` → `color.item-hover` → `none` | `set(appearance.fill.color, self.manipulation.selected == true ? var(color.item-selected) : self.interaction.pointer.hovered == true ? var(color.item-hover) : none)` |
| 65 | title, title-input, more (Choice; `"More"` text model) | parameters; capabilities of `@session-item` | `title`, `title-input`, `more` | title: `set(existence.mounted, not $renaming)`, `set(layout.child.grow, 1)`, `set(content.text.value, $session.title)`, `set(content.text.size, 14)`, `set(content.text.wrapping, off)`, `set(content.text.overflow, ellipsis)`, `set(content.text.fill, var(color.text))` · title-input: `set(existence.mounted, $renaming)`, `set(layout.child.grow, 1)`, `set(input.type, line)`, `set(input.value, $renameText)`, `set(interaction.focus.autofocus, true)` · more: `set(structure.instance, button)`, `set(variant, ghost)`, `set(size, sm)`, `set(content, icon)`, `set(icon, more)`, `set(label, "More")`, `set(existence.visible, @session-item.interaction.pointer.hovered == true or @session-item.interaction.focus.focus-within == true)` |
| 66 | slider root (Choice; derived adları text model) | `function`: `index-of`, `count`; `operator` | – | `open(slider)`, `select(slider)`, `set(state.derived, { $step = index-of($steps, $value) ?? 0, $last = count($steps) - 1, $ratio = $step / $last, $trackBounds = @track.geometry.space.bounds(local), $pointer = @track.interaction.pointer.position(local) })`, `set(layout.flow, vertical)`, `set(layout.distribution.gap, 4)`, `set(geometry.size.width, 120)`, `set(interaction.focus.focusable, true)`, `set(accessibility.role, slider)`, `set(accessibility.label, $label)`, `set(accessibility.value.now, $step)`, `set(accessibility.value.min, 0)`, `set(accessibility.value.max, $last)`, `set(accessibility.value.text, "{$value}")` |
| 67 | track → filled, thumb; value-label (Choice; `text template`'in metni text model) | things: `@track`, `@slider`; capabilities; `color.thumb` | `track`, `filled`, `thumb`, `value-label` | track: `set(geometry.size.width, fill)`, `set(geometry.size.height, 4)`, `set(appearance.fill.color, var(color.track))`, `set(appearance.border.radius, 2)` · filled: `set(geometry.size.width, $ratio * 100%)`, `set(geometry.size.height, fill)`, `set(appearance.fill.color, var(color.primary))`, `set(appearance.border.radius, 2)` · thumb: `set(geometry.position, absolute)`, `set(geometry.position.y, -6)`, `set(geometry.position.x, $trackBounds != none ? $ratio * $trackBounds.width - 8 : none)`, `set(geometry.size.width, 16)`, `set(geometry.size.height, 16)`, `set(appearance.fill.color, var(color.thumb))`, `set(appearance.border.width, 1)`, `set(appearance.border.color, var(color.border))`, `set(appearance.border.radius, 8)`, `set(appearance.effect.shadow, @slider.interaction.focus.focus-visible == true ? [{ spread: 3, color: var(color.focus) }] : [{ y: 1, blur: 2, color: var(color.shadow) }])`, `set(manipulation.movable, horizontal)`, `set(manipulation.movable.bounds, @track)`, `set(motion.transition.properties, [geometry.position.x])`, `set(motion.transition.duration, 120ms)` · value-label: `add(after(track))`, `set(content.text.value, "{$label}: {$value}")`, `set(content.text.size, 11)`, `set(content.text.fill, var(color.text-muted))` |
| 68 | sidebar: 9 zincir (Choice; dar ekran koşulları `self.responsive.viewport.width` ile) | placements; size and spacing steps; `color.*` | `inside(chat-app)` | `add(inside(chat-app))`, `set(geometry.size.width, 260)`, `set(geometry.size.height, fill)`, `set(layout.flow, vertical)`, `set(layout.distribution.gap, 8)`, `set(layout.distribution.padding, 12)`, `set(appearance.fill.color, var(color.sidebar))`, `set(accessibility.role, navigation)`, `set(geometry.position, self.responsive.viewport.width < 768 ? fixed : relative)`, `set(existence.visible, self.responsive.viewport.width >= 768 or $sidebarOpen)` |
| 69 | new-chat instance (Choice; `"New chat"` text model) | templates; `button` arguments | `inside(sidebar)` | `add(inside(sidebar))`, `set(structure.instance, button)`, `set(variant, secondary)`, `set(content, icon-label)`, `set(icon, plus)`, `set(label, "New chat")`, `set(geometry.size.width, fill)` |
| 70 | session-list: 11 zincir (Choice) | – | `after(new-chat)` | `add(after(new-chat))`, `set(layout.child.grow, 1)`, `set(layout.flow, vertical)`, `set(layout.distribution.gap, 16)`, `set(scroll.scrollable, true)`, `set(scroll.axis, vertical)`, `set(data.pagination.source, $sessions)`, `set(manipulation.selection.mode, single)`, `set(manipulation.selection.value, $sessionId)`, `set(interaction.focus.focus-scope.navigation, vertical-arrows)`, `set(accessibility.role, listbox)` |
| 71 | skeleton: 9 zincir (Choice) | data status: `loading`, `empty`, `error`, `ready`; `gradient.*` variables; path map key'leri | `inside(session-list)` | `add(inside(session-list))`, `set(existence.mounted, $sessions.status == loading)`, `set(structure.each, [1, 2, 3, 4, 5, 6])`, `set(geometry.size.width, fill)`, `set(geometry.size.height, 32)`, `set(appearance.fill.gradient, var(gradient.skeleton))`, `set(appearance.border.radius, 8)`, `set(motion.animation.to, { appearance.fill.gradient: var(gradient.skeleton-end) })`, `set(motion.animation.duration, 1200ms)`, `set(motion.animation.repeat, infinite)` |
| 72 | group → group-title, session-item instance (Choice; alias'lar text model) | `function`: `group-by`, `relative-day`, `now`; lambda kurucusu; `session-item` parameters; `bind` için text lvalue'lar | `after(skeleton)` | group: `add(after(skeleton))`, `set(structure.each, group-by($sessions.value, $x1 -> relative-day($x1.updatedAt, now(1min))) as $group key $group.key)`, `set(layout.flow, vertical)`, `set(layout.distribution.gap, 2)` · group-title: `set(content.text.value, $group.key)`, `set(content.text.size, 12)`, `set(content.text.weight, 600)`, `set(content.text.fill, var(color.text-muted))`, `set(layout.distribution.padding.horizontal, 10)` · session-item: `set(structure.each, $group.items as $s)`, `set(structure.instance, session-item)` (`renameText: $renameText` komutla birlikte kurulur), `set(session, $s)`, `set(renaming, $renamingId == $s.id)` |
| 73 | main, header → sidebar-toggle, title (Choice; `"Toggle sidebar"` text model, `"New chat"` mevcut) | `function`: `find`; `operator`; lambda kurucusu | `after(sidebar)` | main: `add(after(sidebar))`, `set(layout.child.grow, 1)`, `set(layout.flow, vertical)`, `set(layout.distribution.alignment, center)` · header: `set(geometry.size.width, fill)`, `set(layout.flow, horizontal)`, `set(layout.distribution.gap, 8)`, `set(layout.distribution.padding, 12)`, `set(layout.distribution.alignment, center)` · sidebar-toggle: `set(structure.instance, button)`, `set(variant, ghost)`, `set(content, icon)`, `set(icon, sidebar)`, `set(label, "Toggle sidebar")`, `set(existence.visible, self.responsive.viewport.width < 768)` · title: `set(content.text.value, find($sessions.value, $x1 -> $x1.id == $sessionId).title ?? "New chat")`, `set(content.text.size, 14)`, `set(content.text.weight, 600)`, `set(content.text.wrapping, off)`, `set(content.text.overflow, ellipsis)` |
| 74 | thread: 8 zincir (Choice; `atBottom` text model) | capabilities of `self`; `accessibility.live-region` values | `after(header)` | `add(after(header))`, `set(layout.child.grow, 1)`, `set(geometry.size.width, fill)`, `set(scroll.scrollable, true)`, `set(scroll.axis, vertical)`, `set(state.derived, { $offset = self.scroll.offset, $extent = self.scroll.extent, $atBottom = $offset != none and $extent != none and $offset.y >= $extent.y - 24 })`, `set(accessibility.role, log)`, `set(accessibility.live-region, polite)` |
| 75 | empty-state → greeting, suggestion (Choice; 4 metin text model) | status values; `button` arguments | `inside(thread)` | empty-state: `add(inside(thread))`, `set(existence.mounted, $messages.status == empty)`, `set(layout.flow, vertical)`, `set(layout.distribution.gap, 16)`, `set(layout.distribution.alignment, center)`, `set(layout.distribution.padding.top, 120)` · greeting: `set(content.text.value, "How can I help?")`, `set(content.text.size, 28)`, `set(content.text.weight, 600)` · suggestion: `set(structure.each, ["Summarize a document", "Write an email", "Explain some code"])`, `set(structure.instance, button)`, `set(variant, secondary)`, `set(content, label)`, `set(label, $item)` |
| 76 | messages-loading, messages-error (Choice; skeleton #71'den kopyalanır; hata metni text model) | status values | `after(empty-state)` | messages-loading: `add(after(empty-state))`, `set(existence.mounted, $messages.status == loading)`, `duplicate(session-list/skeleton)`, `move(skeleton-2, inside(messages-loading))`, `rename(skeleton-2, skeleton)`, `select(messages-loading/skeleton)`, `remove(existence.mounted)` · messages-error: `set(existence.mounted, $messages.status == error)`, `set(content.text.value, "Messages could not be loaded.")` |
| 77 | column → message instance (Choice; alias text model) | templates | `after(messages-error)` | column: `set(geometry.size.width, fill)`, `set(geometry.size.max.width, 768)`, `set(geometry.position.alignment, center)`, `set(layout.flow, vertical)`, `set(layout.distribution.gap, 24)`, `set(layout.distribution.padding.vertical, 24)`, `set(layout.distribution.padding.horizontal, 16)` · message: `add(inside(column))`, `set(structure.each, $messages.value as $m)`, `set(structure.instance, message)`, `set(message, $m)` |
| 78 | jump-to-bottom instance (Choice; `"Scroll to bottom"` text model) | `button` arguments; `Align` values | `after(column)` | `add(after(column))`, `set(structure.instance, button)`, `set(variant, secondary)`, `set(content, icon)`, `set(icon, arrow-down)`, `set(label, "Scroll to bottom")`, `set(existence.visible, not $atBottom)`, `set(geometry.position, absolute)`, `set(geometry.position.alignment, bottom)`, `set(geometry.position.y, -16)` |
| 79 | composer: 12 zincir (Choice) | capabilities of `self`; `dashed`, `solid` | `after(thread)` | `add(after(thread))`, `set(geometry.size.width, fill)`, `set(geometry.size.max.width, 768)`, `set(layout.flow, vertical)`, `set(layout.distribution.gap, 8)`, `set(layout.distribution.padding, 12)`, `set(appearance.fill.color, var(color.surface))`, `set(appearance.border.width, 1)`, `set(appearance.border.radius, 20)`, `set(appearance.border.color, self.interaction.focus.focus-within == true ? var(color.focus) : var(color.border))`, `set(appearance.border.style, self.manipulation.drag-over == true ? dashed : solid)`, `set(appearance.effect.shadow, [{ y: 2, blur: 8, color: var(color.shadow) }])`, `set(manipulation.droppable, [files])` |
| 80 | draft-attachments → attachment-chip instance (Choice) | templates | `inside(composer)` | draft-attachments: `add(inside(composer))`, `set(existence.mounted, count($draft.attachments) > 0)`, `set(layout.flow, wrap)`, `set(layout.distribution.gap, 8)` · attachment-chip: `set(structure.each, $draft.attachments as $f)`, `set(structure.instance, attachment-chip)`, `set(file, $f)`, `set(removable, true)` |
| 81 | text-input: 10 zincir (Choice; `"Message"` placeholder'da text model, label'da mevcut) | `input.type` values | `after(draft-attachments)` | `add(after(draft-attachments))`, `set(input.type, multiline)`, `set(input.value, $draft.text)`, `set(input.placeholder, "Message")`, `set(interaction.focus.autofocus, true)`, `set(geometry.size.width, fill)`, `set(geometry.size.height, fit)`, `set(geometry.size.max.height, 200)`, `set(content.text.size, 15)`, `set(content.text.line-height, 1.5)`, `set(accessibility.label, "Message")` |
| 82 | controls → attach, model, effort, spacer, send (Choice; 5 metin text model) | templates: `button`, `dropdown`, `slider`; their arguments | `after(text-input)` | controls: `set(layout.flow, horizontal)`, `set(layout.distribution.gap, 8)`, `set(layout.distribution.alignment, center)` · attach: `set(structure.instance, button)`, `set(variant, ghost)`, `set(content, icon)`, `set(icon, paperclip)`, `set(label, "Attach files")` · model: `set(structure.instance, dropdown)`, `set(options, $models.value)`, `set(value, $model)`, `set(placeholder, "Model")` · effort: `set(structure.instance, slider)` (`value: $effort` komutla birlikte kurulur; `steps: [low, medium, high]` ve `label: "Effort"` example'dan gelir) · spacer: `set(layout.child.grow, 1)` · send: `set(structure.instance, button)`, `set(variant, primary)`, `set(content, icon)`, `set(icon, $generating ? stop : arrow-up)`, `set(label, $generating ? "Stop" : "Send")`, `set(enabled, $generating or $canSend)` |
| 83 | backdrop, menu instance (Choice; menu item id'leri ve label'ları text model) | `menu` arguments; `MenuItem` fields; anchor placements | `after(main)` | backdrop: `add(after(main))`, `set(existence.mounted, $menu != none)`, `set(geometry.position, fixed)`, `set(geometry.size, fill)` · menu: `add(after(backdrop))`, `set(structure.instance, menu)`, `set(items, [{ id: "rename", label: "Rename" }, { id: "delete", label: "Delete" }])`, `set(openPath, $openPath)`, `set(existence.mounted, $menu != none)`, `set(geometry.position, fixed)`, `set(geometry.position.anchor.to, $menu.at)`, `set(geometry.position.anchor.placement, end-top)`, `set(geometry.position.anchor.flip, true)`, `set(geometry.position.anchor.shift, true)` |
| 84 | Hangi işlem? (Choice) | 08'in komutları ve `done` | `select` | – |
| 85 | Hangi node? (Choice) | açık page'in (`chat-app`) canvas node'ları, declaration node'ları, `none` | `sidebar-toggle` | `select(sidebar-toggle)` |
| 86 | Hangi alan? → hangi property? → hangi event? (Choice ×3) | `existing lines`, `arguments`, domains; `events` entries: `on`, `listen`, `capture`, `custom`; scope'taki custom event'ler: `press` | `events` → `on` → `press` | – |
| 87 | Değerin türü? (Choice) | `action`, `action list` | `action` | – |
| 88 | Hangi action? (Choice) | state: `set`, `let`, `toggle`, `increment`, `add`, `remove`, `undo`, `redo` · screen: `show`, `hide`, `focus`, `scroll`, `navigate`, `open`, `close`, `copy` · backend: `invoke`, `cancel`, `reload` · event: `emit`, `prevent`, `stop` · control: `if`, `match`, `each`, `after`, `every`, `debounce`, `throttle` | `toggle` | – |
| 89 | Hangi state? (Choice; tek boolean state, Jev'e gitmez) | `$sidebarOpen` | `$sidebarOpen` | `set(events.on.press, toggle $sidebarOpen)` |
| 90 | Template içi handler'lar ×10 (#85–89 zinciri) | `button`'ın `press` event'i (`events.on.press`); pointer, keyboard ve `input.commit` event'leri; parameters; local states | `remove`, `retry`, `regenerate`, `edit`, `more`, `session-item`, `title-input` ×2, `copy`, `copy-code` | remove: `set(events.on.press, emit remove)` · retry, regenerate: `set(events.on.press, emit regenerate)` · edit: `set(events.on.press, emit edit)` · more: `set(events.on.press, [let $b = self.geometry.space.bounds(viewport), if $b != none then emit menu { at: point($b.x, $b.y + $b.height) }])` · session-item: `set(interaction.pointer.context, if not $renaming then emit menu { at: event.position(viewport) })` · title-input: `set(interaction.keyboard.key("Escape", press), [stop, emit rename-cancel])`, `set(input.commit, emit rename)` · copy: `set(events.on.press, [copy $message.text, set $copied = true, after 2s do set $copied = false])` · copy-code: `set(events.on.press, [copy $block.text, set $copied = true, after 2s do set $copied = false])` |
| 91 | slider handler'ları ×6 (zincir; tuşlar engine'in tuş listesinden) | keys; `function`: `round`, `clamp`, `max`, `min`, `first`, `last` | `track`, `thumb`, `slider` | track: `set(interaction.pointer.press(primary), if $trackBounds != none and $trackBounds.width > 0 and $pointer != none then set $value = $steps[clamp(round($pointer.x / $trackBounds.width * $last), 0, $last)] ?? $value)` · thumb: `set(manipulation.movable.move, if $trackBounds != none and $trackBounds.width > 0 and $pointer != none then set $value = $steps[clamp(round($pointer.x / $trackBounds.width * $last), 0, $last)] ?? $value)` · slider: `set(interaction.keyboard.key("ArrowLeft", press), [prevent, set $value = $steps[max($step - 1, 0)] ?? $value])`, `set(interaction.keyboard.key("ArrowRight", press), [prevent, set $value = $steps[min($step + 1, $last)] ?? $value])`, `set(interaction.keyboard.key("Home", press), [prevent, set $value = first($steps) ?? $value])`, `set(interaction.keyboard.key("End", press), [prevent, set $value = last($steps) ?? $value])` |
| 92 | Yeni chat ×2 (zincir; chord kurucusu: modifier'lar, sonra tuş) | keys; modifiers `mod`, `cmd`, `ctrl`, `alt`, `shift` | `o` + `mod`, `shift` | new-chat: `set(events.on.press, [set $sessionId = none, set $draft = { text: "", attachments: [] }, focus @text-input])` · chat-app: `set(interaction.keyboard.shortcut("mod+shift+o"), [set $sessionId = none, set $draft = { text: "", attachments: [] }, focus @text-input])` |
| 93 | session-item instance ×3 (zincir) | `session-item`'ın custom event'leri; `SessionMenu` alanları; contract actions | `group/session-item` | `select(group/session-item)` · `set(events.on.menu, [set $openPath = [], set $menu = { at: event.at, session: $s }])` · `set(events.on.rename, [if trim($renameText) != "" then invoke renameSession(id: $s.id, title: trim($renameText)), set $renamingId = none])` · `set(events.on.rename-cancel, set $renamingId = none)` |
| 94 | Menu ×5 (zincir; id'ler #83'teki item'lardan) | `menu`'nün custom event'leri `choose`, `dismiss`; `logic.when` koşulları; contract actions | `backdrop`, `chat-app`, `menu` | backdrop: `set(interaction.pointer.press(primary), set $menu = none)`, `set(logic.when(not self.system.window.focused), set $menu = none)` · chat-app: `set(interaction.keyboard.key("Escape", press), if $menu != none then set $menu = none else if $generating then cancel $generation)` · menu: `set(events.on.choose, [if $menu != none and event.id == "rename" then [set $renamingId = $menu.session.id, set $renameText = $menu.session.title], if $menu != none and event.id == "delete" then [invoke deleteSession(id: $menu.session.id), if $menu.session.id == $sessionId then set $sessionId = none], set $menu = none])`, `set(events.on.dismiss, set $menu = none)` |
| 95 | Dosyalar ×8 (zincir; `add-file` text model) | contract actions; `system.file.open` request; handle key'leri; `DraftFile` alanları | `chat-app`, `attach`, `composer`, `text-input`, `draft-attachments/attachment-chip` | chat-app: `set(events.custom, [submit, add-file: { file: file }])`, `set(events.on.add-file, [let $upload = invoke uploadFile(file: event.file), add { localId: uid(), name: event.file.name, type: event.file.type, previewUrl: event.file.image, upload: $upload } to $draft.attachments])` · attach: `set(state.local, { $picking: handle<list<file>>? })`, `set(events.on.press, set $picking = invoke system.file.open(multiple: true))`, `set(network.response($picking), [each event.result as $file do emit add-file { file: $file }, set $picking = none])` · composer: `set(manipulation.droppable.drop, each event.files as $file do emit add-file { file: $file })` · text-input: `set(manipulation.clipboard.paste, each event.files as $file do emit add-file { file: $file })` · draft-attachments/attachment-chip: `set(events.on.remove, [cancel $f.upload, remove $f from $draft.attachments])` |
| 96 | Gönderme ×3 (zincir; `submit`, `reply` text model) | contract action `sendMessage` and its parameters | `text-input`, `send`, `chat-app` | text-input: `set(interaction.keyboard.key("Enter", press), if not event.modifiers.shift then [prevent, emit submit])` · send: `set(events.on.press, if $generating then cancel $generation else emit submit)` · chat-app: `set(events.on.submit, if $canSend and not $generating then [let $reply = uid(), add { id: uid(), role: user, text: $draft.text, attachments: $uploaded, status: done } to $messages.value, add { id: $reply, role: assistant, text: "", attachments: [], status: pending } to $messages.value, set $replyId = $reply, set $generation = invoke sendMessage(sessionId: $sessionId, text: $draft.text, attachmentIds: map($uploaded, $x1 -> $x1.id), model: $model, effort: $effort), set $draft = { text: "", attachments: [] }, scroll @thread to end])` |
| 97 | Stream ×3 (zincir) | handle key'leri (`$generation`); `logic.when` key'leri; handle statuses | `chat-app`, `thread` | chat-app: `set(network.stream($generation), [if $sessionId == none then set $sessionId = event.sessionId, if event.messageId != $replyId then [set $messages.value[id: $replyId].id = event.messageId, set $replyId = event.messageId], add event.text to $messages.value[id: $replyId].text, set $messages.value[id: $replyId].status = streaming])` · `set(network.response($generation), [set $messages.value[id: $replyId].status = match event.status { success: done, error: error, cancelled: stopped }, set $messages.value[id: $replyId].error = event.error.message, set $generation = none])` · thread: `set(logic.when($messages.value, changes), if $atBottom then scroll self to end)` |
| 98 | message instance ×2 (zincir) | contract action `regenerate` | `column/message` | `select(column/message)` · `set(events.on.regenerate, if $sessionId != none and not $generating then [set $replyId = $m.id, set $messages.value[id: $m.id].text = "", set $messages.value[id: $m.id].status = pending, set $messages.value[id: $m.id].error = none, set $generation = invoke regenerate(sessionId: $sessionId, messageId: $m.id)])` · `set(events.on.edit, [set $draft.text = $m.text, focus @text-input])` |
| 99 | suggestion, jump-to-bottom (zincir) | – | `suggestion`, `jump-to-bottom` | suggestion: `set(events.on.press, [set $draft.text = $item, focus @text-input])` · jump-to-bottom: `set(events.on.press, scroll @thread to end animated)` |
| 100 | Session değişince messages (soru yok) | – | – | – (`$messages` is bound to `$sessionId` in #26; the core reloads it) |
| 101 | `logic.when` ×2 (zincir; koşullar key seçeneklerinden) | scope'taki state'ler ve readout'lar; `changes` | `chat-app` | `set(logic.when($model == none and $models.status == ready), set $model = first($models.value).value)` · `set(logic.when($sessionId, changes), if self.responsive.viewport.width < 768 then set $sidebarOpen = false)` |
| 102 | Bitti mi? (Noul ×10 ∥ Score) | see Bitti kontrolü | all above the threshold | – |
| 103 | Hangi işlem? (Choice) | 08'in komutları ve `done` | `done` | – |

### Text model çağrıları

Text model görünen metinler ve anlamlı adlar için çağrılır, çünkü sonlu bir seçenek kümesi olmayan tek type text'tir. Symbol'ler, union'lar, variable'lar, ölçekler, icon'lar, state'ler ve thing'ler hep Choice ile seçilir. Bir text değeri package'ta zaten geçiyorsa (bir label ya da başka bir text değeri) agent onu Choice ile seçer ve text model'i çağırmaz. Adlarda böyle bir seçenek yoktur: bir ad sorusunun seçenekleri engine'in adı ve `generate with text model`'dir. Bu sample her ada anlamlı bir ad verdiği için her ad bir text model çağrısıdır. Lambda parametrelerini editor adlandırır; onlar için çağrı yoktur.

| Değer | Adet | Neden |
|---|---|---|
| Görünen metinler: `"New chat"`, `"Toggle sidebar"`, `"How can I help?"`, `"Summarize a document"`, `"Write an email"`, `"Explain some code"`, `"Messages could not be loaded."`, `"Scroll to bottom"`, `"Message"`, `"Attach files"`, `"Model"`, `"Effort"`, `"Stop"`, `"Send"`, `"Rename"`, `"Delete"`, `"Remove"`, `"Copy"`, `"Copied"`, `"Thinking…"`, `"Stopped"`, `"Retry"`, `"Regenerate"`, `"Edit"`, `"More"`, `"•"` | 26 | Label, placeholder ve mesajlar serbest metindir. |
| Interpolasyon metinleri: `"{($block.start ?? 1) + $n}."`, `"{$label}: {$value}"`, `"{$value}"` | 3 | Sabit kısım text model'den gelir, `{…}` yuvaları Choice ile kurulur. |
| Diğer text sabitleri: `"image/"`, menu item id'leri `"rename"`, `"delete"`, persistence key'leri `"model"`, `"effort"`, `"sidebar-open"` | 6 | Contract'ta ya da bir union'da karşılıkları yok. |
| `structure.example` metinleri: `"diagram.png"`, `"image/png"`, `"fn main() \{\}"`, `"rust"`, `"m2"`, bir message metni, `"s1"`, `"Quarterly report outline"` | 8 | Template'lerin tek başına çizimi için örnek argument'lar. |
| Thing adları: `chat-app`, `sidebar`, `session-list`, … | 77 | Her thing'in anlamlı adı text model'den gelir; belgede zaten geçen `session-item`, `title`, `block`, `remove` gibi adlar da (#46). Kopyalanan skeleton'ın adı da `rename` ile gelir (#76). |
| Diğer adlar: state (`draft`, `generation`, `replyId`, `picking`, iki `copied`, …), derived state (`uploaded`, `last`, …), binding (`sessions`, `models`, `messages`), parameter (`file`, `renaming`, `renameText`, …), custom event (`add-file`, `submit`, …) ve payload alanları (`at`, `file`), `let` (`reply`, `upload`, `b`), alias (`$group`, `$s`, `$m`, iki `$f`, üç `$file`, …) | 61 | Tanımlanan her yeni ad bir text'tir; bir state'le aynı adı taşıyan `renameText` parameter'ı da. Var olan type'ların alan adları Choice ile gelir. |
| **Toplam** | **~181** | |

Package'ta zaten olduğu için text model'e gitmeyen metinler: title'daki `"New chat"`, text-input'un `accessibility.label`'ı `"Message"`, message'daki copy button'ının `"Copy"`'si ve boş text `""`. `set(structure.instance, T)`'nin `structure.example`'dan yazdığı metinler de çağrı değildir: her button instance'ının ilk `"Button"`'ı ve effort'un `"Effort"`'u. Çağrıların çoğu adlardan gelir; engine'in adlarını kabul eden bir agent onlar için hiç çağrı yapmaz.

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

1. **Template kapsamı.** language.md'ye göre template dışarıdaki `$` değerlerini göremez; engine de bunları template içinde seçenek olarak sunmaz. Template'ler bu yüzden host'a parameter (`renaming`, `bind` `renameText`), custom event (`menu`, `rename`, `rename-cancel`, `regenerate`, `edit`, `remove`) ve local `$copied` ile bağlanır (#40, #41, #90). `menu` template'i `$openPath`'i `bind` parameter'ıyla alır (#83).
2. **Doğrudan event'i olmayan tetikler.** Hepsinin artık bir satırı var: `$sessionId`'nin ve `$messages`'ın değişmesi `logic.when(…, changes)` (#97, #101), chunk ve bitiş `network.stream($generation)` ve `network.response($generation)` (#97), drop `manipulation.droppable.drop`, paste `manipulation.clipboard.paste` (#95). Focus kaybı rename'i iptal etmez; line input'un evrensel commit'idir (`input.commit`, #90). Custom event'in payload'ı `events.custom`'da tanımlıdır: `add-file: { file: file }` (#95).
3. **İfade türleri.** [08](../language/08-document-editor.md) §8.6'nın türleri bu sample'a yeter. `all`, `find`, `group-by` ve `map`'in item başına ifadesi lambda'dır ve function'ın argument'ı olarak kurulur (#38, #72, #73, #96). Parametresini editor adlandırır: `$x1 -> …` ([08](../language/08-document-editor.md) §8.6 madde 10). Text `+` ile birleşmez; metinler interpolasyonla kurulur (language.md kural 7).
4. **Ham değerler.** Sayılar Bağlam'daki varsayılan adımlardan gelir; token'sız değerler açık bir sorudur ([agent.md](../agent.md) "Token'ı olmayan değerler"). Renk seçenekleri variable'lardan geldiği için thumb'ın beyazı `color.thumb`'dır. Koşullu değerlerin `none` dalı (#59, #64) bir seçenektir ([08](../language/08-document-editor.md) §8.6 madde 8); `none` bir satırın bütün değeri olarak sunulmaz.
5. **Ontology.** Kullanılan her path ontology'dedir: `self.scroll.extent` bir readout'tur (#74), shimmer bütün `Gradient`'i path map'le canlandırır (#60, #71), dosya seçici `invoke system.file.open(…)` request'idir (#95).
6. **Contract type'ları.** `role` (`user | assistant`), message `status` ve `effort` (`low | medium | high`) contract'ta symbol union'dır; agent onları Choice ile seçer.
7. **Type'lar ve package dosyaları.** Contract, sample'lar, `types.dsn`, variable'lar, icon'lar ve `button`, `dropdown`, `menu` template'leri hazır varsayıldı (#1). Onlar da 08'in `create` komutuyla ve declaration node'larına `set` ile kurulabilir; bu tablo onları göstermez.
8. **Adlar.** Yeni bir ad (thing, state, parameter, custom event, `let`, alias) engine'den hemen gelir: `thing-1`, `$state1`, `event-1` ([08](../language/08-document-editor.md) §8.7). Bu sample okunsun diye her ada anlamlı bir ad verir; agent bunun için text model'i çağırır ([agent.md](../agent.md) madde 5) ve adı `rename` ya da declaration entry'siyle yazar. Bu yüzden çağrıların çoğu ad; engine'in adlarıyla kurulan aynı package hiç ad çağrısı yapmaz.
9. **Kopyalama.** messages-loading'in skeleton'ı `duplicate` ve `move` ile #71'den kopyalanır; kopyanın `existence.mounted`'ı silinir (#76).
10. **Sıra.** Template'ler instance'lardan, state'ler handler'lardan önce kurulmalı; engine henüz olmayan şeyi seçenek olarak sunmaz. Jev her adımda sadece bir sonraki işlemi seçerken bu sıranın bulunması, agent.md'deki "Büyük isteklerin planlanması" açık noktasına bağlıdır.
11. **Group'lar.** Shorthand'i olmayan bir group'a record yazılmaz (D2101). Anchor, selection, focus-scope, padding kenarları, `accessibility.value`, `manipulation.movable` ve `motion.*` bu yüzden leaf, alias ya da shorthand satırlarıdır (#56, #59, #63, #66, #67, #70, #78, #83). Shadow bir list'tir: `[{ … }]`.
12. **`bind`.** Slider'ın değeri `$value: bind symbol` parameter'ıdır; argument `$effort` gibi bir lvalue'dur ve slider'ın yazımları doğrudan host'un cell'ine gider (#40, #82). Required bir `bind` olduğu için argument'ı `set(structure.instance, slider)` komutuyla birlikte kurulur; session-item'ın `renameText`'i de öyle (#72). Ayrı bir binding satırı yoktur.
13. **Data'daki action ve kayıt güncelleme.** Menu item'ları action taşımaz, çünkü `action` type'ı yazılamaz. `menu` template'i `choose { id }` emit eder ve screen id'ye göre static bir `invoke` çalıştırır (#94). Assistant message'ı `$messages.value[id: $replyId]` lvalue'suyla yerinde güncellenir; bu yazmalar source'un optimistic overlay'ine gider (#96–98). Derived bir değere ya da bir `each` item'ına yazılmaz.
